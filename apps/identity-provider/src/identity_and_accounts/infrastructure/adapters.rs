//! Construcción de los adaptadores del contexto (memoria o PostgreSQL), al
//! estilo de `AuditAdapters`. `app.rs` los cablea en T-05.

use std::sync::Arc;

use async_trait::async_trait;

use super::admin_auth::StaticTokenAdminAuthenticator;
use super::argon2_hasher::Argon2idPasswordHasher;
use super::dev_email_sender::DevEmailSender;
use super::local_leaked_passwords::LocalLeakedPasswords;
use super::memory::InMemoryStore;
use super::postgres::{
	self, PgPool, PoolSettings, PostgresAccountQueries, PostgresOutboxStore, PostgresUnitOfWork,
	StorageInitError,
};
use super::system_clock::SystemClock;
use super::totp_cipher::{
	AesGcmSecretCipher, TOTP_KEY_VAR, TotpKey, TotpKeyError, UnconfiguredSecretCipher,
};
use crate::identity_and_accounts::application::ports::{
	AccountAuditQueries, AccountQuery, AccountView, AdminAuthenticator, AdministratorQuery, Clock,
	EmailSender, HousekeepingStore, LeakedPasswordCheck, PasswordHasher, PurgeReport, SecretCipher,
	UnitOfWork,
};
use crate::identity_and_accounts::application::ports::{AuditEventFilter, AuditEventPage};
use crate::identity_and_accounts::application::{
	CheckAdministrator, ConfirmTotp, DefineFirstAdministrator, EnrollTotp, EraseDueAccounts,
	FindAccountByEmail, GenerateBackupCodes, LegalDocuments, ListSecondFactors,
	ManageAccountLifecycle, ManageAdminRole, MyAccount, MyAccountPorts, PurgeExpired, QueryAccount,
	QueryAccountAuditEvents, RegisterAccount, RegistrationPolicy, ResendVerificationCode,
	SetPassword, StoreEmailFactor, StoreTotpFactor, UseBackupCode, ValidateAccountData,
	VerifyCredentials, VerifyEmail, VerifyTotp,
};
use crate::identity_and_accounts::domain::{AccountId, AdministratorStanding};
use crate::identity_and_accounts::interface::http::IdentityHttpState;
use crate::outbox::{EventId, FailedEvent, OutboxStore, PendingMessage, RelayBatch};
use crate::shared_kernel::DomainError;
use crate::shared_kernel::Timestamp;

/// Límite de cuerpo por omisión del router de este contexto: los formularios
/// y las API de cuentas envían cuerpos pequeños.
const DEFAULT_MAX_BODY_BYTES: usize = 64 * 1024;

/// Emisor que muestra la aplicación de autenticación junto a la cuenta.
const TOTP_ISSUER: &str = "Yimall";

#[derive(Clone)]
pub struct IdentityAdapters {
	pub unit_of_work: Arc<dyn UnitOfWork>,
	/// Lectura de cuenta por `sub` (US-013). Con
	/// [`IdentityAdapters::with_unit_of_work`] queda **no disponible** hasta
	/// que se asigne con [`IdentityAdapters::with_queries`].
	pub account_query: Arc<dyn AccountQuery>,
	/// Lectura del rol de administrador (US-017); ver `account_query`.
	pub administrator_query: Arc<dyn AdministratorQuery>,
	pub clock: Arc<dyn Clock>,
	/// Autenticación de la API de administración. Por defecto, cerrada:
	/// deniega todo hasta configurar un token.
	pub admin_authenticator: Arc<dyn AdminAuthenticator>,
	/// Argon2id con los parámetros mínimos de BR-026.
	pub password_hasher: Arc<dyn PasswordHasher>,
	/// Lista local estática embebida (decisión 3 del ODD).
	pub leaked_passwords: Arc<dyn LeakedPasswordCheck>,
	/// La API con su respaldo local, para las contraseñas que elige la persona
	/// en este contexto (FR-082). Por defecto, solo la lista local. La
	/// recuperación no la usa: `authentication` ya consultó la API.
	pub chosen_passwords: Arc<dyn LeakedPasswordCheck>,
	/// Adaptador de **desarrollo**: guarda los correos en un buffer y no los
	/// envía. El cableado lo sustituye por `SmtpEmailSender` cuando
	/// `IDP_SMTP_URL` está definida.
	pub email_sender: Arc<dyn EmailSender>,
	/// Cifrado del secreto TOTP en reposo (decisión 11). Por defecto, **sin
	/// clave**: los casos de uso de TOTP fallan cerrados hasta configurarla
	/// con [`IdentityAdapters::with_totp_cipher`] o
	/// [`IdentityAdapters::with_totp_key_from_lookup`]. Los códigos de
	/// respaldo y el factor por correo no la necesitan.
	pub totp_cipher: Arc<dyn SecretCipher>,
	/// Lado del relay del *outbox* del contexto (ADR-004, FR-107). Con
	/// [`IdentityAdapters::with_unit_of_work`] queda **no disponible** hasta
	/// que se asigne con [`IdentityAdapters::with_outbox`].
	pub outbox: Arc<dyn OutboxStore>,
	/// Consulta de la auditoría local (US-022); ver `outbox`.
	pub audit_queries: Arc<dyn AccountAuditQueries>,
	/// Limpieza periódica de contadores y verificaciones vencidos; ver
	/// `outbox`.
	pub housekeeping: Arc<dyn HousekeepingStore>,
	/// Enlaces de los términos y la política de datos (FR-142).
	pub legal_documents: LegalDocuments,
}

