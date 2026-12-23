//! Cookies of the context (NFR-005, decisions 7 and 9). All of them carry the
//! `__Host-` prefix, so the browser demands `Secure`, `Path=/` and no `Domain`.
//!
//! - Session cookies, one **per slot** (`__Host-idp_session_<n>`, `n` in
//!   `0..=4`, decision 12): random value, rotates on every authentication,
//!   only its hash is stored. `HttpOnly; Secure; SameSite=Lax`. They are the
//!   only credential of SSO: each one opens the session of its own slot.
//! - Browser cookie: persistent (90 days), groups the sessions of the browser
//!   for the limit of 5 (BR-007) and marks it as known (FR-074). It never
//!   authenticates and never locates a session.
//! - CSRF cookie: the pre-login random token of the double-submit check.
//! - Pending-login cookie: the handle of a login that passed the password and
//!   waits for its second factor or enrollment (US-004, US-005). Short lived,
//!   `HttpOnly; Secure; SameSite=Strict`, only its hash is stored.
//! - Recovery cookie: the handle of a password recovery whose code was
//!   verified (US-009). Same attributes as the pending-login cookie.

use axum::http::{HeaderMap, HeaderValue, header};

use crate::authentication::domain::{
	BrowserId, CsrfToken, KNOWN_BROWSER_SECS, PENDING_LOGIN_SECS, PendingLoginHandle,
	RECOVERY_SECS, RecoveryHandle, SessionCookie, SessionPolicy, SessionSlot, SlotCookie,
};

/// Name of a session cookie is this prefix followed by the slot number.
pub const SESSION_COOKIE_PREFIX: &str = "__Host-idp_session_";
pub const BROWSER_COOKIE: &str = "__Host-idp_browser";
pub const CSRF_COOKIE: &str = "__Host-idp_csrf";
pub const PENDING_LOGIN_COOKIE: &str = "__Host-idp_login";
pub const RECOVERY_COOKIE: &str = "__Host-idp_recovery";

fn header_value(text: &str) -> HeaderValue {
	// The values are base64url or numbers: always valid header text.
	HeaderValue::from_str(text).unwrap_or_else(|_| HeaderValue::from_static(""))
}

/// Name of the session cookie of a slot, e.g. `__Host-idp_session_2`.
pub fn session_cookie_name(slot: SessionSlot) -> String {
	format!("{SESSION_COOKIE_PREFIX}{}", slot.index())
}

/// `Set-Cookie` of the session of a slot. A remembered session outlives the
/// browser: its cookie lasts as long as the maximum absolute limit of a
/// session (BR-006); without «recordarme» it is a browser-session cookie.
///
/// Doubt (SPEC silent): on a re-authentication of an old remembered session the
/// `Max-Age` is again the full 30 days even though the original absolute limit
/// may be nearer. The server decides validity, so the cookie only lives longer
/// than the session.
pub fn set_session_cookie(
	slot: SessionSlot,
	cookie: &SessionCookie,
	remember: bool,
) -> HeaderValue {
	let max_age = if remember {
		format!(
			"; Max-Age={}",
			SessionPolicy::for_remember(true).absolute_secs()
		)
	} else {
		String::new()
	};
	header_value(&format!(
		"{}={}; Path=/{max_age}; HttpOnly; Secure; SameSite=Lax",
		session_cookie_name(slot),
		cookie.expose()
	))
}

/// Deletes the session cookie of a slot once its session was closed (FR-056):
/// same name, `Path` and attributes as the one that set it, empty value and
/// `Max-Age=0`. Only the cookie of that slot: the others hold other sessions.
pub fn clear_session_cookie(slot: SessionSlot) -> HeaderValue {
	header_value(&format!(
		"{}=; Path=/; Max-Age=0; HttpOnly; Secure; SameSite=Lax",
		session_cookie_name(slot)
	))
}

/// `Set-Cookie` of the persistent browser identifier (90 days).
pub fn set_browser_cookie(browser: &BrowserId) -> HeaderValue {
	header_value(&format!(
		"{BROWSER_COOKIE}={}; Path=/; Max-Age={KNOWN_BROWSER_SECS}; HttpOnly; Secure; SameSite=Lax",
		browser.expose()
	))
}

