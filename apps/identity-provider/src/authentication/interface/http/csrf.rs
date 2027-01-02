//! CSRF protection of every state-changing request (NFR-011, decision 7):
//!
//! 1. the `Origin` header must be present and be the allowed origin;
//! 2. the `X-CSRF-Token` header must repeat the random token of the CSRF
//!    cookie (double submit; the `__Host-` prefix keeps a sibling subdomain
//!    from planting it).
//!
//! Both are required: a missing piece is a rejection.

use axum::http::{HeaderMap, header};

use super::cookies::csrf_cookie;
use super::origin::AllowedOrigin;
use crate::authentication::domain::CsrfToken;

pub const CSRF_HEADER: &str = "x-csrf-token";

/// Why the request was refused. It is never told to the client in detail.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CsrfFailure {
	Origin,
	Token,
}

pub fn verify(headers: &HeaderMap, allowed: &AllowedOrigin) -> Result<(), CsrfFailure> {
	let origin_ok = headers
		.get(header::ORIGIN)
		.and_then(|value| value.to_str().ok())
		.is_some_and(|value| allowed.allows(value));
	if !origin_ok {
		return Err(CsrfFailure::Origin);
	}
	let submitted = headers
		.get(CSRF_HEADER)
		.and_then(|value| value.to_str().ok())
		.and_then(CsrfToken::parse);
	match (csrf_cookie(headers), submitted) {
		(Some(cookie), Some(submitted)) if cookie.same_as(&submitted) => Ok(()),
		_ => Err(CsrfFailure::Token),
	}
}

#[cfg(test)]
mod tests {
	use super::*;
	use axum::http::HeaderValue;

	fn origin() -> AllowedOrigin {
		AllowedOrigin::from_issuer("https://idp.yimall.co").unwrap()
	}

	fn request(
		origin: Option<&str>,
		cookie: Option<&str>,
		header_token: Option<&str>,
	) -> HeaderMap {
		let mut headers = HeaderMap::new();
		if let Some(origin) = origin {
			headers.insert(header::ORIGIN, HeaderValue::from_str(origin).unwrap());
		}
		if let Some(cookie) = cookie {
			headers.insert(
				header::COOKIE,
				HeaderValue::from_str(&format!("__Host-idp_csrf={cookie}")).unwrap(),
			);
		}
		if let Some(token) = header_token {
			headers.insert(CSRF_HEADER, HeaderValue::from_str(token).unwrap());
		}
		headers
	}

	#[test]
	fn a_matching_token_and_the_allowed_origin_pass() {
		let token = CsrfToken::generate().unwrap();
		let headers = request(
			Some("https://idp.yimall.co"),
			Some(token.expose()),
			Some(token.expose()),
		);
		assert_eq!(verify(&headers, &origin()), Ok(()));
	}

	#[test]
	fn a_missing_or_foreign_origin_is_refused_even_with_a_valid_token() {
		let token = CsrfToken::generate().unwrap();
		for bad in [
			None,
			Some("null"),
			Some("https://evil.example"),
			Some("http://idp.yimall.co"),
		] {
			let headers = request(bad, Some(token.expose()), Some(token.expose()));
			assert_eq!(
				verify(&headers, &origin()),
				Err(CsrfFailure::Origin),
				"{bad:?}"
			);
		}
	}

	#[test]
	fn a_missing_different_or_malformed_token_is_refused() {
		let token = CsrfToken::generate().unwrap();
		let other = CsrfToken::generate().unwrap();
		let allowed = Some("https://idp.yimall.co");
		for (cookie, submitted) in [
			(Some(token.expose()), None),
			(None, Some(token.expose())),
			(None, None),
			(Some(token.expose()), Some(other.expose())),
			(Some(token.expose()), Some("short")),
			(Some("short"), Some("short")),
		] {
			let headers = request(allowed, cookie, submitted);
			assert_eq!(verify(&headers, &origin()), Err(CsrfFailure::Token));
		}
	}
}
