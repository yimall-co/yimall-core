//! Contrato de `UnitOfWork` y de sus repositorios, independiente del
//! adaptador: ciclo de vida de la transacción, cuentas (correo y alias
//! únicos), verificaciones y contadores de ventana.

use std::sync::Arc;

use identity_provider::identity_and_accounts::application::ports::UnitOfWork;
use identity_provider::identity_and_accounts::domain::{
	ALIAS_CONFLICT, Account, AccountId, AccountOrigin, AccountState, AdminRole, Alias,
	BACKUP_CODE_COUNT, BackupCodeEntry, BackupCodeSet, BirthDate, BrowserToken, Email,
	EncryptedSecret, FactorKind, FactorStatus, NONCE_LEN, PasswordHash, PersonName, Phone, Profile,
	RegistrationVerification, RestoredAccount, SecondFactor, SourceIp, SubmitOutcome,
	TermsAcceptance,
};
use identity_provider::shared_kernel::{DomainError, Timestamp};

use super::harness::{T0, account_with};

fn at(offset: i64) -> Timestamp {
	Timestamp::from_epoch_secs(T0 + offset)
}

fn email(raw: &str) -> Email {
	Email::parse(raw).unwrap()
}

fn hash(tag: &str) -> PasswordHash {
	PasswordHash::restore(&format!("$argon2id$v=19$m=19456,t=2,p=1$c2FsdA${tag}")).unwrap()
}

fn verification(account: &Account, token: &BrowserToken) -> RegistrationVerification {
	RegistrationVerification::issue(
		account.id().clone(),
		account.email().clone(),
		hash("codigo"),
		token.hash(),
		at(0),
	)
}

async fn save_account(uow: &Arc<dyn UnitOfWork>, account: &Account) -> Result<(), DomainError> {
	let mut tx = uow.begin().await.expect("abrir");
	tx.accounts().save(account).await?;
	tx.commit().await
}

async fn find(uow: &Arc<dyn UnitOfWork>, raw_email: &str) -> Option<Account> {
	let mut tx = uow.begin().await.expect("abrir");
	tx.accounts()
		.find_by_email(&email(raw_email))
		.await
		.expect("buscar")
}

pub async fn a_transaction_commits(uow: Arc<dyn UnitOfWork>) {
	let tx = uow.begin().await.expect("abrir la transacción");
	tx.commit().await.expect("confirmar");
}

/// Soltar una transacción sin confirmar no falla y devuelve la conexión: la
/// siguiente transacción se abre y confirma.
pub async fn a_dropped_transaction_is_discarded_and_releases_its_resources(
	uow: Arc<dyn UnitOfWork>,
) {
	let tx = uow.begin().await.expect("abrir la transacción");
	drop(tx);
	uow.begin()
		.await
		.expect("abrir tras soltar")
		.commit()
		.await
		.expect("confirmar");
}

/// Más transacciones consecutivas que conexiones del pool (12 en las
/// pruebas): si alguna no liberara su conexión, el pool se agotaría.
pub async fn many_sequential_transactions_do_not_leak_resources(uow: Arc<dyn UnitOfWork>) {
	for round in 0..40 {
		let tx = uow.begin().await.expect("abrir la transacción");
		if round % 2 == 0 {
			tx.commit().await.expect("confirmar");
		} else {
			drop(tx);
		}
	}
}

/// Varias transacciones a la vez terminan (se serializan o corren en
/// paralelo, según el adaptador) sin bloquearse entre sí.
pub async fn concurrent_transactions_all_finish(uow: Arc<dyn UnitOfWork>) {
	let mut tasks = Vec::new();
	for _ in 0..8 {
		let uow = Arc::clone(&uow);
		tasks.push(tokio::spawn(async move {
			uow.begin()
				.await
				.expect("abrir")
				.commit()
				.await
				.expect("confirmar");
		}));
	}
	for task in tasks {
		task.await.expect("la tarea no debe fallar");
	}
}

// --- Cuentas ---

