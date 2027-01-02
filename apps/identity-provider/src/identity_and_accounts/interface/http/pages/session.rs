//! La sesión de las páginas (BR-035, decisiones D-2 y D-3 de la ODD). Todo vive
//! en dos cookies del navegador: nada se guarda en la base.
//!
//! - `__Host-idp_account`: el access token, que **es** la sesión. Cada petición
//!   lo comprueba en `authorization`.
//! - `__Host-idp_account_login`: el secreto de una vuelta por `authorization` y
//!   a qué página volver. De él salen `state`, `nonce` y el verificador de
//!   PKCE: quien no lo tiene no puede terminar el inicio de otro navegador.

use axum::http::{HeaderMap, HeaderValue, header};
use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use sha2::{Digest, Sha256};
use url::Url;

use crate::identity_and_accounts::application::ports::SignInAttempt;
use crate::identity_and_accounts::domain::{BrowserToken, SecretText};
use crate::shared_kernel::constant_time_eq;

pub const SESSION_COOKIE: &str = "__Host-idp_account";
pub const LOGIN_COOKIE: &str = "__Host-idp_account_login";
/// Lo que vive el access token (BR-004 de `authorization`).
const SESSION_MAX_AGE_SECS: u32 = 900;
/// Lo que vive la solicitud pendiente de `authorization`.
const LOGIN_MAX_AGE_SECS: u32 = 600;

/// La página a la que se vuelve tras pasar por `authorization`. Cerrada: nunca
/// sale de un dato recibido.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Target {
	Home,
	Email,
	Password,
	Deletion,
}

impl Target {
	const ALL: [Self; 4] = [Self::Home, Self::Email, Self::Password, Self::Deletion];

	pub fn path(self) -> &'static str {
		match self {
			Self::Home => "/account",
			Self::Email => "/account/email",
			Self::Password => "/account/password",
			Self::Deletion => "/account/deletion",
		}
	}

	/// Una ruta de la lista cerrada; cualquier otra lleva al inicio (FR-138).
	pub fn from_path(path: &str) -> Self {
		Self::ALL
			.into_iter()
			.find(|target| target.path() == path)
			.unwrap_or(Self::Home)
	}

	fn name(self) -> &'static str {
		match self {
			Self::Home => "home",
			Self::Email => "email",
			Self::Password => "password",
			Self::Deletion => "deletion",
		}
	}
}

fn derive(purpose: &str, secret: &str) -> String {
	let mut hasher = Sha256::new();
	hasher.update(purpose.as_bytes());
	hasher.update([0]);
	hasher.update(secret.as_bytes());
	URL_SAFE_NO_PAD.encode(hasher.finalize())
}

/// Una vuelta por `authorization`. Sin `Debug`: es una credencial.
pub struct Login {
	secret: BrowserToken,
	target: Target,
}

impl Login {
	pub fn start(target: Target) -> Result<Self, getrandom::Error> {
		Ok(Self {
			secret: BrowserToken::generate()?,
			target,
		})
	}

	pub fn from_cookie(headers: &HeaderMap) -> Option<Self> {
		let raw = cookie(headers, LOGIN_COOKIE)?;
		let (secret, target) = raw.split_once('.')?;
		Some(Self {
			secret: BrowserToken::parse(secret)?,
			target: Target::ALL.into_iter().find(|t| t.name() == target)?,
		})
	}

	pub fn attempt(&self, recent: bool, second_factor: bool) -> SignInAttempt {
		let challenge = Sha256::digest(self.verifier().as_bytes());
		SignInAttempt {
			state: self.state(),
			nonce: self.nonce(),
			code_challenge: URL_SAFE_NO_PAD.encode(challenge),
			recent,
			second_factor,
		}
	}

	pub fn state(&self) -> String {
		derive("idp-account-state", self.secret.expose())
	}

	pub fn nonce(&self) -> String {
		derive("idp-account-nonce", self.secret.expose())
	}

	pub fn verifier(&self) -> String {
		derive("idp-account-verifier", self.secret.expose())
	}

	pub fn target(&self) -> Target {
		self.target
	}

	pub fn set_cookie(&self) -> HeaderValue {
		let value = format!("{}.{}", self.secret.expose(), self.target.name());
		set_cookie(LOGIN_COOKIE, &value, LOGIN_MAX_AGE_SECS)
	}
}

pub fn clear(name: &str) -> HeaderValue {
	set_cookie(name, "", 0)
}

pub fn set_session(token: &SecretText) -> HeaderValue {
	set_cookie(SESSION_COOKIE, token.expose(), SESSION_MAX_AGE_SECS)
}

/// `Lax`: a «Mi cuenta» se llega también desde enlaces de otros sitios.
fn set_cookie(name: &str, value: &str, max_age: u32) -> HeaderValue {
	// Un JWT, base64url o vacío: siempre vale como cabecera.
	HeaderValue::from_str(&format!(
		"{name}={value}; Max-Age={max_age}; Path=/; HttpOnly; Secure; SameSite=Lax"
	))
	.unwrap_or_else(|_| HeaderValue::from_static(""))
}

pub fn session_token(headers: &HeaderMap) -> Option<SecretText> {
	cookie(headers, SESSION_COOKIE)
		.filter(|value| !value.is_empty())
		.map(SecretText::new)
}

fn cookie<'a>(headers: &'a HeaderMap, name: &str) -> Option<&'a str> {
	headers
		.get_all(header::COOKIE)
		.iter()
		.filter_map(|value| value.to_str().ok())
		.flat_map(|line| line.split(';'))
		.filter_map(|pair| pair.trim().split_once('='))
		.find(|(known, _)| *known == name)
		.map(|(_, value)| value)
}

/// El campo oculto de los formularios: atado a la sesión que los mostró.
pub fn csrf_token(session: &SecretText) -> String {
	derive("idp-account-csrf", session.expose())
}

pub fn csrf_matches(session: &SecretText, submitted: &str) -> bool {
	constant_time_eq(csrf_token(session).as_bytes(), submitted.as_bytes())
}

/// El único origen que puede enviar los formularios (NFR-011).
#[derive(Clone)]
pub struct AllowedOrigin(Option<String>);

impl AllowedOrigin {
	pub fn from_issuer(issuer: &str) -> Self {
		Self(
			Url::parse(issuer)
				.ok()
				.filter(|url| url.scheme() == "https" && url.host_str().is_some())
				.map(|url| url.origin().ascii_serialization()),
		)
	}

	/// Con `Referrer-Policy: no-referrer` el navegador envía `Origin: null`:
	/// se acepta solo con `Sec-Fetch-Site: same-origin`, que una página no
	/// puede falsificar.
	pub fn sent(&self, headers: &HeaderMap) -> bool {
		let text = |name: &str| headers.get(name).and_then(|value| value.to_str().ok());
		match text(header::ORIGIN.as_str()) {
			Some("null") => text("sec-fetch-site") == Some("same-origin"),
			Some(origin) => self.0.as_deref() == Some(origin),
			None => false,
		}
	}
}