/// `Set-Cookie` of the CSRF token. Strict: it is never needed on a cross-site
/// navigation.
pub fn set_csrf_cookie(token: &CsrfToken) -> HeaderValue {
	header_value(&format!(
		"{CSRF_COOKIE}={}; Path=/; HttpOnly; Secure; SameSite=Strict",
		token.expose()
	))
}

/// `Set-Cookie` of the pending-login handle. It lives as long as the pending
/// login does and is never sent cross-site.
pub fn set_pending_login_cookie(handle: &PendingLoginHandle) -> HeaderValue {
	header_value(&format!(
		"{PENDING_LOGIN_COOKIE}={}; Path=/; Max-Age={PENDING_LOGIN_SECS}; HttpOnly; Secure; SameSite=Strict",
		handle.expose()
	))
}

/// Deletes the pending-login cookie once it led to an authentication.
pub fn clear_pending_login_cookie() -> HeaderValue {
	header_value(&format!(
		"{PENDING_LOGIN_COOKIE}=; Path=/; Max-Age=0; HttpOnly; Secure; SameSite=Strict"
	))
}

/// `Set-Cookie` of the recovery handle. It lives as long as the recovery does
/// and is never sent cross-site.
pub fn set_recovery_cookie(handle: &RecoveryHandle) -> HeaderValue {
	header_value(&format!(
		"{RECOVERY_COOKIE}={}; Path=/; Max-Age={RECOVERY_SECS}; HttpOnly; Secure; SameSite=Strict",
		handle.expose()
	))
}

/// Deletes the recovery cookie once the password changed.
pub fn clear_recovery_cookie() -> HeaderValue {
	header_value(&format!(
		"{RECOVERY_COOKIE}=; Path=/; Max-Age=0; HttpOnly; Secure; SameSite=Strict"
	))
}

fn cookie_value<'a>(headers: &'a HeaderMap, name: &str) -> Option<&'a str> {
	headers
		.get_all(header::COOKIE)
		.iter()
		.filter_map(|value| value.to_str().ok())
		.flat_map(|line| line.split(';'))
		.filter_map(|pair| pair.trim().split_once('='))
		.find(|(candidate, _)| *candidate == name)
		.map(|(_, value)| value)
}

/// The browser identifier of the request, if it carries one with the shape of
/// a token. Missing and malformed look the same.
pub fn browser_cookie(headers: &HeaderMap) -> Option<BrowserId> {
	cookie_value(headers, BROWSER_COOKIE).and_then(BrowserId::parse)
}

/// The session cookies of the request, one per slot, with the shape of a
/// token. Missing and malformed ones are ignored: they look the same. Whether
/// a cookie opens a session is decided later against the stored hashes.
pub fn session_cookies(headers: &HeaderMap) -> Vec<SlotCookie> {
	SessionSlot::ALL
		.into_iter()
		.filter_map(|slot| {
			cookie_value(headers, &session_cookie_name(slot))
				.and_then(SessionCookie::parse)
				.map(|cookie| SlotCookie::new(slot, cookie.hash()))
		})
		.collect()
}

/// The pending-login handle of the request, if it has the shape of a token.
pub fn pending_login_cookie(headers: &HeaderMap) -> Option<PendingLoginHandle> {
	cookie_value(headers, PENDING_LOGIN_COOKIE).and_then(PendingLoginHandle::parse)
}

/// The recovery handle of the request, if it has the shape of a token.
pub fn recovery_cookie(headers: &HeaderMap) -> Option<RecoveryHandle> {
	cookie_value(headers, RECOVERY_COOKIE).and_then(RecoveryHandle::parse)
}

pub fn csrf_cookie(headers: &HeaderMap) -> Option<CsrfToken> {
	cookie_value(headers, CSRF_COOKIE).and_then(CsrfToken::parse)
}

#[cfg(test)]
mod tests {
	use super::*;

	fn headers(lines: &[&str]) -> HeaderMap {
		let mut headers = HeaderMap::new();
		for line in lines {
			headers.append(header::COOKIE, HeaderValue::from_str(line).unwrap());
		}
		headers
	}

