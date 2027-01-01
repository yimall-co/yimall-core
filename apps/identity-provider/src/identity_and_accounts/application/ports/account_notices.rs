//! Puerto de los avisos de baja a otro contexto (US-014, FR-049, BR-019).

use async_trait::async_trait;

use crate::identity_and_accounts::domain::AccountId;
use crate::outbox::EventId;
use crate::shared_kernel::DomainError;

/// El estado que alcanzó la cuenta al darse de baja.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RemovedState {
	Deactivated,
	PendingDeletion,
	Deleted,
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
