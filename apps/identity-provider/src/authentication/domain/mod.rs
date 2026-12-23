//! Domain of `authentication`: value objects, the `Session` aggregate and the
//! write ports. Free of frameworks, HTTP, serialization and database.

mod acr;
mod administrator;
mod audit_event;
mod browser;
mod csrf;
mod email;
mod email_code;
mod lockout;
mod opaque;
mod pending_login;
mod policy;
mod recovery;
mod repositories;
mod request_context;
mod secret;
mod session;
mod session_token;
mod slot;
mod subject;

pub use acr::{Acr, Amr};
pub use administrator::{AdministratorId, InvalidAdministratorId};
pub use audit_event::{AuditKind, AuthnAuditEvent, StoredAuditEvent};
pub use browser::{BrowserId, BrowserIdHash, KNOWN_BROWSER_SECS, KnownBrowser};
pub use csrf::{CsrfToken, CsrfTokenHash};
pub use email::{EmailAddress, InvalidEmailAddress, MAX_EMAIL_CHARS};
pub use email_code::{
	CODE_DIGITS, CODE_VALID_SECS, CodeHash, CodePurpose, EmailCode, InvalidCodeHash,
	MAX_CODE_ATTEMPTS, MAX_SENDS_IN_WINDOW, OneTimeCode, SEND_WINDOW_SECS, SendLimit,
};
pub use lockout::{
	AttemptKey, BLOCK_SECS, IdentifierHash, LockoutPolicy, MAX_FAILURES, WINDOW_SECS,
};
pub use pending_login::{
	NewPendingLogin, PENDING_LOGIN_SECS, PendingLogin, PendingLoginHandle, PendingLoginHash,
	PendingStep,
};
pub use policy::{MAX_SESSIONS_PER_BROWSER, SessionPolicy};
pub use recovery::{
	InvalidTransition, NewRecovery, PasswordRecovery, RECOVERY_SECS, RecoveryHandle, RecoveryHash,
	RecoveryStage,
};
pub use repositories::{
	AuditRepository, BROWSER_ACCOUNT_CONFLICT, BROWSER_SLOT_CONFLICT, COOKIE_CONFLICT,
	EmailCodeRepository, KnownBrowserRepository, LoginAttemptRepository, PendingLoginRepository,
	RecoveryRepository, SessionRepository,
};
pub use request_context::{MAX_USER_AGENT_CHARS, RequestContext, SourceIp, UserAgent};
pub use secret::SecretText;
pub use session::{
	CloseCause, NewSession, Reauthentication, RestoredSession, Session, SessionError,
};
pub use session_token::{
	InvalidDigest, InvalidSessionId, SessionCookie, SessionCookieHash, SessionId,
};
pub use slot::{SLOT_COUNT, SessionSlot, SlotCookie};
pub use subject::{InvalidSubject, Subject};