	fn slot(n: u8) -> SessionSlot {
		SessionSlot::new(n).unwrap()
	}

	fn text(value: &HeaderValue) -> &str {
		value.to_str().unwrap()
	}

	// NFR-005: `__Host-`, HttpOnly, Secure, SameSite=Lax
	#[test]
	fn the_session_cookie_has_the_nfr_005_attributes() {
		let cookie = SessionCookie::generate().unwrap();
		let value = set_session_cookie(slot(3), &cookie, false);
		let value = text(&value);
		assert!(value.starts_with(&format!("__Host-idp_session_3={}", cookie.expose())));
		for attribute in ["Path=/", "HttpOnly", "Secure", "SameSite=Lax"] {
			assert!(value.contains(attribute), "{attribute}");
		}
		assert!(!value.contains("Domain") && !value.contains("Max-Age"));
	}

	// FR-056: the deletion repeats the name and attributes of the cookie
	#[test]
	fn clearing_a_session_cookie_repeats_its_name_and_attributes_with_max_age_zero() {
		let cleared = clear_session_cookie(slot(3));
		let cleared = text(&cleared);
		assert!(cleared.starts_with("__Host-idp_session_3=;"), "{cleared}");
		for attribute in ["Path=/", "Max-Age=0", "HttpOnly", "Secure", "SameSite=Lax"] {
			assert!(cleared.contains(attribute), "{attribute}");
		}
		assert!(!cleared.contains("Domain"));
		assert!(
			clear_session_cookie(slot(0))
				.to_str()
				.unwrap()
				.starts_with("__Host-idp_session_0=;")
		);
	}

	// BR-006: «recordarme» keeps the cookie 30 days
	#[test]
	fn a_remembered_session_cookie_lasts_the_absolute_limit() {
		let value = set_session_cookie(slot(0), &SessionCookie::generate().unwrap(), true);
		assert!(text(&value).contains("Max-Age=2592000"));
	}

	// Decision 9: the browser cookie lasts 90 days
	#[test]
	fn the_browser_cookie_is_persistent_for_90_days() {
		let browser = BrowserId::generate().unwrap();
		let value = set_browser_cookie(&browser);
		let value = text(&value);
		assert!(value.starts_with(&format!("__Host-idp_browser={}", browser.expose())));
		for attribute in [
			"Path=/",
			"Max-Age=7776000",
			"HttpOnly",
			"Secure",
			"SameSite=Lax",
		] {
			assert!(value.contains(attribute), "{attribute}");
		}
	}

	// NFR-011, decision 7
	#[test]
	fn the_csrf_cookie_is_strict_and_host_prefixed() {
		let token = CsrfToken::generate().unwrap();
		let value = set_csrf_cookie(&token);
		let value = text(&value);
		assert!(value.starts_with(&format!("__Host-idp_csrf={}", token.expose())));
		for attribute in ["Path=/", "HttpOnly", "Secure", "SameSite=Strict"] {
			assert!(value.contains(attribute), "{attribute}");
		}
	}

	// NFR-005: the handle is a secret cookie, short lived and never cross-site
	#[test]
	fn the_pending_login_cookie_is_short_lived_strict_and_clearable() {
		let handle = PendingLoginHandle::generate().unwrap();
		let value = set_pending_login_cookie(&handle);
		let value = text(&value);
		assert!(value.starts_with(&format!("__Host-idp_login={}", handle.expose())));
		for attribute in [
			"Path=/",
			"Max-Age=600",
			"HttpOnly",
			"Secure",
			"SameSite=Strict",
		] {
			assert!(value.contains(attribute), "{attribute}");
		}
		assert!(!value.contains("Domain"));
		let cleared = clear_pending_login_cookie();
		let cleared = text(&cleared);
		assert!(cleared.starts_with("__Host-idp_login=;") && cleared.contains("Max-Age=0"));
		let line = format!("a=1; __Host-idp_login={}", handle.expose());
		assert_eq!(
			pending_login_cookie(&headers(&[&line])).unwrap().hash(),
			handle.hash()
		);
		assert!(pending_login_cookie(&headers(&["__Host-idp_login=short"])).is_none());
		assert!(pending_login_cookie(&headers(&["idp_login=x"])).is_none());
	}