/// Todos los campos sobreviven a guardar y rehidratar (incluido el teléfono, el
/// alias con su capitalización y la aceptación de términos).
pub async fn an_account_survives_a_round_trip_with_every_field(uow: Arc<dyn UnitOfWork>) {
	let profile = Profile::restore(
		email("ana@yimall.co"),
		PersonName::parse("Ana María").unwrap(),
		PersonName::parse("Gómez Núñez").unwrap(),
		BirthDate::parse("1990-02-28").unwrap(),
		Some(Alias::parse("Ana.Gomez").unwrap()),
		Some(Phone::parse("+573001234567").unwrap()),
	);
	let account = Account::restore(RestoredAccount {
		id: AccountId::generate().unwrap(),
		state: AccountState::Pending,
		origin: AccountOrigin::Invitation,
		email_verified: false,
		admin_role: AdminRole::NotGranted,
		profile,
		password_hash: hash("clave"),
		terms: TermsAcceptance::new("2026-12", at(5)),
		deletion: None,
		created_at: at(1),
		updated_at: at(2),
		password_changed_at: Some(at(7)),
	});
	save_account(&uow, &account).await.expect("guardar");

	// el correo se busca sin distinguir mayúsculas
	let found = find(&uow, "ANA@Yimall.CO").await.expect("cuenta");
	assert_eq!(found.id(), account.id());
	assert_eq!(found.state(), AccountState::Pending);
	assert_eq!(found.origin(), AccountOrigin::Invitation);
	assert!(!found.email_verified());
	assert_eq!(found.email().as_str(), "ana@yimall.co");
	assert_eq!(found.profile().given_name().as_str(), "Ana María");
	assert_eq!(found.profile().family_name().as_str(), "Gómez Núñez");
	assert_eq!(found.profile().birth_date().date().to_iso(), "1990-02-28");
	assert_eq!(found.profile().alias().unwrap().as_str(), "Ana.Gomez");
	assert_eq!(found.profile().phone().unwrap().as_str(), "+573001234567");
	assert_eq!(found.password_hash(), &hash("clave"));
	assert_eq!(found.terms().version(), "2026-12");
	assert_eq!(found.terms().accepted_at(), at(5));
	assert_eq!(found.created_at(), at(1));
	assert_eq!(found.updated_at(), at(2));
	assert_eq!(found.password_changed_at(), Some(at(7)));

	// un cambio posterior también se guarda sobre la fila existente
	let mut changed = found;
	changed.verify_email(at(8)).unwrap();
	changed.change_password(hash("otra"), at(9)).unwrap();
	save_account(&uow, &changed)
		.await
		.expect("guardar el cambio");
	let found = find(&uow, "ana@yimall.co").await.expect("cuenta");
	assert_eq!(found.password_changed_at(), Some(at(9)));
	assert!(find(&uow, "otra@yimall.co").await.is_none());
}

// US-017 @FR-062 @FR-104: el rol se guarda, se lee y se conserva al
// desactivar la cuenta
pub async fn the_admin_role_round_trips_and_survives_deactivation(uow: Arc<dyn UnitOfWork>) {
	let base = account_with(
		"admin@yimall.co",
		None,
		AccountState::Active,
		AccountOrigin::AdminCreated,
	);
	let with = |state: AccountState, role: AdminRole| {
		Account::restore(RestoredAccount {
			id: base.id().clone(),
			state,
			origin: base.origin(),
			email_verified: true,
			admin_role: role,
			profile: base.profile().clone(),
			password_hash: base.password_hash().clone(),
			terms: base.terms().clone(),
			deletion: None,
			created_at: base.created_at(),
			updated_at: base.updated_at(),
			password_changed_at: None,
		})
	};
	save_account(&uow, &with(AccountState::Active, AdminRole::NotGranted))
		.await
		.expect("sin rol");
	assert_eq!(
		find(&uow, "admin@yimall.co").await.unwrap().admin_role(),
		AdminRole::NotGranted
	);
	save_account(&uow, &with(AccountState::Active, AdminRole::Granted))
		.await
		.expect("con rol");
	assert_eq!(
		find(&uow, "admin@yimall.co").await.unwrap().admin_role(),
		AdminRole::Granted
	);
	save_account(&uow, &with(AccountState::Deactivated, AdminRole::Granted))
		.await
		.expect("desactivada");
	let found = find(&uow, "admin@yimall.co").await.unwrap();
	assert_eq!(found.state(), AccountState::Deactivated);
	assert_eq!(found.admin_role(), AdminRole::Granted);
}

