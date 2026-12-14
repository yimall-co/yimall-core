//! Cookie del navegador del autorregistro (decisión 10 del ODD, FR-005).
//!
//! `HttpOnly; Secure; SameSite=Strict; Path=/accounts`: el navegador que hizo
//! el alta es el único que la envía a las rutas de verificación y reenvío. El
//! prefijo `__Secure-` obliga al navegador a exigir `Secure`.

use axum::http::{HeaderMap, HeaderValue, header};

use crate::identity_and_accounts::domain::BrowserToken;

pub const REGISTRATION_COOKIE: &str = "__Secure-idp_registration";
/// El token de una cuenta pendiente se conserva sin límite en la base, pero
/// la cookie vive 24 horas.
const COOKIE_MAX_AGE_SECS: u32 = 86_400;
const COOKIE_PATH: &str = "/accounts";

/// `Set-Cookie` que entrega el token al navegador.
pub fn set_registration_cookie(token: &BrowserToken) -> HeaderValue {
	cookie_value(token.expose(), COOKIE_MAX_AGE_SECS)
}

/// `Set-Cookie` que borra la cookie (tras verificar el correo).
pub fn clear_registration_cookie() -> HeaderValue {
	cookie_value("", 0)
}

fn cookie_value(value: &str, max_age: u32) -> HeaderValue {
	// El valor es base64url (o vacío): siempre es un valor de cabecera válido.
	HeaderValue::from_str(&format!(
		"{REGISTRATION_COOKIE}={value}; Max-Age={max_age}; Path={COOKIE_PATH}; HttpOnly; Secure; SameSite=Strict"
	))
	.unwrap_or_else(|_| HeaderValue::from_static(""))
}

/// Token de la cookie de registro, si la solicitud trae una con la forma de
/// un token. No distingue «falta» de «mal formada».
pub fn registration_token(headers: &HeaderMap) -> Option<BrowserToken> {
	headers
		.get_all(header::COOKIE)
		.iter()
		.filter_map(|value| value.to_str().ok())
		.flat_map(|line| line.split(';'))
		.filter_map(|pair| pair.trim().split_once('='))
		.find(|(name, _)| *name == REGISTRATION_COOKIE)
		.and_then(|(_, value)| BrowserToken::parse(value))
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

	// Decisión 10: HttpOnly; Secure; SameSite=Strict; Path=/accounts
	#[test]
	fn the_cookie_is_http_only_secure_strict_and_scoped() {
		let token = BrowserToken::generate().unwrap();
		let value = set_registration_cookie(&token);
		let value = value.to_str().unwrap();
		assert!(value.starts_with(&format!("{REGISTRATION_COOKIE}={}", token.expose())));
		for attribute in ["HttpOnly", "Secure", "SameSite=Strict", "Path=/accounts"] {
			assert!(value.contains(attribute), "{attribute}");
		}
		assert!(value.contains("Max-Age=86400"));
	}

	#[test]
	fn clearing_expires_the_cookie_immediately() {
		let value = clear_registration_cookie();
		let value = value.to_str().unwrap();
		assert!(value.contains("Max-Age=0") && value.contains("Path=/accounts"));
	}

	#[test]
	fn the_token_is_read_from_among_other_cookies() {
		let token = BrowserToken::generate().unwrap();
		let line = format!("a=1; {REGISTRATION_COOKIE}={}; b=2", token.expose());
		let found = registration_token(&headers(&[&line])).unwrap();
		assert_eq!(found.expose(), token.expose());
		let second = format!("{REGISTRATION_COOKIE}={}", token.expose());
		assert!(registration_token(&headers(&["a=1", &second])).is_some());
	}

	#[test]
	fn a_missing_foreign_or_malformed_cookie_yields_nothing() {
		assert!(registration_token(&HeaderMap::new()).is_none());
		assert!(registration_token(&headers(&["a=1; b=2"])).is_none());
		let bare = BrowserToken::generate().unwrap();
		assert!(
			registration_token(&headers(&[&format!("idp_registration={}", bare.expose())]))
				.is_none()
		);
		assert!(registration_token(&headers(&[&format!("{REGISTRATION_COOKIE}=corto")])).is_none());
	}
}
