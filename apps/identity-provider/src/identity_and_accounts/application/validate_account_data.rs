//! Validación de perfil y contraseña (US-004: FR-014, FR-015, FR-029,
//! FR-082).
//!
//! La unicidad del alias frente a otras cuentas (FR-016) y del correo
//! necesita el repositorio de cuentas y llega en T-02; aquí solo se
//! valida cada dato por sí mismo.

use std::sync::Arc;

use thiserror::Error;

use super::ports::{Clock, LeakedPasswordCheck};
use crate::identity_and_accounts::domain::{
	CalendarDate, CandidatePassword, PasswordRejection, Profile, ProfileValidationError, RawProfile,
};

/// Por qué no se acepta una contraseña.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum PasswordValidationError {
	/// Incumple la política o está filtrada: se indican las reglas (FR-029).
	#[error(transparent)]
	Rejected(#[from] PasswordRejection),
	/// No se pudo comprobar si está filtrada. Se rechaza la operación
	/// (falla cerrado) en lugar de aceptar una contraseña sin comprobar.
	#[error("no se pudo comprobar si la contraseña está filtrada")]
	CheckUnavailable,
}

/// Caso de uso de validación de datos de cuenta.
#[derive(Clone)]
pub struct ValidateAccountData {
	clock: Arc<dyn Clock>,
	leaked: Arc<dyn LeakedPasswordCheck>,
}

impl ValidateAccountData {
	pub fn new(clock: Arc<dyn Clock>, leaked: Arc<dyn LeakedPasswordCheck>) -> Self {
		Self { clock, leaked }
	}

	/// Valida el perfil con la edad mínima calculada a la fecha UTC de hoy
	/// (FR-014, FR-015).
	pub fn validate_profile(&self, raw: &RawProfile) -> Result<Profile, ProfileValidationError> {
		let today = CalendarDate::from_timestamp(self.clock.now());
		Profile::validate(raw, today)
	}

	/// Valida la política y después comprueba si está filtrada (FR-029,
	/// FR-082). La comprobación de filtradas solo se hace si la política se
	/// cumple, para no enviar a un servicio externo contraseñas que ya se
	/// rechazan.
	pub async fn validate_password(
		&self,
		raw: &str,
	) -> Result<CandidatePassword, PasswordValidationError> {
		let candidate = CandidatePassword::validate(raw)?;
		let leaked = self
			.leaked
			.is_leaked(&candidate)
			.await
			.map_err(|_| PasswordValidationError::CheckUnavailable)?;
		if leaked {
			return Err(PasswordRejection::leaked().into());
		}
		Ok(candidate)
	}
}