pub async fn saving_an_account_again_updates_it_in_place(uow: Arc<dyn UnitOfWork>) {
	let mut account = account_with(
		"ana@yimall.co",
		Some("ana.gomez"),
		AccountState::Pending,
		AccountOrigin::SelfRegistration,
	);
	save_account(&uow, &account).await.expect("alta");
	account.verify_email(at(30)).unwrap();
	save_account(&uow, &account).await.expect("actualización");

	let found = find(&uow, "ana@yimall.co").await.unwrap();
	assert_eq!(found.state(), AccountState::Active);
	assert!(found.email_verified());
	assert_eq!(found.updated_at(), at(30));
	assert_eq!(found.created_at(), at(0));
	// sigue siendo una sola cuenta: su propio alias no choca consigo misma
	let mut tx = uow.begin().await.unwrap();
	assert!(
		!tx.accounts()
			.alias_taken(&Alias::parse("ana.gomez").unwrap(), Some(account.id()))
			.await
			.unwrap()
	);
}

/// FR-016, BR-003: la clave del alias ignora mayúsculas; la ocupa toda cuenta
/// que no esté borrada (también la pendiente); el choque al guardar es un
/// `Conflict` de alias.
pub async fn the_alias_key_ignores_case_and_deleted_accounts_free_it(uow: Arc<dyn UnitOfWork>) {
	let mut first = account_with(
		"ana@yimall.co",
		Some("Ana.Gomez"),
		AccountState::Pending,
		AccountOrigin::SelfRegistration,
	);
	save_account(&uow, &first).await.expect("alta");

	let mut tx = uow.begin().await.unwrap();
	let probe = Alias::parse("ana.GOMEZ").unwrap();
	assert!(tx.accounts().alias_taken(&probe, None).await.unwrap());
	assert!(
		!tx.accounts()
			.alias_taken(&probe, Some(first.id()))
			.await
			.unwrap(),
		"se excluye la cuenta que se reemplaza"
	);
	assert!(
		!tx.accounts()
			.alias_taken(&Alias::parse("otro.alias").unwrap(), None)
			.await
			.unwrap()
	);
	drop(tx);

	let second = account_with(
		"luis@yimall.co",
		Some("ANA.gomez"),
		AccountState::Pending,
		AccountOrigin::SelfRegistration,
	);
	assert_eq!(
		save_account(&uow, &second).await,
		Err(DomainError::conflict(ALIAS_CONFLICT))
	);
	assert!(find(&uow, "luis@yimall.co").await.is_none());

	// la cuenta borrada ya no ocupa el alias
	let restored = RestoredAccount {
		id: first.id().clone(),
		state: AccountState::Deleted,
		origin: AccountOrigin::SelfRegistration,
		email_verified: false,
		admin_role: AdminRole::NotGranted,
		profile: first.profile().clone(),
		password_hash: first.password_hash().clone(),
		terms: first.terms().clone(),
		deletion: None,
		created_at: first.created_at(),
		updated_at: first.updated_at(),
		password_changed_at: None,
	};
	first = Account::restore(restored);
	save_account(&uow, &first).await.expect("pasa a borrada");
	save_account(&uow, &second)
		.await
		.expect("el alias quedó libre");
}

pub async fn two_accounts_cannot_share_an_email(uow: Arc<dyn UnitOfWork>) {
	let first = account_with(
		"ana@yimall.co",
		None,
		AccountState::Pending,
		AccountOrigin::SelfRegistration,
	);
	save_account(&uow, &first).await.expect("alta");
	let twin = account_with(
		"ANA@yimall.co",
		None,
		AccountState::Pending,
		AccountOrigin::SelfRegistration,
	);
	assert!(matches!(
		save_account(&uow, &twin).await,
		Err(DomainError::Conflict { .. })
	));
}

// --- Verificaciones ---

