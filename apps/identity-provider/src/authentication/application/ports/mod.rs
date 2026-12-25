//! Secondary ports of `authentication`.

mod admin_authenticator;
mod audit_queries;
mod clock;
mod code_hasher;
mod email_sender;
mod identity_acl;
mod leaked_password_probe;
mod lockout_queries;
mod password_recovery;
mod pending_request;
mod second_factors;
mod session_queries;
mod unit_of_work;

pub use admin_authenticator::{AdminAuthError, AdminAuthenticator, AdminIdentity};
pub use audit_queries::{AUDIT_PAGE_SIZE, AuditEventFilter, AuditEventPage, AuditQueries};
pub use clock::Clock;
pub use code_hasher::{CodeHashError, CodeHasher};
pub use email_sender::{
	CodePurpose, EmailContent, EmailMessage, EmailSendError, EmailSender, SecurityNotice,
};
pub use identity_acl::{
	AccountDirectory, AccountStanding, AccountSummary, DirectoryUnavailable, PasswordVerification,
	PasswordVerifier,
};
pub use leaked_password_probe::{LeakedPasswordProbe, ProbeUnavailable};
pub use lockout_queries::LockoutQueries;
pub use password_recovery::{
	PasswordChange, PasswordPolicyRule, PasswordSetter, RecoveryDirectory, RecoveryLookup,
};
pub use pending_request::{
	AuthenticationOutcome, AuthenticationResult, AuthorizationResultSink, MAX_REQUEST_ID_CHARS,
	NoUserResult, PendingAuthorizationRequest, PendingRequest, PendingRequestId,
	PendingRequestUnavailable, Prompt, PromptSet, RequestedLogout, ResultSinkError,
};
pub use second_factors::{
	CodeVerdict, FactorKind, FactorsError, SecondFactorGateway, TotpEnrollment,
};
pub use session_queries::{SessionQueries, SessionView};
pub use unit_of_work::{Transaction, UnitOfWork};
