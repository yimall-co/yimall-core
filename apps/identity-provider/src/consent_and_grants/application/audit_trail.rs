//! Records an audit event in the open transaction and, when
//! `audit-and-security` needs it, its outbox message (FR-048, FR-054).

use serde_json::{Map, Value, json};

use super::ports::Transaction;
use crate::consent_and_grants::domain::{Actor, AuditEvent, AuditEventData, Grant, RequestContext};
use crate::outbox::NewOutboxMessage;
use crate::shared_kernel::DomainError;

/// Local audit and publication commit together with the fact.
pub async fn record(tx: &mut dyn Transaction, event: &AuditEvent) -> Result<(), DomainError> {
	tx.audit().append(event).await?;
	if let Some(message) = outbox_message(event) {
		tx.outbox().enqueue(message).await?;
	}
	Ok(())
}

/// Records what happened to a grant.
pub(super) async fn record_changes(
	tx: &mut dyn Transaction,
	grant: &mut Grant,
	actor: &Actor,
	context: &RequestContext,
) -> Result<(), DomainError> {
	for event in grant.pull_events() {
		record(tx, &AuditEvent::of_grant(event, actor.clone(), context)).await?;
	}
	Ok(())
}

/// The published form of an event, or `None` if it stays local (BR-017).
/// `sub`, `client_id` and `ip` are the keys `audit-and-security` reads.
pub fn outbox_message(event: &AuditEvent) -> Option<NewOutboxMessage> {
	let AuditEventData {
		kind,
		sub: Some(sub),
		client_id: Some(client_id),
		permissions,
		cause,
		context,
		occurred_at,
		..
	} = event.data()
	else {
		return None;
	};
	if !kind.is_published() {
		return None;
	}
	let mut payload = Map::from_iter([
		("sub".to_owned(), json!(sub.as_str())),
		("client_id".to_owned(), json!(client_id.as_str())),
		(
			"scopes".to_owned(),
			permissions.scopes().iter().map(|s| s.as_str()).collect(),
		),
		(
			"claims".to_owned(),
			permissions.claims().iter().map(|c| c.as_str()).collect(),
		),
	]);
	if let Some(cause) = cause {
		payload.insert("cause".to_owned(), json!(cause.as_str()));
	}
	if let Some(ip) = context.ip {
		payload.insert("ip".to_owned(), json!(ip.to_canonical().to_string()));
	}
	Some(NewOutboxMessage {
		schema_version: 1,
		event_type: kind.as_str().to_owned(),
		// Order is kept per grant, so a client that cannot be notified does
		// not hold back the others.
		aggregate_type: "grant".to_owned(),
		aggregate_id: format!("{}:{}", sub.as_str(), client_id.as_str()),
		payload: Value::Object(payload),
		occurred_at: *occurred_at,
	})
}