/// Una verificación por cuenta: la nueva sustituye a la anterior y su token
/// anterior deja de encontrarse (FR-007, FR-011).
pub async fn a_verification_replaces_the_previous_one_of_its_account(uow: Arc<dyn UnitOfWork>) {
	let account = account_with(
		"ana@yimall.co",
		None,
		AccountState::Pending,
		AccountOrigin::SelfRegistration,
	);
	save_account(&uow, &account).await.expect("alta");
	let (first_token, second_token) = (
		BrowserToken::generate().unwrap(),
		BrowserToken::generate().unwrap(),
	);

	let mut tx = uow.begin().await.unwrap();
	tx.verifications()
		.save(&verification(&account, &first_token))
		.await
		.unwrap();
	tx.commit().await.unwrap();
	let mut tx = uow.begin().await.unwrap();
	tx.verifications()
		.save(&verification(&account, &second_token))
		.await
		.unwrap();
	tx.commit().await.unwrap();

	let mut tx = uow.begin().await.unwrap();
	assert!(
		tx.verifications()
			.find_by_browser_token(&first_token.hash())
			.await
			.unwrap()
			.is_none()
	);
	let found = tx
		.verifications()
		.find_by_browser_token(&second_token.hash())
		.await
		.unwrap()
		.expect("la nueva");
	assert_eq!(found.account_id(), account.id());
	assert_eq!(found.email().as_str(), "ana@yimall.co");
	assert_eq!(found.code_hash(), &hash("codigo"));
	assert_eq!(found.issued_at(), at(0));
	assert_eq!(found.expires_at(), at(600));
	assert!(
		tx.verifications()
			.find_by_browser_token(&BrowserToken::generate().unwrap().hash())
			.await
			.unwrap()
			.is_none()
	);
}

/// Fallos y consumo sobreviven a guardar y leer.
pub async fn verification_state_round_trips(uow: Arc<dyn UnitOfWork>) {
	let account = account_with(
		"ana@yimall.co",
		None,
		AccountState::Pending,
		AccountOrigin::SelfRegistration,
	);
	save_account(&uow, &account).await.expect("alta");
	let token = BrowserToken::generate().unwrap();
	let mut v = verification(&account, &token);
	assert_eq!(v.submit(at(1), false), SubmitOutcome::Rejected);
	assert_eq!(v.submit(at(2), false), SubmitOutcome::Rejected);
	let mut tx = uow.begin().await.unwrap();
	tx.verifications().save(&v).await.unwrap();
	tx.commit().await.unwrap();

	let mut tx = uow.begin().await.unwrap();
	let mut found = tx
		.verifications()
		.find_by_browser_token(&token.hash())
		.await
		.unwrap()
		.unwrap();
	assert_eq!(found.failed_attempts(), 2);
	assert!(found.consumed_at().is_none());
	assert_eq!(found.submit(at(3), true), SubmitOutcome::Accepted);
	tx.verifications().save(&found).await.unwrap();
	tx.commit().await.unwrap();

	let mut tx = uow.begin().await.unwrap();
	let consumed = tx
		.verifications()
		.find_by_browser_token(&token.hash())
		.await
		.unwrap()
		.unwrap();
	assert_eq!(consumed.consumed_at(), Some(at(3)));
	assert_eq!(consumed.failed_attempts(), 2);
}

// --- Contadores ---

pub async fn the_send_window_counts_purges_and_releases(uow: Arc<dyn UnitOfWork>) {
	let ana = email("ana@yimall.co");
	let mut tx = uow.begin().await.unwrap();
	let empty = tx
		.verification_sends()
		.window(&ana, at(-900))
		.await
		.unwrap();
	assert_eq!((empty.count, empty.oldest), (0, None));
	tx.verification_sends().reserve(&ana, at(0)).await.unwrap();
	let middle = tx
		.verification_sends()
		.reserve(&ana, at(300))
		.await
		.unwrap();
	tx.verification_sends()
		.reserve(&ana, at(600))
		.await
		.unwrap();
	tx.verification_sends()
		.reserve(&email("luis@yimall.co"), at(10))
		.await
		.unwrap();
	let full = tx
		.verification_sends()
		.window(&ana, at(-900))
		.await
		.unwrap();
	assert_eq!((full.count, full.oldest), (3, Some(at(0))));
	tx.commit().await.unwrap();

	// solo cuentan los posteriores a `since`; los demás se descartan
	let mut tx = uow.begin().await.unwrap();
	let slid = tx.verification_sends().window(&ana, at(0)).await.unwrap();
	assert_eq!((slid.count, slid.oldest), (2, Some(at(300))));
	let other = tx
		.verification_sends()
		.window(&email("luis@yimall.co"), at(-900))
		.await
		.unwrap();
	assert_eq!(other.count, 1, "cada correo tiene su contador");
	tx.verification_sends().release(middle).await.unwrap();
	let released = tx.verification_sends().window(&ana, at(0)).await.unwrap();
	assert_eq!((released.count, released.oldest), (1, Some(at(600))));
	tx.commit().await.unwrap();

	let mut tx = uow.begin().await.unwrap();
	let gone = tx
		.verification_sends()
		.window(&ana, at(-900))
		.await
		.unwrap();
	assert_eq!(
		gone.count, 1,
		"el envío de T0 se purgó y el liberado no vuelve"
	);
}

