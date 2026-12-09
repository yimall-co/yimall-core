//! Eventos de auditoría que se publican además en el *outbox* (FR-042,
//! BR-016, ADR-004): revocación de una clave, fallo de rotación y
//! deshabilitación por límite. Ningún otro evento de auditoría se publica.
//!
//! La auditoría local sigue siendo la fuente de verdad: el evento del
//! *outbox* se inserta en la **misma transacción** que ella y que el cambio
//! del agregado.

use serde_json::{Value, json};

use super::ports::Transaction;
use crate::key_management::domain::{AuditEvent, AuditEventType};
use crate::outbox::NewOutboxMessage;
use crate::shared_kernel::DomainError;

/// Versión del contrato de los eventos publicados (ADR-004: dentro de una
/// versión solo se permiten cambios aditivos).
pub const KEY_EVENT_SCHEMA_VERSION: u16 = 1;
/// Tipo de agregado de los eventos de clave; su identificador es el `kid`.
pub const KEY_AGGREGATE_TYPE: &str = "key";

/// ¿Se publica este tipo de evento de auditoría (FR-042)?
pub fn is_published(event_type: AuditEventType) -> bool {
	matches!(
		event_type,
		AuditEventType::Revocation | AuditEventType::RotationFailure | AuditEventType::LimitDisable
	)
}

/// El evento del *outbox* de un evento de auditoría, o `None` si no se
/// publica. Carga: tipo, `kid`, `alg`, instante (segundos Unix) y actor
/// (FR-037); nunca material privado.
pub fn outbox_message(event: &AuditEvent) -> Option<NewOutboxMessage> {
	if !is_published(event.event_type()) {
		return None;
	}
	let actor: Value = match event.actor().administrator_id() {
		Some(id) => json!({"kind": event.actor().kind(), "administrator_id": id.as_str()}),
		None => json!({"kind": event.actor().kind()}),
	};
	Some(NewOutboxMessage {
		schema_version: KEY_EVENT_SCHEMA_VERSION,
		event_type: event.event_type().as_str().to_owned(),
		aggregate_type: KEY_AGGREGATE_TYPE.to_owned(),
		aggregate_id: event.kid().as_str().to_owned(),
		payload: json!({
			"event_type": event.event_type().as_str(),
			"kid": event.kid().as_str(),
			"alg": event.algorithm().as_str(),
			"occurred_at": event.occurred_at().epoch_secs(),
			"actor": actor,
		}),
		occurred_at: event.occurred_at(),
	})
}

/// Guarda el evento en la auditoría local y, si FR-042 manda publicarlo, en
/// el *outbox*, todo dentro de la transacción recibida.
pub(super) async fn record_audit(
	tx: &mut dyn Transaction,
	event: AuditEvent,
) -> Result<(), DomainError> {
	let message = outbox_message(&event);
	tx.audit().append(event).await?;
	if let Some(message) = message {
		tx.outbox().enqueue(message).await?;
	}
	Ok(())
}

#[cfg(test)]
mod tests {
	use std::sync::Arc;

	use super::*;
	use crate::key_management::application::test_support::{Env, ScriptedAdmin, StatusSeed};
	use crate::key_management::application::{RevokeKey, RotateAlgorithm, RotationScheduler};
	use crate::key_management::domain::{Actor, AdministratorId, Algorithm, Kid};
	use crate::outbox::{OutboxStore, PendingMessage};
	use crate::shared_kernel::Timestamp;

	const DAY: i64 = 86_400;
	const T0: i64 = 1_800_000_000;

	fn scheduler(env: &Env) -> RotationScheduler {
		RotationScheduler::new(
			Arc::new(env.store.clone()),
			Arc::new(env.store.clone()),
			env.generator.clone(),
			env.custody.clone(),
			env.clock.clone(),
		)
	}

	fn at(env: &Env, secs: i64) {
		env.clock.set(Timestamp::from_epoch_secs(T0 + secs));
	}

	async fn outbox(env: &Env) -> Vec<PendingMessage> {
		env.store.outbox().pending().await.unwrap()
	}

	fn types(messages: &[PendingMessage]) -> Vec<&str> {
		messages
			.iter()
			.map(|m| m.message.event_type.as_str())
			.collect()
	}

	// FR-042: solo revocación, fallo de rotación y límite se publican
	#[test]
	fn only_the_three_fr042_types_are_published() {
		let published: Vec<AuditEventType> = AuditEventType::ALL
			.into_iter()
			.filter(|t| is_published(*t))
			.collect();
		assert_eq!(
			published,
			[
				AuditEventType::Revocation,
				AuditEventType::RotationFailure,
				AuditEventType::LimitDisable
			]
		);
	}

