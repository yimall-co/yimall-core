//! Records an audit event in the open transaction and, when `audit-and-security`
//! needs it, its outbox message (FR-138 to FR-140, ADR-004).

use serde_json::{Map, Value, json};

use super::ports::{Transaction, UnitOfWork};
use crate::authorization::domain::{
	AttemptKey, AuditContext, AuditEvent, AuditFact, RejectionReason, RevocationCause,
};
use crate::outbox::NewOutboxMessage;
use crate::shared_kernel::{DomainError, Timestamp};

/// Local audit and publication commit together with the fact.
pub async fn record(tx: &mut dyn Transaction, event: &AuditEvent) -> Result<(), DomainError> {
	tx.audit().append(event).await?;
	if let Some(message) = outbox_message(event) {
		tx.outbox().enqueue(message).await?;
	}
	Ok(())
}

/// A security rejection (FR-117): local audit and outbox and, with `count`,
/// one failure of the pair, all in one transaction.
pub async fn record_rejection(
	uow: &dyn UnitOfWork,
	reason: RejectionReason,
	client_id: Option<&str>,
	now: Timestamp,
	context: &AuditContext,
	count: Option<&AttemptKey>,
) -> Result<(), DomainError> {
	let mut tx = uow.begin().await?;
	if let Some(key) = count {
		add_failure(tx.as_mut(), key, now).await?;
	}
	// The received text is anyone's: only one a `client_id` could be is kept.
	let fact = AuditFact::Rejected {
		reason,
		client_id: client_id.filter(|id| acceptable(id)).map(str::to_owned),
	};
	record(tx.as_mut(), &AuditEvent::new(fact, now, context)).await?;
	tx.commit().await
}

/// One `invalid_client` or `invalid_grant` answer of the pair (FR-109).
pub(super) async fn count_failure(
	uow: &dyn UnitOfWork,
	key: &AttemptKey,
	now: Timestamp,
) -> Result<(), DomainError> {
	let mut tx = uow.begin().await?;
	add_failure(tx.as_mut(), key, now).await?;
	tx.commit().await
}

async fn add_failure(
	tx: &mut dyn Transaction,
	key: &AttemptKey,
	now: Timestamp,
) -> Result<(), DomainError> {
	let mut attempts = tx.token_attempts().find_for_update(key).await?;
	attempts.record_failure(now);
	tx.token_attempts().save(&attempts).await
}

/// A `client_id` that `audit-and-security` accepts.
fn acceptable(id: &str) -> bool {
	!id.is_empty() && id.len() <= 128 && id.bytes().all(|b| b.is_ascii_graphic())
}

/// The published form of an event, or `None` if it stays local. The payload
/// keys are the ones `audit-and-security` reads: `sub`, `client_id`,
/// `client_ids`, `account_state`, `ip`, `correlation_id`.
pub fn outbox_message(event: &AuditEvent) -> Option<NewOutboxMessage> {
	if !event.is_published() {
		return None;
	}
	let mut payload = Map::new();
	let (aggregate_type, aggregate_id) = match event.fact() {
		AuditFact::Revoked { cause, sub, tokens } => {
			let mut clients: Vec<&str> = Vec::new();
			for token in tokens {
				if !clients.contains(&token.client_id.as_str()) {
					clients.push(token.client_id.as_str());
				}
			}
			if let [only] = clients[..] {
				payload.insert("client_id".into(), json!(only));
			}
			payload.insert("client_ids".into(), json!(clients));
			payload.insert(
				"tokens".into(),
				tokens
					.iter()
					.map(|t| json!({"type": t.kind.as_str(), "id": t.identifier}))
					.collect(),
			);
			if let RevocationCause::AccountDeactivation(Some(state)) = cause {
				payload.insert("account_state".into(), json!(state.as_str()));
			}
			match sub {
				Some(sub) => {
					payload.insert("sub".into(), json!(sub.as_str()));
					("subject", sub.as_str().to_owned())
				}
				None => ("client", clients.first().copied().unwrap_or("").to_owned()),
			}
		}
		AuditFact::Rejected { client_id, .. } => {
			// Only a text `audit-and-security` accepts, or the event would be
			// set aside as unprocessable.
			let clean = client_id.as_deref().filter(|id| acceptable(id));
			if let Some(id) = clean {
				payload.insert("client_id".into(), json!(id));
			}
			("client", clean.unwrap_or("unknown").to_owned())
		}
		AuditFact::Issued(_)
		| AuditFact::CodeIssued { .. }
		| AuditFact::AdministratorOperation { .. } => return None,
	};
	let context = event.context();
	if let Some(ip) = context.ip {
		payload.insert("ip".into(), json!(ip.to_canonical().to_string()));
	}
	if let Some(correlation) = &context.correlation_id {
		payload.insert("correlation_id".into(), json!(correlation));
	}
	Some(NewOutboxMessage {
		schema_version: 1,
		event_type: event.event_type(),
		aggregate_type: aggregate_type.to_owned(),
		aggregate_id,
		payload: Value::Object(payload),
		occurred_at: event.occurred_at(),
	})
}