pub async fn the_attempt_window_counts_per_ip_and_purges_the_expired(uow: Arc<dyn UnitOfWork>) {
	let a = SourceIp::new("203.0.113.7".parse().unwrap());
	let b = SourceIp::new("2001:db8::1".parse().unwrap());
	let mut tx = uow.begin().await.unwrap();
	let empty = tx
		.registration_attempts()
		.lock_window(&a, at(-3600))
		.await
		.unwrap();
	assert_eq!(empty.count, 0);
	tx.registration_attempts().record(&a, at(0)).await.unwrap();
	tx.registration_attempts().record(&a, at(10)).await.unwrap();
	tx.registration_attempts().record(&b, at(20)).await.unwrap();
	let for_a = tx
		.registration_attempts()
		.lock_window(&a, at(-3600))
		.await
		.unwrap();
	assert_eq!((for_a.count, for_a.oldest), (2, Some(at(0))));
	let for_b = tx
		.registration_attempts()
		.lock_window(&b, at(-3600))
		.await
		.unwrap();
	assert_eq!((for_b.count, for_b.oldest), (1, Some(at(20))));
	tx.commit().await.unwrap();

	// el intento exactamente en `since` ya no cuenta y se descarta
	let mut tx = uow.begin().await.unwrap();
	let slid = tx
		.registration_attempts()
		.lock_window(&a, at(0))
		.await
		.unwrap();
	assert_eq!((slid.count, slid.oldest), (1, Some(at(10))));
	tx.commit().await.unwrap();
	let mut tx = uow.begin().await.unwrap();
	let again = tx
		.registration_attempts()
		.lock_window(&a, at(-3600))
		.await
		.unwrap();
	assert_eq!(again.count, 1, "la purga se confirmó");
}

// --- Transacciones ---

pub async fn dropped_writes_are_discarded(uow: Arc<dyn UnitOfWork>) {
	let account = account_with(
		"ana@yimall.co",
		Some("ana.gomez"),
		AccountState::Pending,
		AccountOrigin::SelfRegistration,
	);
	let token = BrowserToken::generate().unwrap();
	let ip = SourceIp::new("203.0.113.7".parse().unwrap());
	let mut tx = uow.begin().await.unwrap();
	tx.accounts().save(&account).await.unwrap();
	tx.verifications()
		.save(&verification(&account, &token))
		.await
		.unwrap();
	tx.verification_sends()
		.reserve(account.email(), at(0))
		.await
		.unwrap();
	tx.registration_attempts().record(&ip, at(0)).await.unwrap();
	drop(tx);

	let mut tx = uow.begin().await.unwrap();
	assert!(
		tx.accounts()
			.find_by_email(account.email())
			.await
			.unwrap()
			.is_none()
	);
	assert!(
		tx.verifications()
			.find_by_browser_token(&token.hash())
			.await
			.unwrap()
			.is_none()
	);
	assert_eq!(
		tx.verification_sends()
			.window(account.email(), at(-900))
			.await
			.unwrap()
			.count,
		0
	);
	assert_eq!(
		tx.registration_attempts()
			.lock_window(&ip, at(-3600))
			.await
			.unwrap()
			.count,
		0
	);
}

