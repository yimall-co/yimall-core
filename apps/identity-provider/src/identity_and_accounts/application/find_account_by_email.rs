//! Caso de uso `FindAccountByEmail` (US-011: FR-038, BR-003): buscar la
//! cuenta de un correo para la recuperación de contraseña de `authentication`
//! (FR-059).
//!
//! Es una lectura (CQRS-lite): abre una transacción solo para leer, no toma
//! candados ni escribe, y no audita ni publica nada (la SPEC no lista un
//! evento para esta consulta, FR-073). Devuelve **solo** lo que la
//! recuperación necesita: el `sub`, el estado y si la cuenta puede
//! recuperarse (solo la `activa`, FR-059). Nunca devuelve el correo, el hash,
//! el perfil ni los factores.
//!
//! # Qué «existe»
//!
//! Un correo desconocido o mal formado, una cuenta `pendiente` (BR-003: aún
//! no es una cuenta usable, FR-037) y una `borrada` (ya sin correo ni
//! credenciales, FR-034) responden igual: `None`. La desactivada y la `en
//! borrado` se devuelven con su estado y `can_recover = false`, para que
//! `authentication` decida qué hacer (FR-038 pide «`sub` y estado, si
//! existe»). La SPEC no dice si una `pendiente` «existe» para FR-038: se
//! trató como inexistente igual que en `VerifyCredentials` y `QueryAccount`
//! (duda anotada).

use std::sync::Arc;

use super::ports::UnitOfWork;
use crate::identity_and_accounts::domain::{AccountId, AccountState, Email};
use crate::shared_kernel::DomainError;

/// Lo que la recuperación necesita de una cuenta existente (FR-038).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecoveryAccount {
	pub sub: AccountId,
	pub state: AccountState,
	/// ¿Se le puede enviar un código y guardar una contraseña nueva? Solo la
	/// cuenta `activa` (FR-059).
	pub can_recover: bool,
}

#[derive(Clone)]
pub struct FindAccountByEmail {
	unit_of_work: Arc<dyn UnitOfWork>,
}

impl FindAccountByEmail {
	pub fn new(unit_of_work: Arc<dyn UnitOfWork>) -> Self {
		Self { unit_of_work }
	}

	/// `None` si el correo no tiene una cuenta usable (ver el módulo). Un fallo
	/// del almacenamiento es `Err`, nunca `None`: no se contesta «no existe»
	/// cuando no se pudo mirar.
	pub async fn execute(&self, email: &str) -> Result<Option<RecoveryAccount>, DomainError> {
		let Ok(email) = Email::parse(email) else {
			return Ok(None);
		};
		let mut tx = self.unit_of_work.begin().await?;
		let found = tx.accounts().find_by_email(&email).await?;
		drop(tx);
		Ok(found
			.filter(|account| account.state().is_visible_to_authorization())
			.map(|account| RecoveryAccount {
				sub: account.id().clone(),
				state: account.state(),
				can_recover: account.state().can_recover_password(),
			}))
	}
}