	#[test]
	fn the_recovery_cookie_is_short_lived_strict_and_clearable() {
		let handle = RecoveryHandle::generate().unwrap();
		let value = set_recovery_cookie(&handle);
		let value = text(&value);
		assert!(value.starts_with(&format!("__Host-idp_recovery={}", handle.expose())));
		for attribute in [
			"Path=/",
			"Max-Age=600",
			"HttpOnly",
			"Secure",
			"SameSite=Strict",
		] {
			assert!(value.contains(attribute), "{attribute}");
		}
		assert!(!value.contains("Domain"));
		let cleared = clear_recovery_cookie();
		let cleared = text(&cleared);
		assert!(cleared.starts_with("__Host-idp_recovery=;") && cleared.contains("Max-Age=0"));
		let line = format!("a=1; __Host-idp_recovery={}", handle.expose());
		assert_eq!(
			recovery_cookie(&headers(&[&line])).unwrap().hash(),
			handle.hash()
		);
		assert!(recovery_cookie(&headers(&["__Host-idp_recovery=short"])).is_none());
		assert!(recovery_cookie(&headers(&["idp_recovery=x"])).is_none());
	}

	#[test]
	fn cookies_are_read_by_exact_name_from_among_others() {
		let browser = BrowserId::generate().unwrap();
		let token = CsrfToken::generate().unwrap();
		let line = format!(
			"a=1; {BROWSER_COOKIE}={}; b=2; {CSRF_COOKIE}={}",
			browser.expose(),
			token.expose()
		);
		let request = headers(&[&line]);
		assert_eq!(browser_cookie(&request).unwrap().hash(), browser.hash());
		assert!(csrf_cookie(&request).unwrap().same_as(&token));
		let second = format!("{CSRF_COOKIE}={}", token.expose());
		assert!(csrf_cookie(&headers(&["a=1", &second])).is_some());
	}

	// Decision 12: one cookie per slot, found by its exact name
	#[test]
	fn the_session_cookies_are_read_one_per_slot_by_exact_name() {
		let (zero, three) = (
			SessionCookie::generate().unwrap(),
			SessionCookie::generate().unwrap(),
		);
		let line = format!(
			"{}={}; a=1; {}={}",
			session_cookie_name(slot(0)),
			zero.expose(),
			session_cookie_name(slot(3)),
			three.expose()
		);
		let found = session_cookies(&headers(&[&line]));
		assert_eq!(
			found,
			[
				SlotCookie::new(slot(0), zero.hash()),
				SlotCookie::new(slot(3), three.hash())
			]
		);
		assert_eq!(session_cookie_name(slot(4)), "__Host-idp_session_4");
	}

	#[test]
	fn foreign_out_of_range_or_malformed_session_cookies_are_ignored() {
		let value = SessionCookie::generate().unwrap();
		for line in [
			// the old single name, a slot out of range and no prefix
			format!("__Host-idp_session={}", value.expose()),
			format!("__Host-idp_session_5={}", value.expose()),
			format!("idp_session_0={}", value.expose()),
			// the browser cookie is not a session cookie
			format!("{BROWSER_COOKIE}={}", value.expose()),
			"__Host-idp_session_1=short".to_owned(),
		] {
			assert!(session_cookies(&headers(&[&line])).is_empty(), "{line}");
		}
		assert!(session_cookies(&HeaderMap::new()).is_empty());
	}

	#[test]
	fn a_missing_foreign_or_malformed_cookie_yields_nothing() {
		let token = CsrfToken::generate().unwrap();
		assert!(browser_cookie(&HeaderMap::new()).is_none());
		assert!(csrf_cookie(&headers(&["a=1; b=2"])).is_none());
		// without the prefix it is another cookie
		assert!(csrf_cookie(&headers(&[&format!("idp_csrf={}", token.expose())])).is_none());
		assert!(csrf_cookie(&headers(&[&format!("{CSRF_COOKIE}=short")])).is_none());
		assert!(browser_cookie(&headers(&[&format!("{BROWSER_COOKIE}=short")])).is_none());
	}
}