/// FR-011: con el candado del correo, varias altas simultáneas ven el
/// resultado de la primera y solo una crea la cuenta.
pub async fn the_email_lock_serializes_concurrent_creators(uow: Arc<dyn UnitOfWork>) {
	let target = email("ana@yimall.co");
	let mut tasks = Vec::new();
	for _ in 0..8 {
		let uow = Arc::clone(&uow);
		let target = target.clone();
		tasks.push(tokio::spawn(async move {
			let mut tx = uow.begin().await.expect("abrir");
			tx.accounts().lock_email(&target).await.expect("candado");
			let created = if tx
				.accounts()
				.find_by_email(&target)
				.await
				.expect("buscar")
				.is_none()
			{
				let account = account_with(
					"ana@yimall.co",
					None,
					AccountState::Pending,
					AccountOrigin::SelfRegistration,
				);
				tx.accounts().save(&account).await.expect("guardar");
				true
			} else {
				false
			};
			// retener el candado un instante para que las demás esperen
			tokio::time::sleep(std::time::Duration::from_millis(20)).await;
			tx.commit().await.expect("confirmar");
			created
		}));
	}
	let mut created = 0;
	for task in tasks {
		if task.await.expect("la tarea no debe fallar") {
			created += 1;
		}
	}
	assert_eq!(created, 1, "solo una alta crea la cuenta");
}

// --- Segundos factores y códigos de respaldo (US-012) ---

fn sealed(tag: u8) -> EncryptedSecret {
	EncryptedSecret::seal([tag; NONCE_LEN], &[tag.wrapping_add(1); 36]).unwrap()
}

fn active_account(raw_email: &str) -> Account {
	account_with(
		raw_email,
		None,
		AccountState::Active,
		AccountOrigin::SelfRegistration,
	)
}

fn backup_set(account: &Account, used: &[usize]) -> BackupCodeSet {
	let entries = (0..BACKUP_CODE_COUNT)
		.map(|n| {
			BackupCodeEntry::restore(
				hash(&format!("codigo{n:02}")),
				used.contains(&n)
					.then(|| at(60 + i64::try_from(n).unwrap())),
			)
		})
		.collect();
	BackupCodeSet::restore(account.id().clone(), at(30), entries).unwrap()
}

/// `find_by_id` encuentra la cuenta en cualquier estado y no inventa otras.
pub async fn an_account_is_found_by_its_sub(uow: Arc<dyn UnitOfWork>) {
	let account = active_account("ana@yimall.co");
	save_account(&uow, &account).await.unwrap();
	let mut tx = uow.begin().await.unwrap();
	let found = tx
		.accounts()
		.find_by_id(account.id())
		.await
		.unwrap()
		.expect("existe");
	assert_eq!(found.email(), account.email());
	assert!(
		tx.accounts()
			.find_by_id(&AccountId::generate().unwrap())
			.await
			.unwrap()
			.is_none()
	);
}