impl IdentityAdapters {
	/// Almacenamiento en memoria (solo desarrollo y pruebas).
	pub fn in_memory() -> Self {
		let store = InMemoryStore::new();
		Self::with_unit_of_work(Arc::new(store.clone()))
			.with_queries(Arc::new(store.clone()), Arc::new(store.clone()))
			.with_outbox(Arc::new(store.outbox()))
			.with_audit_queries(Arc::new(store.clone()))
			.with_housekeeping(Arc::new(store))
	}

	/// Almacenamiento en PostgreSQL sobre un pool ya abierto (y migrado).
	pub fn postgres(pool: PgPool) -> Self {
		let queries = PostgresAccountQueries::new(pool.clone());
		Self::with_unit_of_work(Arc::new(PostgresUnitOfWork::new(pool.clone())))
			.with_queries(Arc::new(queries.clone()), Arc::new(queries.clone()))
			.with_outbox(Arc::new(PostgresOutboxStore::new(pool)))
			.with_audit_queries(Arc::new(queries.clone()))
			.with_housekeeping(Arc::new(queries))
	}

	/// Abre el pool sobre el esquema del contexto, aplica las migraciones y
	/// devuelve los adaptadores PostgreSQL.
	pub async fn connect_postgres(
		url: &str,
		settings: PoolSettings,
	) -> Result<Self, StorageInitError> {
		let pool = postgres::connect_pool_from_url(url, settings).await?;
		postgres::migrate(&pool).await?;
		Ok(Self::postgres(pool))
	}

	/// Adaptadores por omisión sobre un almacenamiento ya construido (las
	/// pruebas de contrato lo usan para ejecutar los mismos escenarios contra
	/// memoria y PostgreSQL).
	pub fn with_unit_of_work(unit_of_work: Arc<dyn UnitOfWork>) -> Self {
		Self {
			unit_of_work,
			account_query: Arc::new(UnavailableQueries),
			administrator_query: Arc::new(UnavailableQueries),
			clock: Arc::new(SystemClock),
			admin_authenticator: Arc::new(StaticTokenAdminAuthenticator::new(None)),
			password_hasher: Arc::new(Argon2idPasswordHasher::default()),
			leaked_passwords: Arc::new(LocalLeakedPasswords::embedded()),
			chosen_passwords: Arc::new(LocalLeakedPasswords::embedded()),
			email_sender: Arc::new(DevEmailSender::new()),
			totp_cipher: Arc::new(UnconfiguredSecretCipher),
			outbox: Arc::new(UnavailableQueries),
			audit_queries: Arc::new(UnavailableQueries),
			housekeeping: Arc::new(UnavailableQueries),
			legal_documents: LegalDocuments::default(),
		}
	}

	/// *Outbox* del mismo almacenamiento que la `UnitOfWork`.
	pub fn with_outbox(mut self, outbox: Arc<dyn OutboxStore>) -> Self {
		self.outbox = outbox;
		self
	}

	/// Consulta de la auditoría del mismo almacenamiento que la `UnitOfWork`.
	pub fn with_audit_queries(mut self, queries: Arc<dyn AccountAuditQueries>) -> Self {
		self.audit_queries = queries;
		self
	}

