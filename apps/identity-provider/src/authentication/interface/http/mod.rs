//! HTTP interface (axum) of `authentication`.
//!
//! Same patterns as the other contexts: thin edge, served only over TLS
//! (`app::serve` enforces it, NFR-004). Every response carries the common
//! security headers of `audit-and-security` (FR-109, BR-036) and
//! `Cache-Control: no-store`, since they may carry session data. Every
//! state-changing request needs the CSRF protection (NFR-011).

mod admin;
pub mod cookies;
mod csrf;
mod error;
mod login;
mod logout;
mod origin;
mod recovery;
mod router;
mod screens;
mod second_factor;
pub mod security_headers;
mod state;

pub use admin::AUDIT_EVENTS_PATH;
pub use cookies::{
	BROWSER_COOKIE, CSRF_COOKIE, PENDING_LOGIN_COOKIE, RECOVERY_COOKIE, SESSION_COOKIE_PREFIX,
};
pub use csrf::{CSRF_FIELD, CSRF_HEADER};
pub use origin::{AllowedOrigin, InvalidOrigin};
pub use router::{build_router, build_router_guarding_sign_in};
pub use screens::{SCREENS_PATH, STYLESHEET_PATH};
pub use state::{AuthnHttpState, DEFAULT_MAX_BODY_BYTES};
