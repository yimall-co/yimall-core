//! Arnés de los escenarios de US-001 a US-003: casos de uso reales sobre un
//! `UnitOfWork` (memoria o PostgreSQL), reloj manual, un hasher rápido y un
//! buzón de desarrollo cuyo envío se puede hacer fallar.
//!
//! El hasher rápido solo sustituye el coste de Argon2id en las pruebas; las
//! pruebas con el hasher real están marcadas aparte.

#![allow(dead_code)]

use std::net::IpAddr;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

use async_trait::async_trait;
use identity_provider::identity_and_accounts::application::ports::{
	AccountQuery, AdministratorQuery, EmailContent, EmailMessage, EmailSendError, EmailSender,
	PasswordHashError, PasswordHasher, UnitOfWork,
};
use identity_provider::identity_and_accounts::application::{
	RegisterAccount, RegisterCommand, RegisterError, RegistrationAccepted, ResendVerificationCode,
	VerifyCredentials, VerifyEmail, VerifyError,
};
use identity_provider::identity_and_accounts::domain::{
	Account, AccountId, AccountOrigin, AccountState, AdminRole, BirthDate, BrowserToken,
	CandidatePassword, DELETION_GRACE_SECS, Email, PasswordHash, PersonName, Profile, RawProfile,
	RestoredAccount, ScheduledDeletion, SecretText, SourceIp, TermsAcceptance,
};
use identity_provider::identity_and_accounts::infrastructure::memory::ManualClock;
use identity_provider::identity_and_accounts::infrastructure::{DevEmailSender, IdentityAdapters};
use identity_provider::shared_kernel::Timestamp;
use sha2::{Digest, Sha256};

/// 2026-12-10T10:00:00Z.
pub const T0: i64 = 1_796_896_800;
pub const PASSWORD: &str = "Cobalto!Verde42";
pub const OTHER_PASSWORD: &str = "Granito.Rojo77";