	/// Limpieza periódica del mismo almacenamiento que la `UnitOfWork`.
	pub fn with_housekeeping(mut self, store: Arc<dyn HousekeepingStore>) -> Self {
		self.housekeeping = store;
		self
	}

	/// Asigna las consultas de lectura del mismo almacenamiento que la
	/// `UnitOfWork`.
	pub fn with_queries(
		mut self,
		account_query: Arc<dyn AccountQuery>,
		administrator_query: Arc<dyn AdministratorQuery>,
	) -> Self {
		self.account_query = account_query;
		self.administrator_query = administrator_query;
		self
	}

	/// Autentica al administrador con el token estático `IDP_ADMIN_TOKEN`
	/// (adaptador provisional, decisión 5). Sin token (`None` o vacío) la API
	/// deniega todo.
	pub fn with_admin_token(mut self, token: Option<&str>) -> Self {
		self.admin_authenticator = Arc::new(StaticTokenAdminAuthenticator::new(token));
		self
	}

	pub fn with_clock(mut self, clock: Arc<dyn Clock>) -> Self {
		self.clock = clock;
		self
	}

	pub fn with_legal_documents(mut self, documents: LegalDocuments) -> Self {
		self.legal_documents = documents;
		self
	}

	pub fn with_password_hasher(mut self, hasher: Arc<dyn PasswordHasher>) -> Self {
		self.password_hasher = hasher;
		self
	}

	pub fn with_leaked_password_check(mut self, check: Arc<dyn LeakedPasswordCheck>) -> Self {
		self.chosen_passwords = check.clone();
		self.leaked_passwords = check;
		self
	}

	pub fn with_email_sender(mut self, sender: Arc<dyn EmailSender>) -> Self {
		self.email_sender = sender;
		self
	}

	/// Cifrador del secreto TOTP (habilita el TOTP).
	pub fn with_totp_cipher(mut self, cipher: Arc<dyn SecretCipher>) -> Self {
		self.totp_cipher = cipher;
		self
	}

	/// Configura el cifrado TOTP con `IDP_ACCOUNTS_TOTP_KEY`, leída con
	/// `lookup` (p. ej. `|name| std::env::var(name).ok()`). Sin la variable
	/// (o vacía) el TOTP queda deshabilitado y falla cerrado; con un valor
	/// que no es base64 de 32 bytes devuelve error, sin citar el valor.
	pub fn with_totp_key_from_lookup(
		self,
		lookup: impl Fn(&str) -> Option<String>,
	) -> Result<Self, TotpKeyError> {
		match lookup(TOTP_KEY_VAR).filter(|raw| !raw.trim().is_empty()) {
			None => Ok(self),
			Some(raw) => {
				let key = TotpKey::from_base64(&raw)?;
				Ok(self.with_totp_cipher(Arc::new(AesGcmSecretCipher::new(&key))))
			}
		}
	}

	/// Validación de perfil y contraseña (US-004).
	pub fn validate_account_data(&self) -> ValidateAccountData {
		ValidateAccountData::new(self.clock.clone(), self.leaked_passwords.clone())
	}

	/// Igual, con la API de contraseñas filtradas (FR-082).
	fn validate_chosen_data(&self) -> ValidateAccountData {
		ValidateAccountData::new(self.clock.clone(), self.chosen_passwords.clone())
	}

	/// Autorregistro (US-001, US-003).
	pub fn register_account(&self) -> RegisterAccount {
		RegisterAccount::new(
			self.clock.clone(),
			self.password_hasher.clone(),
			self.validate_chosen_data(),
			self.unit_of_work.clone(),
			self.email_sender.clone(),
			RegistrationPolicy::default(),
		)
	}

	/// Verificación del correo (US-002).
	pub fn verify_email(&self) -> VerifyEmail {
		VerifyEmail::new(
			self.clock.clone(),
			self.password_hasher.clone(),
			self.unit_of_work.clone(),
		)
	}

	/// Reenvío del código de verificación (US-002).
	pub fn resend_verification_code(&self) -> ResendVerificationCode {
		ResendVerificationCode::new(
			self.clock.clone(),
			self.password_hasher.clone(),
			self.unit_of_work.clone(),
			self.email_sender.clone(),
		)
	}

	/// Verificación de contraseña para `authentication` (US-011). Construirla
	/// **una vez** y clonarla: el hash ficticio del tiempo homogéneo se
	/// calcula una vez por instancia (los clones lo comparten).
	pub fn verify_credentials(&self) -> VerifyCredentials {
		VerifyCredentials::new(
			self.password_hasher.clone(),
			self.unit_of_work.clone(),
			self.clock.clone(),
		)
	}

