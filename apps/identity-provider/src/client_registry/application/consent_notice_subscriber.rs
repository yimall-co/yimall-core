//! Avisos a `consent-and-grants` desde el *outbox* del contexto (US-023).
//!
//! El relay reintenta un aviso sin confirmar a 1 segundo y duplica el
//! intervalo hasta 5 minutos, sin límite de intentos (FR-099). Mientras tanto
//! retiene los eventos posteriores del mismo cliente para **todos** los
//! suscriptores, también los de `audit-and-security` (ADR-004: orden por
//! agregado).

use std::sync::Arc;

use async_trait::async_trait;
use serde_json::Value;

use super::ports::ConsentNotices;
use crate::client_registry::domain::{AuditEventType, ClientId, TrustLevel};
use crate::outbox::{OutboxMessage, OutboxSubscriber, SubscriberError, SubscriberRegistry};

const NAME: &str = "client-registry.consent-notices";

/// Los eventos que avisan: revocación, eliminación y cambios de nivel.
const NOTIFIED: [AuditEventType; 4] = [
	AuditEventType::ClientRevoked,
	AuditEventType::ClientDeleted,
	AuditEventType::ClientPromoted,
	AuditEventType::ClientDemoted,
];

pub struct ConsentNoticeSubscriber {
	consent: Arc<dyn ConsentNotices>,
}

impl ConsentNoticeSubscriber {
	pub fn new(consent: Arc<dyn ConsentNotices>) -> Self {
		Self { consent }
	}

	/// Lo registra para cada tipo de evento que avisa.
	pub fn register(
		consent: Arc<dyn ConsentNotices>,
		registry: SubscriberRegistry,
	) -> SubscriberRegistry {
		let subscriber: Arc<dyn OutboxSubscriber> = Arc::new(Self::new(consent));
		NOTIFIED.into_iter().fold(registry, |registry, kind| {
			registry.subscribe(kind.as_str(), subscriber.clone())
		})
	}
}

#[async_trait]
impl OutboxSubscriber for ConsentNoticeSubscriber {
	fn name(&self) -> &str {
		NAME
	}

	async fn handle(&self, message: &OutboxMessage) -> Result<(), SubscriberError> {
		let Some(kind) = NOTIFIED
			.into_iter()
			.find(|kind| kind.as_str() == message.event_type)
		else {
			return Ok(());
		};
		// Ni el valor ni la carga van al motivo.
		let client = text(&message.payload, "client_id")
			.and_then(|raw| ClientId::parse(raw).ok())
			.ok_or_else(|| permanent("aviso sin client_id válido"))?;
		let event = &message.event_id;
		let confirmed = match kind {
			AuditEventType::ClientPromoted | AuditEventType::ClientDemoted => {
				let level = text(&message.payload, "trust_level")
					.and_then(|raw| TrustLevel::parse(raw).ok())
					.ok_or_else(|| permanent("aviso sin nivel de confianza válido"))?;
				self.consent
					.trust_level_changed(event, &client, level)
					.await
			}
			_ => self.consent.client_revoked(event, &client).await,
		};
		confirmed.map_err(|_| {
			SubscriberError::Transient("consent-and-grants no confirmó el aviso".to_owned())
		})
	}
}

fn text<'a>(payload: &'a Value, key: &str) -> Option<&'a str> {
	payload.get(key).and_then(Value::as_str)
}

fn permanent(reason: &str) -> SubscriberError {
	SubscriberError::Permanent(reason.to_owned())
}
