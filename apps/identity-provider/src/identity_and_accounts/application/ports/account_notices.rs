//! Puerto de los avisos de baja a otro contexto (US-014, FR-049, BR-019).

use async_trait::async_trait;

use crate::identity_and_accounts::domain::AccountId;
use crate::outbox::EventId;
use crate::shared_kernel::{DomainError, Timestamp};

/// El estado que alcanzó la cuenta al darse de baja.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RemovedState {
	Deactivated,
	PendingDeletion,
	Deleted,
}

/// `authentication`, que cierra las sesiones de la cuenta cuando su dueño
/// cambia la contraseña (FR-028, BR-013).
#[async_trait]
pub trait PasswordChangeNotices: Send + Sync {
	/// `at` es cuándo cambió: un aviso repetido o tardío no cierra lo que se
	/// abrió después con la contraseña nueva. `Ok(())` lo confirma; con un error
	/// se reintenta.
	async fn password_changed(&self, sub: &AccountId, at: Timestamp) -> Result<(), DomainError>;
}

/// Un contexto que debe saber cada baja. Puede recibir el mismo aviso más de
/// una vez: `event` lo identifica.
#[async_trait]
pub trait AccountNotices: Send + Sync {
	/// `Ok(())` confirma el aviso; con un error se reintenta (FR-050).
	async fn account_removed(
		&self,
		event: &EventId,
		sub: &AccountId,
		state: RemovedState,
	) -> Result<(), DomainError>;
}
