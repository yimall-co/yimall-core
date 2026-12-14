//! Errores de validación del dominio. Nunca contienen los valores recibidos
//! (pueden ser datos personales o contraseñas): solo el campo y la regla.

use std::fmt;

use thiserror::Error;

/// Campo del perfil que puede ser inválido (US-004).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ProfileField {
	Email,
	GivenName,
	FamilyName,
	BirthDate,
	Alias,
	Phone,
}

impl ProfileField {
	/// Nombre del campo tal como lo muestra el formulario (US-004:
	/// «indicando el campo»).
	pub fn label(self) -> &'static str {
		match self {
			Self::Email => "correo",
			Self::GivenName => "nombre",
			Self::FamilyName => "apellidos",
			Self::BirthDate => "fecha de nacimiento",
			Self::Alias => "alias",
			Self::Phone => "teléfono",
		}
	}
}

/// Regla de formato que incumple un dato.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum FieldRule {
	/// Falta un dato obligatorio.
	Required,
	TooShort,
	TooLong,
	InvalidFormat,
	/// El titular no cumple los 18 años (BR-008).
	Underage,
}

/// Un campo inválido y la regla que incumple.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FieldIssue {
	pub field: ProfileField,
	pub rule: FieldRule,
}

/// Todos los campos inválidos de un perfil (FR-014: «indicando cada campo
/// inválido»).
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub struct ProfileValidationError {
	issues: Vec<FieldIssue>,
}

impl ProfileValidationError {
	pub(super) fn new(issues: Vec<FieldIssue>) -> Self {
		Self { issues }
	}

	pub fn issues(&self) -> &[FieldIssue] {
		&self.issues
	}

	/// ¿El campo está entre los inválidos?
	pub fn has(&self, field: ProfileField) -> bool {
		self.issues.iter().any(|issue| issue.field == field)
	}
}

impl fmt::Display for ProfileValidationError {
	fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
		let fields: Vec<&str> = self.issues.iter().map(|i| i.field.label()).collect();
		write!(f, "datos inválidos: {}", fields.join(", "))
	}
}

/// Regla de la política de contraseñas (BR-010 de `authentication`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PasswordRule {
	/// Entre 8 y 64 caracteres.
	Length,
	MissingUppercase,
	MissingLowercase,
	MissingDigit,
	MissingSymbol,
	/// Aparece en la API o en la lista local de contraseñas filtradas.
	Leaked,
}

impl PasswordRule {
	/// Descripción de la regla para mostrarla junto al campo.
	pub fn description(self) -> &'static str {
		match self {
			Self::Length => "debe tener entre 8 y 64 caracteres",
			Self::MissingUppercase => "debe tener al menos una mayúscula",
			Self::MissingLowercase => "debe tener al menos una minúscula",
			Self::MissingDigit => "debe tener al menos un número",
			Self::MissingSymbol => "debe tener al menos un símbolo",
			Self::Leaked => "aparece en una lista de contraseñas filtradas",
		}
	}
}

/// Reglas de contraseña incumplidas (FR-029: «indicando las reglas
/// incumplidas»). Nunca incluye la contraseña.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
#[error("la contraseña incumple {} regla(s) de la política", .rules.len())]
pub struct PasswordRejection {
	rules: Vec<PasswordRule>,
}

impl PasswordRejection {
	pub(super) fn new(rules: Vec<PasswordRule>) -> Self {
		Self { rules }
	}

	/// Una contraseña filtrada (comprobación fuera del dominio).
	pub fn leaked() -> Self {
		Self {
			rules: vec![PasswordRule::Leaked],
		}
	}

	pub fn rules(&self) -> &[PasswordRule] {
		&self.rules
	}

	pub fn has(&self, rule: PasswordRule) -> bool {
		self.rules.contains(&rule)
	}
}
