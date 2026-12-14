//! Texto secreto: contraseñas candidatas, códigos y enlaces. Se borra de la
//! memoria al soltarlo y su `Debug` nunca revela el contenido (NFR-008).

use std::fmt;

use zeroize::Zeroizing;

#[derive(Clone)]
pub struct SecretText(Zeroizing<String>);

impl SecretText {
	pub fn new(value: impl Into<String>) -> Self {
		Self(Zeroizing::new(value.into()))
	}

	/// Único acceso al contenido; quien lo llama no debe registrarlo.
	pub fn expose(&self) -> &str {
		&self.0
	}
}

impl fmt::Debug for SecretText {
	fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
		f.write_str("<redacted>")
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn debug_never_reveals_the_content() {
		let secret = SecretText::new("Camion#2026");
		assert_eq!(format!("{secret:?}"), "<redacted>");
		assert_eq!(secret.expose(), "Camion#2026");
	}
}