	// FR-037 / FR-042: la carga lleva tipo, kid, alg, fecha y actor, y la versión
	#[test]
	fn the_payload_carries_type_kid_alg_date_actor_and_version() {
		let kid = Kid::parse(&"A".repeat(43)).unwrap();
		let admin = Actor::Administrator(AdministratorId::parse("admin-1").unwrap());
		let event = AuditEvent::new(
			AuditEventType::Revocation,
			kid.clone(),
			Algorithm::Es256,
			Timestamp::from_epoch_secs(42),
			admin,
		);
		let message = outbox_message(&event).unwrap();
		assert_eq!(message.schema_version, 1);
		assert_eq!(message.event_type, "key_revoked");
		assert_eq!(message.aggregate_type, "key");
		assert_eq!(message.aggregate_id, kid.as_str());
		assert_eq!(
			message.payload,
			json!({
				"event_type": "key_revoked",
				"kid": kid.as_str(),
				"alg": "ES256",
				"occurred_at": 42,
				"actor": {"kind": "administrator", "administrator_id": "admin-1"},
			})
		);
		let scheduler = AuditEvent::new(
			AuditEventType::LimitDisable,
			kid,
			Algorithm::Rs256,
			Timestamp::from_epoch_secs(7),
			Actor::RotationScheduler,
		);
		assert_eq!(
			outbox_message(&scheduler).unwrap().payload["actor"],
			json!({"kind": "rotation_scheduler"})
		);
		let generated = AuditEvent::new(
			AuditEventType::Generation,
			Kid::parse(&"B".repeat(43)).unwrap(),
			Algorithm::Rs256,
			Timestamp::from_epoch_secs(7),
			Actor::RotationScheduler,
		);
		assert!(outbox_message(&generated).is_none());
	}

	// FR-042: la revocación publica key_revoked y nada más (el descarte y la
	// generación de la reposición no se publican)
	#[tokio::test]
	async fn fr042_a_revocation_enqueues_only_the_revocation() {
		let env = Env::new();
		let (active, ..) = env.seed_real(Algorithm::Rs256, StatusSeed::Active).await;
		env.seed_real(Algorithm::Rs256, StatusSeed::Next).await;
		let revoke = RevokeKey::new(
			ScriptedAdmin::allowing(),
			Arc::new(env.store.clone()),
			Arc::new(env.store.clone()),
			env.generator.clone(),
			env.custody.clone(),
			env.clock.clone(),
		);
		revoke.handle(None, active.as_str()).await.unwrap();
		let queued = outbox(&env).await;
		assert_eq!(types(&queued), ["key_revoked"]);
		assert_eq!(queued[0].message.aggregate_id, active.as_str());
		assert_eq!(queued[0].message.payload["alg"], "RS256");
	}

	// FR-042: la rotación manual (generación) no publica nada
	#[tokio::test]
	async fn fr042_a_manual_rotation_and_a_bootstrap_publish_nothing() {
		let env = Env::new();
		env.seed_real(Algorithm::Es256, StatusSeed::Active).await;
		let rotate = RotateAlgorithm::new(
			ScriptedAdmin::allowing(),
			Arc::new(env.store.clone()),
			Arc::new(env.store.clone()),
			env.generator.clone(),
			env.custody.clone(),
			env.clock.clone(),
		);
		rotate.handle(None, "ES256").await.unwrap();
		scheduler(&env).tick().await;
		assert!(outbox(&env).await.is_empty());
	}

	// FR-042 / BR-016: el fallo de rotación se publica en la misma transacción
	#[tokio::test]
	async fn fr042_a_rotation_failure_is_enqueued_with_its_audit() {
		let env = Env::new();
		let (active, ..) = env.seed_real(Algorithm::Es256, StatusSeed::Active).await;
		env.generator.fail_on(Algorithm::Es256);
		at(&env, 89 * DAY);
		scheduler(&env).tick().await;
		let queued = outbox(&env).await;
		assert_eq!(types(&queued), ["rotation_failed"]);
		assert_eq!(queued[0].message.aggregate_id, active.as_str());
		assert_eq!(queued[0].message.occurred_at.epoch_secs(), T0 + 89 * DAY);
		assert_eq!(
			env.inventory()
				.audit_events()
				.await
				.unwrap()
				.iter()
				.filter(|e| e.event_type() == AuditEventType::RotationFailure)
				.count(),
			1
		);
	}

	// FR-042: la deshabilitación por límite se publica (y los fallos previos)
	#[tokio::test]
	async fn fr042_the_limit_disable_is_enqueued() {
		let env = Env::new();
		let (active, ..) = env.seed_real(Algorithm::Es256, StatusSeed::Active).await;
		env.generator.fail_on(Algorithm::Es256);
		at(&env, 97 * DAY);
		scheduler(&env).tick().await;
		let queued = outbox(&env).await;
		assert!(types(&queued).contains(&"disabled_by_limit"));
		let limit = queued
			.iter()
			.find(|m| m.message.event_type == "disabled_by_limit")
			.unwrap();
		assert_eq!(limit.message.aggregate_id, active.as_str());
		// cada evento tiene un identificador único
		let mut ids: Vec<_> = queued.iter().map(|m| m.message.event_id.clone()).collect();
		ids.sort();
		ids.dedup();
		assert_eq!(ids.len(), queued.len());
	}

	// BR-016: si la transacción no se confirma, tampoco queda el evento
	#[tokio::test]
	async fn br016_a_failed_commit_leaves_no_outbox_event() {
		let env = Env::new();
		let (active, ..) = env.seed_real(Algorithm::Rs256, StatusSeed::Active).await;
		let revoke = RevokeKey::new(
			ScriptedAdmin::allowing(),
			Arc::new(env.store.clone()),
			Arc::new(env.store.clone()),
			env.generator.clone(),
			env.custody.clone(),
			env.clock.clone(),
		);
		env.store.fail_next_commit();
		assert!(revoke.handle(None, active.as_str()).await.is_err());
		assert!(outbox(&env).await.is_empty());
	}
}