/// Un factor viaja completo ida y vuelta, hay uno por (cuenta, tipo) y
/// guardar de nuevo lo actualiza.
pub async fn second_factors_round_trip_and_are_unique_per_account_and_kind(
	uow: Arc<dyn UnitOfWork>,
) {
	let (ana, eva) = (
		active_account("ana@yimall.co"),
		active_account("eva@yimall.co"),
	);
	save_account(&uow, &ana).await.unwrap();
	save_account(&uow, &eva).await.unwrap();

	let mut tx = uow.begin().await.unwrap();
	assert!(tx.second_factors().list(ana.id()).await.unwrap().is_empty());
	assert!(
		tx.second_factors()
			.find(ana.id(), FactorKind::Totp)
			.await
			.unwrap()
			.is_none()
	);
	let mut totp = SecondFactor::begin_totp_enrollment(ana.id().clone(), sealed(1), at(5));
	tx.second_factors().save(&totp).await.unwrap();
	tx.second_factors()
		.save(&SecondFactor::store_email(ana.id().clone(), at(6)))
		.await
		.unwrap();
	tx.second_factors()
		.save(&SecondFactor::store_totp(
			eva.id().clone(),
			sealed(9),
			11,
			at(7),
		))
		.await
		.unwrap();
	tx.commit().await.unwrap();

	let mut tx = uow.begin().await.unwrap();
	let stored = tx
		.second_factors()
		.find(ana.id(), FactorKind::Totp)
		.await
		.unwrap()
		.expect("guardado");
	assert_eq!(stored.status(), FactorStatus::Pending);
	assert_eq!(stored.secret().unwrap().as_bytes(), sealed(1).as_bytes());
	assert_eq!(stored.last_accepted_step(), None);
	assert_eq!(stored.confirmed_at(), None);
	assert_eq!(stored.created_at(), at(5));
	assert_eq!(tx.second_factors().list(ana.id()).await.unwrap().len(), 2);
	let eva_totp = tx
		.second_factors()
		.find(eva.id(), FactorKind::Totp)
		.await
		.unwrap()
		.unwrap();
	assert_eq!(eva_totp.last_accepted_step(), Some(11));
	assert_eq!(eva_totp.confirmed_at(), Some(at(7)));
	assert_eq!(tx.second_factors().list(eva.id()).await.unwrap().len(), 1);
	let email = tx
		.second_factors()
		.find(ana.id(), FactorKind::Email)
		.await
		.unwrap()
		.unwrap();
	assert!(email.secret().is_none() && email.is_active());

	// Confirmar y volver a guardar actualiza en su sitio.
	totp.confirm_totp(42, at(20)).unwrap();
	tx.second_factors().save(&totp).await.unwrap();
	let updated = tx
		.second_factors()
		.find(ana.id(), FactorKind::Totp)
		.await
		.unwrap()
		.unwrap();
	assert!(updated.is_active());
	assert_eq!(updated.last_accepted_step(), Some(42));
	assert_eq!(updated.confirmed_at(), Some(at(20)));
	assert_eq!(tx.second_factors().list(ana.id()).await.unwrap().len(), 2);

	// Un secreto nuevo sustituye al anterior.
	let replaced = SecondFactor::begin_totp_enrollment(ana.id().clone(), sealed(3), at(30));
	tx.second_factors().save(&replaced).await.unwrap();
	let back = tx
		.second_factors()
		.find(ana.id(), FactorKind::Totp)
		.await
		.unwrap()
		.unwrap();
	assert_eq!(back.status(), FactorStatus::Pending);
	assert_eq!(back.secret().unwrap().as_bytes(), sealed(3).as_bytes());
	assert_eq!(back.last_accepted_step(), None);
}

/// El conjunto de códigos viaja completo (con sus marcas de uso) y guardar
/// otro lo **sustituye** por entero; los de cada cuenta son independientes.
pub async fn backup_codes_round_trip_and_saving_replaces_the_whole_set(uow: Arc<dyn UnitOfWork>) {
	let (ana, eva) = (
		active_account("ana@yimall.co"),
		active_account("eva@yimall.co"),
	);
	save_account(&uow, &ana).await.unwrap();
	save_account(&uow, &eva).await.unwrap();

	let mut tx = uow.begin().await.unwrap();
	assert!(tx.backup_codes().find(ana.id()).await.unwrap().is_none());
	tx.backup_codes()
		.save(&backup_set(&ana, &[2, 7]))
		.await
		.unwrap();
	tx.backup_codes()
		.save(&backup_set(&eva, &[]))
		.await
		.unwrap();
	tx.commit().await.unwrap();

	let mut tx = uow.begin().await.unwrap();
	let stored = tx.backup_codes().find(ana.id()).await.unwrap().unwrap();
	assert_eq!(stored.issued_at(), at(30));
	assert_eq!(stored.entries().len(), BACKUP_CODE_COUNT);
	assert_eq!(stored.unused_count(), BACKUP_CODE_COUNT - 2);
	assert_eq!(stored.entries()[2].used_at(), Some(at(62)));
	assert_eq!(stored.entries()[7].used_at(), Some(at(67)));
	assert_eq!(stored.entries()[3].hash(), &hash("codigo03"));
	assert!(!stored.entries()[3].is_used());

	// Marcar uno más y guardar conserva el orden y las marcas.
	let mut again = stored.clone();
	again.mark_used(0, at(90)).unwrap();
	tx.backup_codes().save(&again).await.unwrap();
	let after = tx.backup_codes().find(ana.id()).await.unwrap().unwrap();
	assert_eq!(after.unused_count(), BACKUP_CODE_COUNT - 3);
	assert_eq!(after.entries()[0].used_at(), Some(at(90)));
	assert_eq!(after.entries()[5].hash(), &hash("codigo05"));

	// Un conjunto nuevo reemplaza al anterior entero.
	let fresh = BackupCodeSet::issue(
		ana.id().clone(),
		(0..BACKUP_CODE_COUNT)
			.map(|n| hash(&format!("nuevo{n:03}")))
			.collect(),
		at(100),
	)
	.unwrap();
	tx.backup_codes().save(&fresh).await.unwrap();
	let replaced = tx.backup_codes().find(ana.id()).await.unwrap().unwrap();
	assert_eq!(replaced.unused_count(), BACKUP_CODE_COUNT);
	assert_eq!(replaced.issued_at(), at(100));
	assert_eq!(replaced.entries()[0].hash(), &hash("nuevo000"));
	assert!(
		replaced
			.entries()
			.iter()
			.all(|e| !e.hash().as_phc().ends_with("codigo00"))
	);
	// El de la otra cuenta no cambió.
	let other = tx.backup_codes().find(eva.id()).await.unwrap().unwrap();
	assert_eq!(other.entries()[0].hash(), &hash("codigo00"));
}

