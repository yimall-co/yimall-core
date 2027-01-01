//! Avisos de baja a los demás contextos desde el *outbox* (US-014, FR-049,
//! FR-050, BR-019).
//!
//! Hay un suscriptor por contexto, así que el relay reintenta solo a quien no
//! confirmó: a 1 segundo y duplicando hasta 5 minutos, sin límite de intentos.
//! Mientras tanto retiene los eventos posteriores de **esa** cuenta (ADR-004:
//! orden por agregado): una reactivación nunca adelanta a la baja.

use std::sync::Arc;

use async_trait::async_trait;

use super::ports::{AccountNotices, PasswordChangeNotices, RemovedState};
use crate::identity_and_accounts::domain::{AccountId, AuditKind};
use crate::outbox::{OutboxMessage, OutboxSubscriber, SubscriberError, SubscriberRegistry};

/// Las bajas y el estado que alcanzó la cuenta.
const REMOVALS: [(AuditKind, RemovedState); 3] = [
	(AuditKind::AccountDeactivated, RemovedState::Deactivated),
	(
		AuditKind::AccountDeletionRequested,
		RemovedState::PendingDeletion,
	),
	(AuditKind::AccountDeleted, RemovedState::Deleted),
];

pub struct AccountNoticeSubscriber {
	name: &'static str,
	receiver: Arc<dyn AccountNotices>,
}

impl AccountNoticeSubscriber {
	/// Registra a `receiver` para cada baja. `name` identifica sus
	/// confirmaciones en el *outbox*: debe ser estable y único. El relay avisa
	/// en el orden de registro.
	pub fn register(
		name: &'static str,
		receiver: Arc<dyn AccountNotices>,
		registry: SubscriberRegistry,
	) -> SubscriberRegistry {
		let subscriber: Arc<dyn OutboxSubscriber> = Arc::new(Self { name, receiver });
		REMOVALS.into_iter().fold(registry, |registry, (kind, _)| {
			registry.subscribe(kind.as_str(), subscriber.clone())
		})
	}
}

#[async_trait]
impl OutboxSubscriber for AccountNoticeSubscriber {
	fn name(&self) -> &str {
		self.name
	}

	async fn handle(&self, message: &OutboxMessage) -> Result<(), SubscriberError> {
		let Some((_, state)) = REMOVALS
			.into_iter()
			.find(|(kind, _)| kind.as_str() == message.event_type)
		else {
			return Ok(());
		};
		// El agregado de los eventos de este contexto es la cuenta.
		let sub = AccountId::restore(&message.aggregate_id)
			.map_err(|_| SubscriberError::Permanent("aviso sin sub válido".to_owned()))?;
		self.receiver
			.account_removed(&message.event_id, &sub, state)
			.await
			.map_err(|_| SubscriberError::Transient(format!("{} no confirmó", self.name)))
	}
}

/// Pide cerrar las sesiones de la cuenta tras un cambio de contraseña (FR-028).
pub struct PasswordChangeSubscriber {
	receiver: Arc<dyn PasswordChangeNotices>,
}

impl PasswordChangeSubscriber {
	pub fn register(
		receiver: Arc<dyn PasswordChangeNotices>,
		registry: SubscriberRegistry,
	) -> SubscriberRegistry {
		registry.subscribe(
			AuditKind::PasswordChanged.as_str(),
			Arc::new(Self { receiver }),
		)
	}
}

#[async_trait]
impl OutboxSubscriber for PasswordChangeSubscriber {
	fn name(&self) -> &str {
		"identity-and-accounts.password-change-notices"
	}

	async fn handle(&self, message: &OutboxMessage) -> Result<(), SubscriberError> {
		let sub = AccountId::restore(&message.aggregate_id)
			.map_err(|_| SubscriberError::Permanent("aviso sin sub válido".to_owned()))?;
		self.receiver
			.password_changed(&sub, message.occurred_at)
			.await
			.map_err(|_| SubscriberError::Transient("authentication no confirmó".to_owned()))
	}
}
