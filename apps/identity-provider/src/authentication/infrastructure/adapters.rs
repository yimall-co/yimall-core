//! Construction of the context adapters (memory or PostgreSQL), in the style of
//! `IdentityAdapters`. `app.rs` wires them.

use std::sync::Arc;

use async_trait::async_trait;

use super::admin_auth::StaticTokenAdminAuthenticator;
use super::argon2_code_hasher::Argon2idCodeHasher;
use super::dev_email_sender::DevEmailSender;
use super::identity_acl::IdentityAccountsAcl;
use super::identity_factors_acl::IdentitySecondFactorsAcl;
use super::identity_recovery_acl::IdentityRecoveryAcl;
use super::memory::InMemoryStore;
use super::postgres::{
	self, PgPool, PoolSettings, PostgresAuditQueries, PostgresLockoutQueries, PostgresOutboxStore,
	PostgresSessionQueries, PostgresUnitOfWork, StorageInitError,
};
use super::system_clock::SystemClock;
use crate::authentication::application::ports::{
	AccountDirectory, AccountSummary, AdminAuthenticator, AuditEventFilter, AuditEventPage,
	AuditQueries, AuthenticationOutcome, AuthorizationResultSink, Clock, CodeHasher, CodeVerdict,
	DirectoryUnavailable, EmailSender, FactorKind, FactorsError, LeakedPasswordProbe,
	LockoutQueries, PasswordChange, PasswordSetter, PasswordVerification, PasswordVerifier,
	PendingAuthorizationRequest, PendingRequest, PendingRequestId, PendingRequestUnavailable,
	ProbeUnavailable, RecoveryDirectory, RecoveryLookup, RequestedLogout, ResultSinkError,
	SecondFactorGateway, SessionQueries, SessionView, TotpEnrollment, UnitOfWork,
};
use crate::authentication::application::{
	EmailDeliveries, LoginFlow, LoginFlowPorts, QueryAuthnAuditEvents, RecoveryFlow, RecoveryPorts,
	SecondFactorFlow, SecondFactorPorts, SecurityNotices,
};
use crate::authentication::domain::{
	AttemptKey, BrowserIdHash, CloseCause, RequestContext, SecretText, SessionCookieHash,
	SessionId, SlotCookie, Subject,
};
use crate::outbox::{EventId, FailedEvent, OutboxStore, PendingMessage, RelayBatch};
use crate::shared_kernel::{DomainError, Timestamp};

