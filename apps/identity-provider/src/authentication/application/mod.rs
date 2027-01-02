//! Application layer of `authentication`: secondary ports and use cases.
//! Orchestrates transactions (`UnitOfWork`) and keeps writes and reads apart
//! (CQRS-lite).
//!
//! T-04 adds the session lifecycle (closing of the expired, deletion of the
//! ended, notice to `authorization`), the logout and the hand-off to the
//! self-registration.
//!
//! T-02 adds the login flow: reading the pending request and deciding (SSO,
//! `prompt`, account selection), password login and the lockout.

mod account_removal;
mod audit_trail;
pub mod decision;
mod deliveries;
mod email_codes;
mod flow;
pub mod instant;
pub mod lockout;
mod logout;
mod password_login;
pub mod ports;
mod query_audit_events;
mod recovery;
mod resolve_request;
mod second_factor;
mod security_notices;
mod self_registration;
pub mod session_cleanup;
pub mod session_issue;

pub use audit_trail::{
	ACCOUNT_AGGREGATE_TYPE, AUTHN_EVENT_SCHEMA_VERSION, SOURCE_AGGREGATE_TYPE, outbox_message,
};
pub use decision::{BrowserAccount, Decision, Prefill};
pub use deliveries::EmailDeliveries;
pub use flow::{DEPENDENCY_TIMEOUT, LoginFlow, LoginFlowPorts, RequestError};
pub use logout::{LoggedOut, LogoutError, LogoutHints, LogoutStep};
pub use password_login::{LoginCommand, LoginError, LoginOutcome, OpenSession};
pub use query_audit_events::{
	AuditQueryError, InvalidFilter, QueriedAuditEvents, QueryAuthnAuditEvents, RawAuditFilters,
};
pub use recovery::{
	CodeCommand, PasswordCommand, Recovered, RecoveryContext, RecoveryContinuation, RecoveryError,
	RecoveryFlow, RecoveryOptions, RecoveryPorts, RecoveryRequest, RecoverySession,
	RecoveryStarted, RecoveryStep,
};
pub use resolve_request::{AccountChoice, AccountOption, ChooseError, NextStep};
pub use second_factor::{
	CodeSent, Completed, Enrolled, FactorOptions, SecondFactorFlow, SecondFactorKind,
	SecondFactorPorts, StepContext, StepError,
};
pub use security_notices::{NoticeDelivery, SecurityNotices};
pub use session_cleanup::{CLEANUP_BATCH, CleanupReport};
