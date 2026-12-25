//! The cookie that ties pending requests to the browser that started them
//! (decision D-01). One value per browser, reused while it lasts, so several
//! tabs do not overwrite each other. `SameSite=Lax`: it must come back on the
//! top-level navigations of the flow.

use axum::http::{HeaderMap, HeaderValue, header};

use crate::authorization::domain::{BrowserBinding, PENDING_REQUEST_SECS};

pub const AUTHORIZATION_COOKIE: &str = "__Host-idp_authz";

/// The binding of the request, if it has the shape of one.
pub fn authorization_cookie(headers: &HeaderMap) -> Option<BrowserBinding> {
	headers
		.get_all(header::COOKIE)
		.iter()
		.filter_map(|value| value.to_str().ok())
		.flat_map(|line| line.split(';'))
		.filter_map(|pair| pair.trim().split_once('='))
		.filter(|(name, _)| *name == AUTHORIZATION_COOKIE)
		.find_map(|(_, value)| BrowserBinding::parse(value))
}

/// Lives as long as a pending request (BR-026).
pub fn set_authorization_cookie(binding: &BrowserBinding) -> HeaderValue {
	// base64url: always valid header text.
	HeaderValue::from_str(&format!(
		"{AUTHORIZATION_COOKIE}={}; Path=/; Max-Age={PENDING_REQUEST_SECS}; HttpOnly; Secure; SameSite=Lax",
		binding.expose()
	))
	.unwrap_or_else(|_| HeaderValue::from_static(""))
}