#[derive(Clone)]
pub struct AuthenticationAdapters {
	pub unit_of_work: Arc<dyn UnitOfWork>,
	/// Session reads (CQRS-lite). With
	/// [`AuthenticationAdapters::with_unit_of_work`] it is **unavailable**
	/// until assigned with [`AuthenticationAdapters::with_queries`].
	pub session_queries: Arc<dyn SessionQueries>,
	/// Lockout reads (CQRS-lite); **unavailable** until assigned, like
	/// `session_queries`.
	pub lockout_queries: Arc<dyn LockoutQueries>,
	/// Relay side of the outbox of the context (ADR-004, FR-106). **Unavailable**
	/// until assigned with [`AuthenticationAdapters::with_outbox`]; the storage
	/// constructors assign it.
	pub outbox: Arc<dyn OutboxStore>,
	/// Reads of the local audit trail (US-013); see `outbox`.
	pub audit_queries: Arc<dyn AuditQueries>,
	/// Read side of the pending requests of `authorization` (provisional
	/// contract, decision 2). Closed by default: every read fails (fail
	/// closed, FR-090).
	pub pending_requests: Arc<dyn PendingAuthorizationRequest>,
	/// Write side towards `authorization`; closed by default.
	pub authorization_results: Arc<dyn AuthorizationResultSink>,
	/// Password check through the ACL; closed by default (FR-089).
	pub password_verifier: Arc<dyn PasswordVerifier>,
	/// Account lookups through the ACL; closed by default.
	pub account_directory: Arc<dyn AccountDirectory>,
	/// Second factors through the ACL (US-004, US-005); closed by default.
	pub second_factors: Arc<dyn SecondFactorGateway>,
	/// Address lookup for the password recovery through the ACL; closed by
	/// default.
	pub recovery_directory: Arc<dyn RecoveryDirectory>,
	/// Recovery emails that go out after the answer.
	pub email_deliveries: EmailDeliveries,
	/// New-password setting for the recovery through the ACL; closed by
	/// default.
	pub password_setter: Arc<dyn PasswordSetter>,
	/// Leaked-password API of the recovery (FR-064, FR-065). Closed by
	/// default: it never answers, so only the local list of
	/// `identity-and-accounts` checks. Replace it with
	/// [`AuthenticationAdapters::with_leaked_password_probe`] (the base URL is
	/// `IDP_AUTHN_HIBP_URL`).
	pub leaked_password_probe: Arc<dyn LeakedPasswordProbe>,
	/// Hash of the email one-time codes: Argon2id by default.
	pub code_hasher: Arc<dyn CodeHasher>,
	pub clock: Arc<dyn Clock>,
	/// Authentication of the administrator API. Closed by default: it denies
	/// everything until a token is configured.
	pub admin_authenticator: Arc<dyn AdminAuthenticator>,
	/// **Development** adapter: keeps the emails in a buffer and sends nothing.
	/// The wiring replaces it with `SmtpEmailSender` when `IDP_SMTP_URL` is
	/// set.
	pub email_sender: Arc<dyn EmailSender>,
}

impl AuthenticationAdapters {
	/// In-memory storage (development and tests only).
	pub fn in_memory() -> Self {
		let store = InMemoryStore::new();
		Self::with_unit_of_work(Arc::new(store.clone()))
			.with_queries(Arc::new(store.clone()))
			.with_lockout_queries(Arc::new(store.clone()))
			.with_outbox(Arc::new(store.outbox()))
			.with_audit_queries(Arc::new(store))
	}

	/// PostgreSQL storage over an already open (and migrated) pool.
	pub fn postgres(pool: PgPool) -> Self {
		Self::with_unit_of_work(Arc::new(PostgresUnitOfWork::new(pool.clone())))
			.with_queries(Arc::new(PostgresSessionQueries::new(pool.clone())))
			.with_lockout_queries(Arc::new(PostgresLockoutQueries::new(pool.clone())))
			.with_outbox(Arc::new(PostgresOutboxStore::new(pool.clone())))
			.with_audit_queries(Arc::new(PostgresAuditQueries::new(pool)))
	}

	/// Opens the pool on the context schema, applies the migrations and returns
	/// the PostgreSQL adapters.
	pub async fn connect_postgres(
		url: &str,
		settings: PoolSettings,
	) -> Result<Self, StorageInitError> {
		let pool = postgres::connect_pool_from_url(url, settings).await?;
		postgres::migrate(&pool).await?;
		Ok(Self::postgres(pool))
	}

	/// Default adapters over an already built storage (the contract tests use
	/// it to run the same scenarios against memory and PostgreSQL).
	pub fn with_unit_of_work(unit_of_work: Arc<dyn UnitOfWork>) -> Self {
		Self {
			unit_of_work,
			session_queries: Arc::new(UnavailableQueries),
			lockout_queries: Arc::new(UnavailableQueries),
			outbox: Arc::new(UnavailableQueries),
			audit_queries: Arc::new(UnavailableQueries),
			pending_requests: Arc::new(ClosedAuthorization),
			authorization_results: Arc::new(ClosedAuthorization),
			password_verifier: Arc::new(ClosedIdentity),
			account_directory: Arc::new(ClosedIdentity),
			second_factors: Arc::new(ClosedIdentity),
			recovery_directory: Arc::new(ClosedIdentity),
			email_deliveries: EmailDeliveries::default(),
			password_setter: Arc::new(ClosedIdentity),
			leaked_password_probe: Arc::new(ClosedProbe),
			code_hasher: Arc::new(Argon2idCodeHasher::new()),
			clock: Arc::new(SystemClock),
			admin_authenticator: Arc::new(StaticTokenAdminAuthenticator::new(None)),
			email_sender: Arc::new(DevEmailSender::new()),
		}
	}

