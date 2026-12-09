//! Error de los objetos de valor del dominio.

use thiserror::Error;

/// Un valor que no cumple el formato de su concepto. Solo nombra el campo:
/// nunca reproduce el valor recibido (puede ser un dato personal).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
#[error("valor inválido para {field}")]
pub struct InvalidValue {
	field: &'static str,
}

impl InvalidValue {
	pub(crate) fn new(field: &'static str) -> Self {
		Self { field }
	}

	/// Nombre del campo inválido.
	pub fn field(&self) -> &'static str {
		self.field
	}
}