	/// Búsqueda de la cuenta de un correo para la recuperación de contraseña
	/// de `authentication` (US-011, FR-038). Solo lectura.
	pub fn find_account_by_email(&self) -> FindAccountByEmail {
		FindAccountByEmail::new(self.unit_of_work.clone())
	}

	/// Guarda la contraseña nueva de una cuenta ya verificada por
	/// `authentication` en la recuperación (US-011, FR-039). Valida con la
	/// política y la lista de filtradas del contexto (se construye con el
	/// verificador vigente al llamarla).
	pub fn set_password(&self) -> SetPassword {
		SetPassword::new(
			self.clock.clone(),
			self.password_hasher.clone(),
			self.validate_account_data(),
			self.unit_of_work.clone(),
		)
	}

	/// Estado y claims por `sub` para `authorization` (US-013).
	pub fn query_account(&self) -> QueryAccount {
		QueryAccount::new(
			self.account_query.clone(),
			self.unit_of_work.clone(),
			self.clock.clone(),
		)
	}

	/// Comprobación de administrador (US-017).
	pub fn check_administrator(&self) -> CheckAdministrator {
		CheckAdministrator::new(self.administrator_query.clone())
	}

	/// Otorga y retira el rol `admin` (US-018).
	pub fn manage_admin_role(&self) -> ManageAdminRole {
		ManageAdminRole::new(
			self.admin_authenticator.clone(),
			self.unit_of_work.clone(),
			self.clock.clone(),
		)
	}

	/// Desactivar, reactivar, borrar y cancelar el borrado (US-021).
	pub fn manage_account_lifecycle(&self) -> ManageAccountLifecycle {
		ManageAccountLifecycle::new(
			self.admin_authenticator.clone(),
			self.unit_of_work.clone(),
			self.clock.clone(),
			self.email_sender.clone(),
		)
	}

	/// Lo que la persona hace con su cuenta (US-006 a US-009).
	/// `cancel_deletion_url` es la página a la que lleva el enlace del correo.
	pub fn my_account(&self, cancel_deletion_url: String) -> MyAccount {
		MyAccount::new(MyAccountPorts {
			clock: self.clock.clone(),
			hasher: self.password_hasher.clone(),
			validation: self.validate_chosen_data(),
			unit_of_work: self.unit_of_work.clone(),
			mailer: self.email_sender.clone(),
			cancel_deletion_url,
		})
	}

	/// Eliminación de los datos al terminar la gracia (US-010); la ejecuta la
	/// tarea periódica.
	pub fn erase_due_accounts(&self) -> EraseDueAccounts {
		EraseDueAccounts::new(
			self.housekeeping.clone(),
			self.unit_of_work.clone(),
			self.clock.clone(),
		)
	}

	/// El primer administrador, para el operador de despliegue (FR-065).
	pub fn define_first_administrator(&self) -> DefineFirstAdministrator {
		DefineFirstAdministrator::new(self.unit_of_work.clone(), self.clock.clone())
	}

	/// Inscribe un TOTP pendiente de confirmar (US-012).
	pub fn enroll_totp(&self) -> EnrollTotp {
		EnrollTotp::new(
			self.clock.clone(),
			self.totp_cipher.clone(),
			self.unit_of_work.clone(),
			TOTP_ISSUER,
		)
	}

	/// Confirma la inscripción TOTP con el primer código (US-012).
	pub fn confirm_totp(&self) -> ConfirmTotp {
		ConfirmTotp::new(
			self.clock.clone(),
			self.totp_cipher.clone(),
			self.unit_of_work.clone(),
		)
	}

	/// Guarda un TOTP ya confirmado por `authentication` (FR-041).
	pub fn store_totp_factor(&self) -> StoreTotpFactor {
		StoreTotpFactor::new(
			self.clock.clone(),
			self.totp_cipher.clone(),
			self.unit_of_work.clone(),
		)
	}

	/// Guarda el factor de código por correo (FR-041).
	pub fn store_email_factor(&self) -> StoreEmailFactor {
		StoreEmailFactor::new(self.clock.clone(), self.unit_of_work.clone())
	}

	/// Tipos de los factores activos de una cuenta (FR-040).
	pub fn list_second_factors(&self) -> ListSecondFactors {
		ListSecondFactors::new(self.unit_of_work.clone())
	}