	/// Session reads of the same storage as the `UnitOfWork`.
	pub fn with_queries(mut self, queries: Arc<dyn SessionQueries>) -> Self {
		self.session_queries = queries;
		self
	}

	/// Lockout reads of the same storage as the `UnitOfWork`.
	pub fn with_lockout_queries(mut self, queries: Arc<dyn LockoutQueries>) -> Self {
		self.lockout_queries = queries;
		self
	}

	/// Outbox of the same storage as the `UnitOfWork`.
	pub fn with_outbox(mut self, outbox: Arc<dyn OutboxStore>) -> Self {
		self.outbox = outbox;
		self
	}

	/// Audit trail reads of the same storage as the `UnitOfWork`.
	pub fn with_audit_queries(mut self, queries: Arc<dyn AuditQueries>) -> Self {
		self.audit_queries = queries;
		self
	}

	/// The query of the audit trail by the administrator (US-013, FR-087),
	/// which audits itself.
	pub fn query_audit_events(&self) -> QueryAuthnAuditEvents {
		QueryAuthnAuditEvents::new(
			Arc::clone(&self.admin_authenticator),
			Arc::clone(&self.audit_queries),
			Arc::clone(&self.unit_of_work),
			Arc::clone(&self.clock),
		)
	}

	/// Both sides of the (provisional) contract with `authorization`.
	pub fn with_authorization(
		mut self,
		requests: Arc<dyn PendingAuthorizationRequest>,
		results: Arc<dyn AuthorizationResultSink>,
	) -> Self {
		self.pending_requests = requests;
		self.authorization_results = results;
		self
	}

	/// Password check and account lookups against `identity-and-accounts`.
	pub fn with_identity(mut self, acl: IdentityAccountsAcl) -> Self {
		self.password_verifier = Arc::new(acl.clone());
		self.account_directory = Arc::new(acl);
		self
	}

	/// Second factors and enrollment against `identity-and-accounts`.
	pub fn with_identity_factors(mut self, acl: IdentitySecondFactorsAcl) -> Self {
		self.second_factors = Arc::new(acl);
		self
	}

	/// Address lookup and new-password setting of the password recovery against
	/// `identity-and-accounts`.
	pub fn with_identity_recovery(mut self, acl: IdentityRecoveryAcl) -> Self {
		self.recovery_directory = Arc::new(acl.clone());
		self.password_setter = Arc::new(acl);
		self
	}

	/// The leaked-password API of the recovery (FR-064, FR-065).
	pub fn with_leaked_password_probe(mut self, probe: Arc<dyn LeakedPasswordProbe>) -> Self {
		self.leaked_password_probe = probe;
		self
	}

	/// The password recovery use cases over these adapters (US-009).
	pub fn recovery_flow(&self) -> RecoveryFlow {
		RecoveryFlow::new(RecoveryPorts {
			base: self.login_flow(),
			gateway: Arc::clone(&self.second_factors),
			directory: Arc::clone(&self.recovery_directory),
			setter: Arc::clone(&self.password_setter),
			probe: Arc::clone(&self.leaked_password_probe),
			mailer: Arc::clone(&self.email_sender),
			hasher: Arc::clone(&self.code_hasher),
		})
		.with_deliveries(self.email_deliveries.clone())
	}

	pub fn with_code_hasher(mut self, hasher: Arc<dyn CodeHasher>) -> Self {
		self.code_hasher = hasher;
		self
	}

	/// The second-factor and enrollment use cases over these adapters.
	pub fn second_factor_flow(&self) -> SecondFactorFlow {
		SecondFactorFlow::new(SecondFactorPorts {
			base: self.login_flow(),
			gateway: Arc::clone(&self.second_factors),
			mailer: Arc::clone(&self.email_sender),
			hasher: Arc::clone(&self.code_hasher),
		})
	}

