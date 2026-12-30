//! Eventos de `client-registry` en su *outbox* (US-024: FR-102, FR-103,
//! BR-023; ADR-004).

mod common;

use common::{Fixture, native_body, web_body};
use identity_provider::outbox::{OutboxMessage, OutboxStore};
use serde_json::json;

/// Los eventos encolados, en orden.
async fn queued(fx: &Fixture) -> Vec<OutboxMessage> {
	fx.store
		.outbox()
		.pending()
		.await
		.expect("outbox")
		.into_iter()
		.map(|pending| pending.message)
		.collect()
}

fn types(messages: &[OutboxMessage]) -> Vec<&str> {
	messages.iter().map(|m| m.event_type.as_str()).collect()
}

// FR-102, BR-023: cada operación de la lista publica su evento, con la carga y
// el agregado del cliente, y un identificador único
#[tokio::test]
async fn fr102_each_lifecycle_operation_publishes_its_event() {
	let fx = Fixture::new();
	let (id, _) = fx.registered_client(&web_body()).await;
	fx.suspend(&id).await;
	fx.reactivate(&id).await;
	fx.promote(&id).await;
	fx.demote(&id).await;
	fx.rotate(&id).await;
	fx.revoke(&id).await;

	let messages = queued(&fx).await;
	assert_eq!(
		types(&messages),
		[
			"client_suspended",
			"client_reactivated",
			"client_promoted",
			"client_demoted",
			"client_secret_rotated",
			"client_revoked",
		]
	);
	for message in &messages {
		assert_eq!(message.schema_version, 1);
		assert_eq!(message.aggregate_type, "client");
		assert_eq!(message.aggregate_id, id);
		assert_eq!(message.payload["event_type"], message.event_type.as_str());
		assert_eq!(message.payload["client_id"], id.as_str());
		assert_eq!(
			message.payload["occurred_at"],
			message.occurred_at.epoch_secs()
		);
		assert_eq!(message.payload["actor"], json!({"kind": "administrator"}));
	}
	assert_eq!(messages[2].payload["trust_level"], "first_party");
	assert_eq!(messages[3].payload["trust_level"], "third_party");
	let mut ids: Vec<_> = messages.iter().map(|m| m.event_id.as_str()).collect();
	ids.sort_unstable();
	ids.dedup();
	assert_eq!(ids.len(), messages.len());
}

// FR-103, BR-023: la eliminación por el propio cliente es una eliminación, no
// una revocación
#[tokio::test]
async fn fr103_a_self_deletion_is_published_as_a_deletion() {
	let fx = Fixture::new();
	let (id, rat) = fx.registered_client(&web_body()).await;
	fx.remove(&id, Some(&rat)).await.expect("se elimina");
	let messages = queued(&fx).await;
	assert_eq!(types(&messages), ["client_deleted"]);
	assert_eq!(
		messages[0].payload["actor"],
		json!({"kind": "client", "client_id": id})
	);
}

// BR-023: ningún otro evento de auditoría se publica
#[tokio::test]
async fn br023_no_other_audit_event_is_published() {
	let fx = Fixture::new();
	fx.admin.issue_token("iat-1").await;
	fx.admin.revoke_token("iat-1").await;
	let (id, rat) = fx.registered_client(&native_body()).await;
	fx.put(&id, Some(&rat), &native_body())
		.await
		.expect("se actualiza");
	assert!(fx.audit().await.len() >= 4);
	assert!(queued(&fx).await.is_empty());
}

// FR-102, ADR-004: misma transacción que la auditoría; si no se confirma, no
// queda ni una ni otro
#[tokio::test]
async fn fr102_a_failed_commit_leaves_neither_the_audit_nor_the_event() {
	let fx = Fixture::new();
	let (id, _) = fx.registered_client(&web_body()).await;
	let audited = fx.audit().await.len();
	fx.store.fail_next_commit();
	let command = common::AdminUseCases::command(Some(common::ADMIN_AUTH), &id);
	assert!(fx.admin.suspend_client.handle(command).await.is_err());
	assert_eq!(fx.audit().await.len(), audited);
	assert!(queued(&fx).await.is_empty());
}
