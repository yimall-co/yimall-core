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

/// Hidden field of the HTML forms that repeats the token of the CSRF cookie.
pub const CSRF_FIELD: &str = "csrf_token";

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

/// The same protection for a native form post of the HTML screens, which
/// works without JavaScript and therefore cannot send [`CSRF_HEADER`]: the
/// token travels in the [`CSRF_FIELD`] field.
///
/// The common `Referrer-Policy: no-referrer` (FR-032 of `audit-and-security`)
/// makes browsers send `Origin: null` on a form post. It is accepted **only**
/// together with `Sec-Fetch-Site: same-origin`, a header that the browser sets
/// and a page cannot forge. Any other combination is refused.
pub fn verify_form(
	headers: &HeaderMap,
	allowed: &AllowedOrigin,
	submitted: Option<&str>,
) -> Result<(), CsrfFailure> {
	let text = |name: &str| headers.get(name).and_then(|value| value.to_str().ok());
	let origin_ok = match text(header::ORIGIN.as_str()) {
		Some("null") => text("sec-fetch-site") == Some("same-origin"),
		Some(value) => allowed.allows(value),
		None => false,
	};
	if !origin_ok {
		return Err(CsrfFailure::Origin);
	}
	match (csrf_cookie(headers), submitted.and_then(CsrfToken::parse)) {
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

	// A form post: the token is in the body; `Origin: null` needs the browser
	// to say the request is same-origin.
	#[test]
	fn a_form_post_accepts_a_null_origin_only_when_it_is_same_origin() {
		let token = CsrfToken::generate().unwrap();
		let other = CsrfToken::generate().unwrap();
		let check = |origin_value: Option<&str>, site: Option<&str>, field: Option<&str>| {
			let mut headers = request(origin_value, Some(token.expose()), None);
			if let Some(site) = site {
				headers.insert("sec-fetch-site", HeaderValue::from_str(site).unwrap());
			}
			verify_form(&headers, &origin(), field)
		};
		let good = Some(token.expose());
		assert_eq!(check(Some("https://idp.yimall.co"), None, good), Ok(()));
		assert_eq!(check(Some("null"), Some("same-origin"), good), Ok(()));
		for (origin_value, site) in [
			(None, Some("same-origin")),
			(Some("null"), None),
			(Some("null"), Some("cross-site")),
			(Some("null"), Some("same-site")),
			(Some("null"), Some("none")),
			(Some("https://evil.example"), Some("same-origin")),
		] {
			assert_eq!(check(origin_value, site, good), Err(CsrfFailure::Origin));
		}
		for field in [None, Some(""), Some(other.expose())] {
			assert_eq!(
				check(Some("https://idp.yimall.co"), None, field),
				Err(CsrfFailure::Token)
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
