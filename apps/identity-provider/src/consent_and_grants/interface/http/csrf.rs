//! CSRF protection of the form (NFR-007): the `Origin` of the request must be
//! this Identity Provider and the hidden field must repeat the random token of
//! the cookie (double submit; the `__Host-` prefix keeps a sibling subdomain
//! from planting it). Both are required.

use axum::http::{HeaderMap, HeaderValue, header};
use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use url::Url;

use super::request::cookies;
use crate::consent_and_grants::application::ports::{Entropy, random};
use crate::shared_kernel::{DomainError, constant_time_eq};

pub const CSRF_COOKIE: &str = "__Host-idp_consent_csrf";
/// The hidden field of the form.
pub(super) const CSRF_FIELD: &str = "csrf_token";

const TOKEN_BYTES: usize = 32;
/// 32 bytes in base64url without padding.
const TOKEN_CHARS: usize = 43;

/// The only origin that can post the form. Without a readable issuer, none.
#[derive(Clone)]
pub(super) struct AllowedOrigin(Option<String>);

impl AllowedOrigin {
	pub fn from_issuer(issuer: &str) -> Self {
		let origin = Url::parse(issuer)
			.ok()
			.filter(|url| url.scheme() == "https" && url.host_str().is_some())
			.map(|url| url.origin().ascii_serialization());
		Self(origin)
	}

	/// The common `Referrer-Policy: no-referrer` makes browsers send
	/// `Origin: null` on a form post. It is accepted **only** together with
	/// `Sec-Fetch-Site: same-origin`, a header that the browser sets and a
	/// page cannot forge.
	fn sent(&self, headers: &HeaderMap) -> bool {
		let text = |name: &str| headers.get(name).and_then(|value| value.to_str().ok());
		match text(header::ORIGIN.as_str()) {
			Some("null") => text("sec-fetch-site") == Some("same-origin"),
			Some(origin) => self.0.as_deref() == Some(origin),
			None => false,
		}
	}
}

/// The token of the browser. There is no `Debug`: it is a credential.
pub(super) struct CsrfToken(String);

impl CsrfToken {
	pub fn parse(raw: &str) -> Option<Self> {
		let shaped = raw.len() == TOKEN_CHARS
			&& raw
				.bytes()
				.all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_');
		shaped.then(|| Self(raw.to_owned()))
	}

	/// The one the browser already has, so several tabs do not invalidate each
	/// other, or a new one and the cookie to set.
	pub fn of(
		headers: &HeaderMap,
		entropy: &dyn Entropy,
	) -> Result<(Self, Option<HeaderValue>), DomainError> {
		if let Some(token) = Self::from_cookie(headers) {
			return Ok((token, None));
		}
		let bytes = random::<TOKEN_BYTES>(entropy)?;
		let token = Self(URL_SAFE_NO_PAD.encode(bytes));
		// `Lax`, not `Strict`: the browser arrives here by a chain of
		// redirects that another site started.
		let cookie = HeaderValue::from_str(&format!(
			"{CSRF_COOKIE}={}; Path=/; HttpOnly; Secure; SameSite=Lax",
			token.0
		))
		.map_err(|_| DomainError::unavailable("the cookie is not a header value"))?;
		Ok((token, Some(cookie)))
	}

	pub fn expose(&self) -> &str {
		&self.0
	}

	fn from_cookie(headers: &HeaderMap) -> Option<Self> {
		cookies(headers)
			.0
			.iter()
			.find(|(name, _)| name == CSRF_COOKIE)
			.and_then(|(_, value)| Self::parse(value))
	}
}

/// Did the form come from the screen this browser was shown?
pub(super) fn verify(headers: &HeaderMap, allowed: &AllowedOrigin, submitted: &str) -> bool {
	allowed.sent(headers)
		&& match (CsrfToken::from_cookie(headers), CsrfToken::parse(submitted)) {
			(Some(cookie), Some(field)) => {
				constant_time_eq(cookie.0.as_bytes(), field.0.as_bytes())
			}
			_ => false,
		}
}

#[cfg(test)]
mod tests {
	use super::*;

	const TOKEN: &str = "abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQ";
	const OTHER: &str = "Abcdefghijklmnopqrstuvwxyzabcdefghijklmnopq";

	fn accepted(origin: Option<&str>, site: Option<&str>, cookie: &str, field: &str) -> bool {
		let mut headers = HeaderMap::new();
		let cookie = format!("{CSRF_COOKIE}={cookie}");
		for (name, value) in [
			("origin", origin),
			("sec-fetch-site", site),
			("cookie", Some(cookie.as_str())),
		] {
			if let Some(value) = value {
				headers.insert(name, HeaderValue::from_str(value).unwrap());
			}
		}
		let allowed = AllowedOrigin::from_issuer("https://idp.yimall.co/");
		verify(&headers, &allowed, field)
	}

	#[test]
	fn only_the_own_origin_is_accepted() {
		for (origin, site, expected) in [
			(Some("https://idp.yimall.co"), None, true),
			(Some("null"), Some("same-origin"), true),
			(Some("null"), Some("cross-site"), false),
			(Some("null"), Some("same-site"), false),
			(Some("null"), None, false),
			(Some("https://evil.example"), Some("same-origin"), false),
			(Some("https://idp.yimall.co.evil.example"), None, false),
			(Some("http://idp.yimall.co"), None, false),
			(None, Some("same-origin"), false),
		] {
			assert_eq!(accepted(origin, site, TOKEN, TOKEN), expected, "{origin:?}");
		}
	}

	#[test]
	fn the_field_must_repeat_the_cookie() {
		let origin = Some("https://idp.yimall.co");
		for (cookie, field) in [
			(TOKEN, OTHER),
			(TOKEN, ""),
			("", TOKEN),
			("", ""),
			("x", "x"),
		] {
			assert!(!accepted(origin, None, cookie, field), "{cookie} {field}");
		}
	}

	#[test]
	fn without_a_valid_issuer_no_origin_is_accepted() {
		for issuer in ["", "http://idp.yimall.co", "idp"] {
			let mut headers = HeaderMap::new();
			headers.insert(
				header::ORIGIN,
				HeaderValue::from_static("http://idp.yimall.co"),
			);
			assert!(!AllowedOrigin::from_issuer(issuer).sent(&headers));
		}
	}
}