	/// The login flow use cases over these adapters.
	pub fn login_flow(&self) -> LoginFlow {
		LoginFlow::new(LoginFlowPorts {
			unit_of_work: Arc::clone(&self.unit_of_work),
			sessions: Arc::clone(&self.session_queries),
			lockout: Arc::clone(&self.lockout_queries),
			pending: Arc::clone(&self.pending_requests),
			results: Arc::clone(&self.authorization_results),
			passwords: Arc::clone(&self.password_verifier),
			directory: Arc::clone(&self.account_directory),
			clock: Arc::clone(&self.clock),
		})
		.with_notices(SecurityNotices::new(
			Arc::clone(&self.email_sender),
			Arc::clone(&self.recovery_directory),
			Arc::clone(&self.account_directory),
		))
	}

	/// Authenticates the administrator with the static token `IDP_ADMIN_TOKEN`
	/// (provisional adapter). Without a token (`None` or empty) the API denies
	/// everything.
	pub fn with_admin_token(mut self, token: Option<&str>) -> Self {
		self.admin_authenticator = Arc::new(StaticTokenAdminAuthenticator::new(token));
		self
	}

	pub fn with_clock(mut self, clock: Arc<dyn Clock>) -> Self {
		self.clock = clock;
		self
	}

	pub fn with_email_sender(mut self, sender: Arc<dyn EmailSender>) -> Self {
		self.email_sender = sender;
		self
	}
}

/// Placeholder for a read port that was not configured: it fails closed.
struct UnavailableQueries;

#[async_trait]
impl LockoutQueries for UnavailableQueries {
	async fn blocked_until(
		&self,
		_: &AttemptKey,
		_: Timestamp,
	) -> Result<Option<Timestamp>, DomainError> {
		Err(DomainError::unavailable("the queries are not configured"))
	}
}

/// Placeholder for the contract with `authorization` until it is configured.
struct ClosedAuthorization;

#[async_trait]
impl PendingAuthorizationRequest for ClosedAuthorization {
	async fn find(
		&self,
		_: &PendingRequestId,
	) -> Result<Option<PendingRequest>, PendingRequestUnavailable> {
		Err(PendingRequestUnavailable)
	}

	async fn find_logout(
		&self,
		_: &PendingRequestId,
	) -> Result<Option<RequestedLogout>, PendingRequestUnavailable> {
		Err(PendingRequestUnavailable)
	}
}

#[async_trait]
impl AuthorizationResultSink for ClosedAuthorization {
	async fn deliver(
		&self,
		_: &PendingRequestId,
		_: AuthenticationOutcome,
	) -> Result<(), ResultSinkError> {
		Err(ResultSinkError::Unavailable)
	}

	async fn session_closed(&self, _: &SessionId, _: CloseCause) -> Result<(), ResultSinkError> {
		Err(ResultSinkError::Unavailable)
	}

	/// Never used: nothing can be delivered.
	fn return_location(&self, _: &PendingRequestId) -> String {
		String::new()
	}

	async fn logout_done(&self, _: &PendingRequestId) -> Result<(), ResultSinkError> {
		Err(ResultSinkError::Unavailable)
	}

	/// Never used, as above.
	fn logout_return_location(&self, _: &PendingRequestId) -> String {
		String::new()
	}
}

/// Placeholder for the leaked-password API until it is configured: it never
/// answers, so the local list decides (FR-065).
struct ClosedProbe;

#[async_trait]
impl LeakedPasswordProbe for ClosedProbe {
	async fn is_leaked(&self, _: &SecretText) -> Result<bool, ProbeUnavailable> {
		Err(ProbeUnavailable)
	}
}

/// Placeholder for the ACL towards `identity-and-accounts` until it is
/// configured.
struct ClosedIdentity;