/// Factores y códigos exigen una cuenta existente.
pub async fn factors_and_codes_need_an_existing_account(uow: Arc<dyn UnitOfWork>) {
	let ghost = active_account("fantasma@yimall.co");
	let mut tx = uow.begin().await.unwrap();
	assert!(
		tx.second_factors()
			.save(&SecondFactor::store_email(ghost.id().clone(), at(1)))
			.await
			.is_err()
	);
	drop(tx);
	let mut tx = uow.begin().await.unwrap();
	assert!(
		tx.backup_codes()
			.save(&backup_set(&ghost, &[]))
			.await
			.is_err()
	);
}

/// Soltar la transacción descarta los factores y códigos escritos.
pub async fn dropped_factor_writes_are_discarded(uow: Arc<dyn UnitOfWork>) {
	let ana = active_account("ana@yimall.co");
	save_account(&uow, &ana).await.unwrap();
	let mut tx = uow.begin().await.unwrap();
	tx.second_factors()
		.save(&SecondFactor::store_email(ana.id().clone(), at(1)))
		.await
		.unwrap();
	tx.backup_codes()
		.save(&backup_set(&ana, &[]))
		.await
		.unwrap();
	drop(tx);
	let mut tx = uow.begin().await.unwrap();
	assert!(tx.second_factors().list(ana.id()).await.unwrap().is_empty());
	assert!(tx.backup_codes().find(ana.id()).await.unwrap().is_none());
}

/// Con el candado de la cuenta, varios escritores simultáneos se serializan:
/// el contador leído-y-escrito no pierde actualizaciones.
pub async fn the_account_lock_serializes_concurrent_factor_writers(uow: Arc<dyn UnitOfWork>) {
	let ana = active_account("ana@yimall.co");
	save_account(&uow, &ana).await.unwrap();
	let mut tx = uow.begin().await.unwrap();
	let factor = SecondFactor::store_totp(ana.id().clone(), sealed(1), 0, at(1));
	tx.second_factors().save(&factor).await.unwrap();
	tx.commit().await.unwrap();

	let mut tasks = Vec::new();
	for _ in 0..8 {
		let (uow, id) = (Arc::clone(&uow), ana.id().clone());
		tasks.push(tokio::spawn(async move {
			let mut tx = uow.begin().await.expect("abrir");
			tx.second_factors()
				.lock_account(&id)
				.await
				.expect("candado");
			let mut factor = tx
				.second_factors()
				.find(&id, FactorKind::Totp)
				.await
				.expect("buscar")
				.expect("existe");
			let next = factor.last_accepted_step().unwrap() + 1;
			factor.record_accepted_step(next).unwrap();
			tokio::time::sleep(std::time::Duration::from_millis(20)).await;
			tx.second_factors().save(&factor).await.expect("guardar");
			tx.commit().await.expect("confirmar");
		}));
	}
	for task in tasks {
		task.await.expect("la tarea no debe fallar");
	}
	let mut tx = uow.begin().await.unwrap();
	let last = tx
		.second_factors()
		.find(ana.id(), FactorKind::Totp)
		.await
		.unwrap()
		.unwrap()
		.last_accepted_step();
	assert_eq!(last, Some(8), "ninguna actualización se perdió");
}