fn hex(bytes: &[u8]) -> String {
	bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// Hasher de pruebas: sal aleatoria + SHA-256 con forma PHC de Argon2id.
/// Cuenta cuántos hashes y verificaciones se hacen (la igualdad de trabajo
/// entre caminos es parte del requisito de tiempo homogéneo).
#[derive(Clone, Default)]
pub struct FastHasher {
	pub hashes: Arc<AtomicUsize>,
	pub verifies: Arc<AtomicUsize>,
	/// Lo que responde `needs_rehash` (simula parámetros nuevos).
	pub rehash_wanted: Arc<AtomicBool>,
	/// Mientras esté activo, `hash` falla (el rehash no debe negar accesos).
	pub fail_hash: Arc<AtomicBool>,
}

fn digest(salt: &str, password: &str) -> String {
	hex(&Sha256::digest(format!("{salt}:{password}")))
}

#[async_trait]
impl PasswordHasher for FastHasher {
	async fn hash(&self, password: &CandidatePassword) -> Result<PasswordHash, PasswordHashError> {
		self.hashes.fetch_add(1, Ordering::SeqCst);
		if self.fail_hash.load(Ordering::SeqCst) {
			return Err(PasswordHashError::Unavailable);
		}
		let mut salt = [0_u8; 8];
		getrandom::fill(&mut salt).map_err(|_| PasswordHashError::Unavailable)?;
		let salt = hex(&salt);
		PasswordHash::restore(&format!(
			"$argon2id$v=19$m=19456,t=2,p=1${salt}${}",
			digest(&salt, password.expose())
		))
		.map_err(|_| PasswordHashError::Unavailable)
	}

	async fn verify(
		&self,
		password: &CandidatePassword,
		hash: &PasswordHash,
	) -> Result<bool, PasswordHashError> {
		self.verifies.fetch_add(1, Ordering::SeqCst);
		let parts: Vec<&str> = hash.as_phc().split('$').collect();
		let [_, _, _, _, salt, expected] = parts.as_slice() else {
			return Err(PasswordHashError::MalformedHash);
		};
		Ok(digest(salt, password.expose()) == *expected)
	}

	fn needs_rehash(&self, _: &PasswordHash) -> bool {
		self.rehash_wanted.load(Ordering::SeqCst)
	}
}

/// Buzón de desarrollo cuyo envío falla mientras `fail` esté activo.
pub struct SwitchableSender {
	pub inner: DevEmailSender,
	pub fail: Arc<AtomicBool>,
}

#[async_trait]
impl EmailSender for SwitchableSender {
	async fn send(&self, message: EmailMessage) -> Result<(), EmailSendError> {
		if self.fail.load(Ordering::SeqCst) {
			return Err(EmailSendError);
		}
		self.inner.send(message).await
	}
}

pub struct Harness {
	pub unit_of_work: Arc<dyn UnitOfWork>,
	pub clock: Arc<ManualClock>,
	pub mail: DevEmailSender,
	pub fail_sends: Arc<AtomicBool>,
	pub hasher: FastHasher,
	pub adapters: IdentityAdapters,
	pub register_account: RegisterAccount,
	pub verify_email: VerifyEmail,
	pub resend: ResendVerificationCode,
	/// Una sola instancia: el hash ficticio se calcula una vez por instancia.
	pub credentials: VerifyCredentials,
}

impl Harness {
	pub fn new(unit_of_work: Arc<dyn UnitOfWork>) -> Self {
		Self::build(
			IdentityAdapters::with_unit_of_work(Arc::clone(&unit_of_work)),
			unit_of_work,
		)
	}

	/// Con las consultas de lectura del mismo almacenamiento.
	pub fn with_queries(
		unit_of_work: Arc<dyn UnitOfWork>,
		queries: (Arc<dyn AccountQuery>, Arc<dyn AdministratorQuery>),
	) -> Self {
		Self::build(
			IdentityAdapters::with_unit_of_work(Arc::clone(&unit_of_work))
				.with_queries(queries.0, queries.1),
			unit_of_work,
		)
	}

	/// Con adaptadores ya completos (outbox, auditoría, consultas).
	pub fn from_adapters(adapters: IdentityAdapters, unit_of_work: Arc<dyn UnitOfWork>) -> Self {
		Self::build(adapters, unit_of_work)
	}

	fn build(adapters: IdentityAdapters, unit_of_work: Arc<dyn UnitOfWork>) -> Self {
		let clock = Arc::new(ManualClock::new(Timestamp::from_epoch_secs(T0)));
		let mail = DevEmailSender::new();
		let fail_sends = Arc::new(AtomicBool::new(false));
		let hasher = FastHasher::default();
		let adapters = adapters
			.with_clock(clock.clone())
			.with_password_hasher(Arc::new(hasher.clone()))
			.with_email_sender(Arc::new(SwitchableSender {
				inner: mail.clone(),
				fail: Arc::clone(&fail_sends),
			}));
		Self {
			register_account: adapters.register_account(),
			verify_email: adapters.verify_email(),
			resend: adapters.resend_verification_code(),
			credentials: adapters.verify_credentials(),
			unit_of_work,
			clock,
			mail,
			fail_sends,
			hasher,
			adapters,
		}
	}

	pub fn advance(&self, secs: i64) {
		self.clock.advance_secs(secs);
	}

	pub fn command(email: &str, alias: Option<&str>, password: &str, ip: &str) -> RegisterCommand {
		RegisterCommand {
			profile: RawProfile {
				email: email.into(),
				given_name: "Ana".into(),
				family_name: "Gómez".into(),
				birth_date: "1990-01-01".into(),
				alias: alias.map(str::to_owned),
				phone: None,
			},
			password: SecretText::new(password),
			accept_terms: true,
			ip: SourceIp::new(ip.parse::<IpAddr>().expect("IP de la prueba")),
		}
	}

	pub async fn register(
		&self,
		email: &str,
		alias: Option<&str>,
		ip: &str,
	) -> Result<RegistrationAccepted, RegisterError> {
		self.register_account
			.execute(Self::command(email, alias, PASSWORD, ip))
			.await
	}

	pub async fn verify(&self, token: &BrowserToken, code: &str) -> Result<(), VerifyError> {
		self.verify_email.execute(Some(token), code).await
	}

	/// Códigos enviados a `email`, en orden.
	pub fn codes_to(&self, email: &str) -> Vec<String> {
		self.mail
			.sent()
			.into_iter()
			.filter(|m| m.recipient.as_str() == email)
			.filter_map(|m| match m.content {
				EmailContent::VerificationCode { code } => Some(code.expose().to_owned()),
				_ => None,
			})
			.collect()
	}

	pub fn notices_to(&self, email: &str) -> usize {
		self.mail
			.sent()
			.into_iter()
			.filter(|m| m.recipient.as_str() == email)
			.filter(|m| matches!(m.content, EmailContent::ExistingAccountNotice))
			.count()
	}

	pub fn last_code(&self, email: &str) -> String {
		self.codes_to(email).pop().expect("se envió un código")
	}

	pub async fn account(&self, email: &str) -> Option<Account> {
		let mut tx = self.unit_of_work.begin().await.expect("abrir");
		let found = tx
			.accounts()
			.find_by_email(&Email::parse(email).unwrap())
			.await
			.expect("buscar");
		drop(tx);
		found
	}

	/// Guarda una cuenta con la contraseña dada (hasheada con el hasher de la
	/// prueba), estado y rol; el correo se verifica si está `activa`.
	pub async fn seed_credentials(
		&self,
		email: &str,
		password: &str,
		state: AccountState,
		role: AdminRole,
	) -> Account {
		let hash = self
			.hasher
			.hash(&CandidatePassword::for_verification(password))
			.await
			.expect("hash");
		self.hasher.hashes.store(0, Ordering::SeqCst);
		let base = account_with(email, None, state, AccountOrigin::SelfRegistration);
		let account = Account::restore(RestoredAccount {
			id: base.id().clone(),
			state,
			origin: base.origin(),
			email_verified: state != AccountState::Pending,
			admin_role: role,
			profile: base.profile().clone(),
			password_hash: hash,
			terms: base.terms().clone(),
			deletion: scheduled_deletion(state),
			created_at: base.created_at(),
			updated_at: base.updated_at(),
			password_changed_at: None,
		});
		self.save(&account).await;
		account
	}

	pub async fn save(&self, account: &Account) {
		let mut tx = self.unit_of_work.begin().await.expect("abrir");
		tx.accounts().save(account).await.expect("guardar");
		tx.commit().await.expect("confirmar");
	}

	/// Guarda una cuenta ya hecha (estados y orígenes que T-02 no crea).
	pub async fn seed(
		&self,
		email: &str,
		alias: Option<&str>,
		state: AccountState,
		origin: AccountOrigin,
	) -> Account {
		let account = account_with(email, alias, state, origin);
		let mut tx = self.unit_of_work.begin().await.expect("abrir");
		tx.accounts().save(&account).await.expect("guardar");
		tx.commit().await.expect("confirmar");
		account
	}
}

pub fn profile(email: &str, alias: Option<&str>) -> Profile {
	Profile::restore(
		Email::parse(email).unwrap(),
		PersonName::parse("Ana").unwrap(),
		PersonName::parse("Gómez").unwrap(),
		BirthDate::parse("1990-01-01").unwrap(),
		alias.map(|a| identity_provider::identity_and_accounts::domain::Alias::parse(a).unwrap()),
		None,
	)
}

/// An account `en borrado` always knows when its data go and what it was.
pub fn scheduled_deletion(state: AccountState) -> Option<ScheduledDeletion> {
	(state == AccountState::PendingDeletion).then(|| ScheduledDeletion {
		due_at: Timestamp::from_epoch_secs(T0 + DELETION_GRACE_SECS),
		previous: AccountState::Active,
		cancel_link: None,
	})
}

pub fn account_with(
	email: &str,
	alias: Option<&str>,
	state: AccountState,
	origin: AccountOrigin,
) -> Account {
	Account::restore(RestoredAccount {
		id: AccountId::generate().unwrap(),
		state,
		origin,
		email_verified: state == AccountState::Active,
		admin_role: AdminRole::NotGranted,
		profile: profile(email, alias),
		password_hash: PasswordHash::restore("$argon2id$v=19$m=19456,t=2,p=1$c2VlZA$c2VlZGhhc2g")
			.unwrap(),
		terms: TermsAcceptance::new("2026-12", Timestamp::from_epoch_secs(T0)),
		deletion: scheduled_deletion(state),
		created_at: Timestamp::from_epoch_secs(T0),
		updated_at: Timestamp::from_epoch_secs(T0),
		password_changed_at: None,
	})
}