#[async_trait]
impl PasswordVerifier for ClosedIdentity {
	async fn verify(&self, _: &str, _: &SecretText, _: &RequestContext) -> PasswordVerification {
		PasswordVerification::Unavailable
	}
}

#[async_trait]
impl AccountDirectory for ClosedIdentity {
	async fn find(&self, _: &Subject) -> Result<Option<AccountSummary>, DirectoryUnavailable> {
		Err(DirectoryUnavailable)
	}

	async fn has_second_factor(&self, _: &Subject) -> Result<bool, DirectoryUnavailable> {
		Err(DirectoryUnavailable)
	}
}

#[async_trait]
impl RecoveryDirectory for ClosedIdentity {
	async fn find(&self, _: &str) -> RecoveryLookup {
		RecoveryLookup::Unavailable
	}
}

#[async_trait]
impl PasswordSetter for ClosedIdentity {
	async fn set(&self, _: &Subject, _: &SecretText, _: &RequestContext) -> PasswordChange {
		PasswordChange::Unavailable
	}
}

#[async_trait]
impl SecondFactorGateway for ClosedIdentity {
	async fn enrolled(&self, _: &Subject) -> Result<Vec<FactorKind>, FactorsError> {
		Err(FactorsError::Unavailable)
	}

	async fn verify_totp(
		&self,
		_: &Subject,
		_: &SecretText,
		_: &RequestContext,
	) -> Result<CodeVerdict, FactorsError> {
		Err(FactorsError::Unavailable)
	}

	async fn use_backup_code(
		&self,
		_: &Subject,
		_: &SecretText,
		_: &RequestContext,
	) -> Result<CodeVerdict, FactorsError> {
		Err(FactorsError::Unavailable)
	}

	async fn begin_totp_enrollment(&self, _: &Subject) -> Result<TotpEnrollment, FactorsError> {
		Err(FactorsError::Unavailable)
	}

	async fn confirm_totp(
		&self,
		_: &Subject,
		_: &SecretText,
		_: &RequestContext,
	) -> Result<CodeVerdict, FactorsError> {
		Err(FactorsError::Unavailable)
	}

	async fn store_email_factor(
		&self,
		_: &Subject,
		_: &RequestContext,
	) -> Result<(), FactorsError> {
		Err(FactorsError::Unavailable)
	}

	async fn generate_backup_codes(
		&self,
		_: &Subject,
		_: &RequestContext,
	) -> Result<Vec<SecretText>, FactorsError> {
		Err(FactorsError::Unavailable)
	}
}

#[async_trait]
impl SessionQueries for UnavailableQueries {
	async fn find_valid_by_cookie(
		&self,
		_: &SessionCookieHash,
		_: Timestamp,
	) -> Result<Option<SessionView>, DomainError> {
		Err(DomainError::unavailable("the queries are not configured"))
	}

	async fn valid_sessions_of_cookies(
		&self,
		_: &[SlotCookie],
		_: Timestamp,
	) -> Result<Vec<SessionView>, DomainError> {
		Err(DomainError::unavailable("the queries are not configured"))
	}

	async fn is_known_browser(
		&self,
		_: &Subject,
		_: &BrowserIdHash,
		_: Timestamp,
	) -> Result<bool, DomainError> {
		Err(DomainError::unavailable("the queries are not configured"))
	}
}

#[async_trait]
impl AuditQueries for UnavailableQueries {
	async fn search(&self, _: &AuditEventFilter, _: u32) -> Result<AuditEventPage, DomainError> {
		Err(DomainError::unavailable(
			"the audit queries are not configured",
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
		Err(DomainError::unavailable("the outbox is not configured"))
	}

	async fn pending(&self) -> Result<Vec<PendingMessage>, DomainError> {
		Err(DomainError::unavailable("the outbox is not configured"))
	}

	async fn failed(&self) -> Result<Vec<FailedEvent>, DomainError> {
		Err(DomainError::unavailable("the outbox is not configured"))
	}
}
