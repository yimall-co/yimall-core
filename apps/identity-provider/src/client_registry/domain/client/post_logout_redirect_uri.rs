//! `post_logout_redirect_uris` (FR-051, FR-093, D-5, D-25).

use url::Url;

use super::redirect_uri::is_dangerous_scheme;
use crate::shared_kernel::DomainError;

/// URI absoluta a la que el cliente redirige tras cerrar sesión: `https` o
/// un esquema alternativo (privado). Conserva el texto original.
///
/// Que `http` sea admisible depende del tipo de cliente (FR-051) y de la
/// política configurada (FR-093): lo decide `ClientMetadata`, no este tipo.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct PostLogoutRedirectUri {
	raw: String,
	http: bool,
}

impl PostLogoutRedirectUri {
	pub fn parse(raw: &str) -> Result<Self, DomainError> {
		let invalid = |reason: &str| {
			DomainError::invalid_client_metadata(format!(
				"post_logout_redirect_uris: {reason}: {raw:?}"
			))
		};
		// `Url::parse` recorta espacios en los extremos; aquí se rechazan.
		if raw.chars().any(|c| c.is_whitespace() || c.is_control()) {
			return Err(invalid("no es una URI absoluta válida"));
		}
		let url = Url::parse(raw).map_err(|_| invalid("no es una URI absoluta"))?;
		if is_dangerous_scheme(url.scheme()) {
			return Err(invalid("el esquema no es un destino de redirección seguro"));
		}
		Ok(Self {
			raw: raw.to_owned(),
			http: url.scheme() == "http",
		})
	}

	/// Rehidrata una URI ya guardada (D-36): solo exige una URI absoluta; no
	/// reaplica la lista de esquemas peligrosos ni la política de `http`.
	pub(super) fn restore(raw: &str) -> Result<Self, DomainError> {
		let invalid =
			|| DomainError::invalid_client_metadata("post_logout_redirect_uri guardada no válida");
		if raw.chars().any(|c| c.is_whitespace() || c.is_control()) {
			return Err(invalid());
		}
		let url = Url::parse(raw).map_err(|_| invalid())?;
		Ok(Self {
			raw: raw.to_owned(),
			http: url.scheme() == "http",
		})
	}

	pub fn as_str(&self) -> &str {
		&self.raw
	}

	pub fn is_http(&self) -> bool {
		self.http
	}
}

#[cfg(test)]
mod tests {
	use super::*;
	use crate::shared_kernel::ArgumentKind;

	fn assert_invalid(raw: &str) {
		let error = PostLogoutRedirectUri::parse(raw).expect_err(raw);
		assert_eq!(
			error.argument_kind(),
			Some(ArgumentKind::InvalidClientMetadata),
			"{raw}"
		);
	}

	// FR-051: https y esquemas alternativos son URIs absolutas válidas
	#[test]
	fn accepts_https_private_schemes_and_http() {
		for ok in [
			"https://app.ejemplo.co/sesion-cerrada",
			"co.trucker.app:/sesion-cerrada",
			"http://app.ejemplo.co/sesion-cerrada",
		] {
			assert_eq!(PostLogoutRedirectUri::parse(ok).expect(ok).as_str(), ok);
		}
	}

	// FR-051: debe ser absoluta
	#[test]
	fn rejects_non_absolute_uris() {
		for bad in [
			"",
			"/sesion-cerrada",
			"panel.ejemplo.co/x",
			" https://a.co/x",
			"a b",
		] {
			assert_invalid(bad);
		}
	}

	// D-25: mismo denylist que los redirect URIs native
	#[test]
	fn rejects_dangerous_schemes() {
		for bad in [
			"javascript:alert(1)",
			"data:text/html,x",
			"file:///etc/passwd",
		] {
			assert_invalid(bad);
		}
	}

	// FR-051 / FR-093: solo `http` exige una decisión según el tipo de cliente
	#[test]
	fn only_http_reports_is_http() {
		assert!(
			PostLogoutRedirectUri::parse("http://a.co/x")
				.unwrap()
				.is_http()
		);
		assert!(
			!PostLogoutRedirectUri::parse("https://a.co/x")
				.unwrap()
				.is_http()
		);
		assert!(
			!PostLogoutRedirectUri::parse("co.trucker.app:/x")
				.unwrap()
				.is_http()
		);
	}
}
