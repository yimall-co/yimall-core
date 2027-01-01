//! Puertos de las páginas «Mi cuenta»: el cliente OpenID Connect propio
//! (BR-018, BR-035) y las aplicaciones con acceso (FR-133, FR-134).

use std::net::IpAddr;

use async_trait::async_trait;

use crate::identity_and_accounts::domain::{AccountId, SecretText};
use crate::shared_kernel::{DomainError, Timestamp};

/// Antigüedad máxima de la autenticación para una operación sensible, en
/// segundos (BR-011).
pub const SENSITIVE_MAX_AGE_SECS: i64 = 300;

/// Una vuelta por `authorization` (código de autorización con PKCE, FR-020).
pub struct SignInAttempt {
	pub state: String,
	pub nonce: String,
	/// `S256` del verificador.
	pub code_challenge: String,
	/// Para una operación sensible: exige una autenticación reciente.
	pub recent: bool,
	/// Exige además el segundo factor: la cuenta tiene uno (BR-011).
	pub second_factor: bool,
}

/// Quién abrió las páginas y cómo se autenticó.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PageSession {
	pub sub: AccountId,
	pub auth_time: Timestamp,
	pub second_factor: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RedeemError {
	/// El código no vale, o lo recibido no corresponde al intento.
	Rejected,
	Unavailable,
}

/// `authorization`, para el cliente de las páginas.
#[async_trait]
pub trait AccountSignIn: Send + Sync {
	/// A dónde va el navegador.
	fn authorization_location(&self, attempt: &SignInAttempt) -> String;

	/// Canjea el código por el access token, que es la sesión (FR-131).
	async fn redeem(
		&self,
		code: &str,
		verifier: &str,
		nonce: &str,
		ip: Option<IpAddr>,
	) -> Result<SecretText, RedeemError>;

	/// `None` si el token ya no está activo, su cuenta tampoco, o se emitió
	/// para otro cliente (FR-131, FR-132).
	async fn session(&self, token: &SecretText) -> Result<Option<PageSession>, DomainError>;
}

/// Una aplicación a la que la persona dio acceso.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConnectedApplication {
	pub client_id: String,
	pub name: Option<String>,
	/// Última vez que se le dio o amplió el acceso.
	pub since: Timestamp,
	/// Qué puede hacer, en español.
	pub permissions: Vec<String>,
}

/// La API del usuario final de `consent-and-grants`, con el access token de la
/// sesión.
#[async_trait]
pub trait ConnectedApplications: Send + Sync {
	/// Las primeras 100, y si hay más.
	async fn list(
		&self,
		token: &SecretText,
	) -> Result<(Vec<ConnectedApplication>, bool), DomainError>;

	/// Retirar un acceso que ya no existe no es un error.
	async fn revoke(
		&self,
		token: &SecretText,
		client_id: &str,
		ip: Option<IpAddr>,
	) -> Result<(), DomainError>;
}