	/// Comprueba un código TOTP y evita su reutilización (FR-088, FR-089).
	pub fn verify_totp(&self) -> VerifyTotp {
		VerifyTotp::new(
			self.clock.clone(),
			self.totp_cipher.clone(),
			self.unit_of_work.clone(),
		)
	}

	/// Genera 10 códigos de respaldo nuevos (FR-042).
	pub fn generate_backup_codes(&self) -> GenerateBackupCodes {
		GenerateBackupCodes::new(
			self.clock.clone(),
			self.password_hasher.clone(),
			self.unit_of_work.clone(),
		)
	}

	/// Consume un código de respaldo (FR-043, FR-044).
	pub fn use_backup_code(&self) -> UseBackupCode {
		UseBackupCode::new(
			self.clock.clone(),
			self.password_hasher.clone(),
			self.unit_of_work.clone(),
		)
	}

	/// Consulta de la auditoría de cuentas por el administrador (US-022).
	pub fn query_account_audit_events(&self) -> QueryAccountAuditEvents {
		QueryAccountAuditEvents::new(
			self.admin_authenticator.clone(),
			self.audit_queries.clone(),
			self.unit_of_work.clone(),
			self.clock.clone(),
		)
	}

	/// Limpieza de lo vencido (la ejecuta la tarea periódica).
	pub fn purge_expired(&self) -> PurgeExpired {
		PurgeExpired::new(self.clock.clone(), self.housekeeping.clone())
	}

	/// Estado del router HTTP de este contexto.
	pub fn http_state(&self) -> IdentityHttpState {
		IdentityHttpState {
			admin_authenticator: self.admin_authenticator.clone(),
			query_audit_events: Arc::new(self.query_account_audit_events()),
			manage_admin_role: Arc::new(self.manage_admin_role()),
			manage_account_lifecycle: Arc::new(self.manage_account_lifecycle()),
			register_account: Arc::new(self.register_account()),
			verify_email: Arc::new(self.verify_email()),
			resend_code: Arc::new(self.resend_verification_code()),
			legal_documents: Arc::new(self.legal_documents.clone()),
			max_body_bytes: DEFAULT_MAX_BODY_BYTES,
		}
	}
}

/// Consultas de un `IdentityAdapters` armado sin almacenamiento de lectura:
/// fallan de forma explícita en lugar de contestar «no existe».
struct UnavailableQueries;

#[async_trait]
impl AccountQuery for UnavailableQueries {
	async fn find_by_sub(&self, _: &AccountId) -> Result<Option<AccountView>, DomainError> {
		Err(DomainError::unavailable(
			"las consultas no están configuradas",
		))
	}
}

#[async_trait]
impl AdministratorQuery for UnavailableQueries {
	async fn standing_by_sub(
		&self,
		_: &AccountId,
	) -> Result<Option<AdministratorStanding>, DomainError> {
		Err(DomainError::unavailable(
			"las consultas no están configuradas",
		))
	}
}

#[async_trait]
impl AccountAuditQueries for UnavailableQueries {
	async fn search(&self, _: &AuditEventFilter, _: u32) -> Result<AuditEventPage, DomainError> {
		Err(DomainError::unavailable(
			"las consultas no están configuradas",
		))
	}
}

#[async_trait]
impl HousekeepingStore for UnavailableQueries {
	async fn purge(
		&self,
		_: Timestamp,
		_: Timestamp,
		_: Timestamp,
	) -> Result<PurgeReport, DomainError> {
		Err(DomainError::unavailable(
			"el almacenamiento de limpieza no está configurado",
		))
	}

	async fn due_deletions(&self, _: Timestamp, _: usize) -> Result<Vec<AccountId>, DomainError> {
		Err(DomainError::unavailable(
			"el almacenamiento de limpieza no está configurado",
		))
	}
}

#[async_trait]
impl OutboxStore for UnavailableQueries {
	async fn begin_batch(
		&self,
		_: &[String],
		_: &[EventId],
		_: usize,
	) -> Result<Box<dyn RelayBatch + '_>, DomainError> {
		Err(DomainError::unavailable("el outbox no está configurado"))
	}

	async fn pending(&self) -> Result<Vec<PendingMessage>, DomainError> {
		Err(DomainError::unavailable("el outbox no está configurado"))
	}

	async fn failed(&self) -> Result<Vec<FailedEvent>, DomainError> {
		Err(DomainError::unavailable("el outbox no está configurado"))
	}
}
