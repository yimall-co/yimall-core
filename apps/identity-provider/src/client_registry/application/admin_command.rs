//! Comando común de la API de administración sobre un cliente.

use std::fmt;

use super::support::Redacted;

/// Solicitud de administración sobre un cliente. El adaptador del borde pasa
/// el valor crudo de la cabecera `Authorization` (FR-070) y el `client_id` de
/// la ruta, sin validar: uno mal formado se trata como inexistente (D-11).
#[derive(Clone, Copy)]
pub struct AdminClientCommand<'a> {
	/// Cabecera `Authorization` de la solicitud, si la hay.
	pub authorization_header: Option<&'a str>,
	pub client_id: &'a str,
}

/// La credencial del administrador no se imprime (NFR-003).
impl fmt::Debug for AdminClientCommand<'_> {
	fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
		f.debug_struct("AdminClientCommand")
			.field(
				"authorization_header",
				&self.authorization_header.map(|_| Redacted),
			)
			.field("client_id", &self.client_id)
			.finish()
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	// NFR-003: `Debug` no muestra la credencial del administrador
	#[test]
	fn nfr003_debug_hides_the_authorization_header() {
		let command = AdminClientCommand {
			authorization_header: Some("Bearer credencial-secreta"),
			client_id: "abc",
		};
		let rendered = format!("{command:?}");
		assert!(!rendered.contains("credencial-secreta"), "{rendered}");
		assert!(
			rendered.contains("abc") && rendered.contains("redacted"),
			"{rendered}"
		);
		let anonymous = AdminClientCommand {
			authorization_header: None,
			client_id: "abc",
		};
		assert!(format!("{anonymous:?}").contains("None"));
	}
}
