//! HTTP interface (axum) of `authorization`: the authorization endpoint, the way back
//! from the sign-in and consent screens, and the token endpoint.
//!
//! Every response carries the common security headers of
//! `audit-and-security` (FR-144, BR-033) and `Cache-Control: no-store`, since
//! they may carry codes, identifiers or cookies.

mod admin;
mod authorize;
mod client_request;
pub mod cookies;
mod error_page;
mod introspect;
mod logout;
mod resume;
mod revoke;
pub mod security_headers;
mod state;
mod token;
mod userinfo;

pub use admin::{
	ADMIN_TOKENS_PATH, ADMIN_TOKENS_REVOKE_PATH, AdminTokensHttpState, build_admin_tokens_router,
};
pub use authorize::{AUTHORIZE_PATH, build_router};
pub use introspect::{INTROSPECTION_PATH, IntrospectionHttpState, build_introspection_router};
pub use logout::{LOGOUT_PATH, LOGOUT_RETURN_PATH, LogoutHttpState, build_logout_router};
pub use resume::{CONSENT_RETURN_PATH, RESUME_PATH, ResumeHttpState, build_resume_router};
pub use revoke::{REVOCATION_PATH, RevocationHttpState, build_revocation_router};
pub use state::{
	AuthorizeHttpState, DEFAULT_AUTHORIZE_MAX_BODY_BYTES, OperationLog, StderrOperationLog,
};
pub use token::{DEFAULT_TOKEN_MAX_BODY_BYTES, TOKEN_PATH, TokenHttpState, build_token_router};
pub use userinfo::{USERINFO_PATH, UserInfoHttpState, build_userinfo_router};
