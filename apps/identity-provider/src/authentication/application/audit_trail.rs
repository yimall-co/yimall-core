//! Recording of a fact in the local audit trail and in the outbox (US-013,
//! US-020: FR-085, FR-086, FR-106, BR-034, ADR-004).
//!
//! Both are written in the **same transaction** as the fact: either the fact,
//! its audit row and its outbox message are saved, or none is. The local trail
//! is the source of truth; the outbox message carries the same source event
//! identifier (UUID v4 assigned by the outbox writer), which the subscribers
//! use to discard duplicates.
//!
//! # Payload of the published event
//!
//! Top-level JSON object (provisional contract with `audit-and-security`,
//! which reads `sub`, `client_id` and `ip` and keeps the rest as it comes):
//! `event_type`, `occurred_at` (Unix seconds) and, when known, `sub`,
//! `client_id`, `sid`, `cause`, `ip` and `user_agent`. Never a password, code,
//! secret, hash, token or cookie value (NFR-007).
//!
//! # Aggregate of the outbox
//!
//! The delivery order is per aggregate: `("account", sub)` when the `sub` is
//! known, otherwise `("source", ip)` and, without IP, `("source", "unknown")`.

use std::sync::Arc;

use serde_json::{Map, Value};

use super::ports::{SecurityNotice, Transaction, UnitOfWork};
use crate::authentication::domain::{
	AuditKind, AuthnAuditEvent, CloseCause, RequestContext, Session, Subject,
};
use crate::outbox::NewOutboxMessage;
use crate::shared_kernel::{DomainError, Timestamp};

/// Version of the contract of the published events (ADR-004: inside a
/// version only additive changes).
pub const AUTHN_EVENT_SCHEMA_VERSION: u16 = 1;
/// Aggregate type of the events of a known account; its id is the `sub`.
pub const ACCOUNT_AGGREGATE_TYPE: &str = "account";
/// Aggregate type of the events without `sub`; its id is the IP.
pub const SOURCE_AGGREGATE_TYPE: &str = "source";

/// The outbox message of an audit event, or `None` if it is not published.
pub fn outbox_message(event: &AuthnAuditEvent) -> Option<NewOutboxMessage> {
	if !event.kind().is_published() {
		return None;
	}
	let mut payload = Map::new();
	payload.insert("event_type".into(), event.kind().as_str().into());
	payload.insert(
		"occurred_at".into(),
		event.occurred_at().epoch_secs().into(),
	);
	if let Some(sub) = event.subject() {
		payload.insert("sub".into(), sub.as_str().into());
	}
	if let Some(client_id) = event.client_id() {
		payload.insert("client_id".into(), client_id.into());
	}
	if let Some(sid) = event.sid() {
		payload.insert("sid".into(), sid.as_str().into());
	}
	if let Some(cause) = event.cause() {
		payload.insert("cause".into(), cause.into());
	}
	if let Some(ip) = event.ip() {
		payload.insert("ip".into(), ip.to_string().into());
	}
	if let Some(user_agent) = event.user_agent() {
		payload.insert("user_agent".into(), user_agent.as_str().into());
	}
	let (aggregate_type, aggregate_id) = match (event.subject(), event.ip()) {
		(Some(sub), _) => (ACCOUNT_AGGREGATE_TYPE, sub.as_str().to_owned()),
		(None, Some(ip)) => (SOURCE_AGGREGATE_TYPE, ip.to_string()),
		(None, None) => (SOURCE_AGGREGATE_TYPE, "unknown".to_owned()),
	};
	Some(NewOutboxMessage {
		schema_version: AUTHN_EVENT_SCHEMA_VERSION,
		event_type: event.kind().as_str().to_owned(),
		aggregate_type: aggregate_type.to_owned(),
		aggregate_id,
		payload: Value::Object(payload),
		occurred_at: event.occurred_at(),
	})
}

/// Writes the event in the outbox (if it is published) and in the local trail,
/// inside `tx`, without committing.
pub(super) async fn record(
	tx: &mut dyn Transaction,
	event: AuthnAuditEvent,
) -> Result<(), DomainError> {
	let event = match outbox_message(&event) {
		Some(message) => {
			let id = tx.outbox().enqueue(message).await?;
			event.with_source_event_id(id.as_str())
		}
		None => event,
	};
	tx.audit().append(&event).await
}

/// Records a fact that has no transaction of its own (a refusal, a read, a
/// notice): opens a minimal transaction, writes and commits.
pub(super) async fn record_alone(
	unit_of_work: &Arc<dyn UnitOfWork>,
	event: AuthnAuditEvent,
) -> Result<(), DomainError> {
	let mut tx = unit_of_work.begin().await?;
	record(tx.as_mut(), event).await?;
	tx.commit().await
}

/// Like [`record_alone`] but **without propagating the failure**: the audit of
/// a notice failure does not undo a result already decided (FR-076). It leaves
/// a line without data in the operation log.
pub(super) async fn record_best_effort(unit_of_work: &Arc<dyn UnitOfWork>, event: AuthnAuditEvent) {
	if record_alone(unit_of_work, event).await.is_err() {
		eprintln!("authentication: a fact could not be audited");
	}
}

/// A session was closed with `cause` (FR-085): it belongs to the account of
/// the session; IP and user agent are those of the request that closed it.
pub(super) fn closing_event(
	session: &Session,
	cause: CloseCause,
	context: &RequestContext,
	now: Timestamp,
) -> AuthnAuditEvent {
	AuthnAuditEvent::new(AuditKind::SessionClosed, context, now)
		.with_subject(session.sub())
		.with_session(session.sid())
		.with_cause(cause.as_str())
}

/// An authentication with credentials completed in `session` (FR-085).
pub(super) fn login_event(
	session: &Session,
	client_id: Option<&str>,
	context: &RequestContext,
	now: Timestamp,
) -> AuthnAuditEvent {
	AuthnAuditEvent::new(AuditKind::LoginSucceeded, context, now)
		.with_subject(session.sub())
		.with_session(session.sid())
		.with_client(client_id)
}

/// A refused credential or factor of `sub`, if known (FR-085): `cause` is the
/// step it was presented in.
pub(super) fn fact_event(
	kind: AuditKind,
	sub: Option<&Subject>,
	client_id: Option<&str>,
	cause: Option<&str>,
	context: &RequestContext,
	now: Timestamp,
) -> AuthnAuditEvent {
	let mut event = AuthnAuditEvent::new(kind, context, now).with_client(client_id);
	if let Some(sub) = sub {
		event = event.with_subject(sub);
	}
	if let Some(cause) = cause {
		event = event.with_cause(cause);
	}
	event
}

/// Literal of a notice, for the `cause` of its failure event.
pub(super) fn notice_literal(notice: SecurityNotice) -> &'static str {
	match notice {
		SecurityNotice::NewBrowser => "new_browser",
		SecurityNotice::Lockout => "lockout",
		SecurityNotice::PasswordChanged => "password_changed",
		SecurityNotice::FactorEnrolled => "factor_enrolled",
	}
}

#[cfg(test)]
mod tests {
	use serde_json::json;

	use super::*;
	use crate::authentication::domain::{
		AdministratorId, AuditKind, RequestContext, SessionId, SourceIp, Subject,
	};
	use crate::shared_kernel::Timestamp;

	const SUB: &str = "7d4f0c1e-3b52-4a0e-9a53-0c4b1f5f2a01";

	fn context() -> RequestContext {
		RequestContext::none()
			.with_ip(SourceIp::new("::ffff:203.0.113.7".parse().unwrap()))
			.with_user_agent("curl/8")
	}

	fn event(kind: AuditKind) -> AuthnAuditEvent {
		AuthnAuditEvent::new(kind, &context(), Timestamp::from_epoch_secs(42))
	}

	// FR-086, FR-106: literal, aggregate, version and minimal payload
	#[test]
	fn the_message_carries_the_literal_the_aggregate_and_the_fields_of_fr086() {
		let sid = SessionId::generate().unwrap();
		let e = event(AuditKind::SessionClosed)
			.with_subject(&Subject::restore(SUB).unwrap())
			.with_client(Some("app-web"))
			.with_session(&sid)
			.with_cause("expiration");
		let message = outbox_message(&e).unwrap();
		assert_eq!(message.schema_version, 1);
		assert_eq!(message.event_type, "session_closed");
		assert_eq!(message.aggregate_type, "account");
		assert_eq!(message.aggregate_id, SUB);
		assert_eq!(
			message.payload,
			json!({
				"event_type": "session_closed",
				"occurred_at": 42,
				"sub": SUB,
				"client_id": "app-web",
				"sid": sid.as_str(),
				"cause": "expiration",
				"ip": "203.0.113.7",
				"user_agent": "curl/8",
			})
		);
	}

	// Without sub the aggregate is the source IP, and without IP, `unknown`
	#[test]
	fn an_event_without_sub_is_grouped_by_its_ip() {
		let message = outbox_message(&event(AuditKind::LoginBlocked)).unwrap();
		assert_eq!(
			(
				message.aggregate_type.as_str(),
				message.aggregate_id.as_str()
			),
			("source", "203.0.113.7")
		);
		assert!(message.payload.get("sub").is_none());
		let bare = AuthnAuditEvent::new(
			AuditKind::LoginBlocked,
			&RequestContext::none(),
			Timestamp::from_epoch_secs(1),
		);
		let message = outbox_message(&bare).unwrap();
		assert_eq!(
			(
				message.aggregate_type.as_str(),
				message.aggregate_id.as_str()
			),
			("source", "unknown")
		);
		for absent in ["ip", "user_agent", "sub", "client_id", "sid", "cause"] {
			assert!(message.payload.get(absent).is_none(), "{absent}");
		}
	}

	// Decision 3: exactly the local-only kinds have no message
	#[test]
	fn only_the_published_kinds_have_a_message() {
		for kind in AuditKind::ALL {
			assert_eq!(
				outbox_message(&event(kind)).is_some(),
				kind.is_published(),
				"{kind:?}"
			);
		}
		let queried = AuthnAuditEvent::audit_queried(
			AdministratorId::parse("admin-1").unwrap(),
			None,
			&RequestContext::none(),
			Timestamp::from_epoch_secs(1),
		);
		assert!(outbox_message(&queried).is_none());
	}

	// NFR-007: the payload has only the documented top-level keys
	#[test]
	fn the_payload_has_only_the_documented_top_level_keys() {
		let full = event(AuditKind::LoginSucceeded)
			.with_subject(&Subject::restore(SUB).unwrap())
			.with_client(Some("c"))
			.with_session(&SessionId::generate().unwrap())
			.with_cause("totp");
		let payload = outbox_message(&full).unwrap().payload;
		let mut keys: Vec<&str> = payload
			.as_object()
			.unwrap()
			.keys()
			.map(String::as_str)
			.collect();
		keys.sort_unstable();
		assert_eq!(
			keys,
			[
				"cause",
				"client_id",
				"event_type",
				"ip",
				"occurred_at",
				"sid",
				"sub",
				"user_agent"
			]
		);
	}

	#[test]
	fn each_notice_has_its_own_literal() {
		let all = [
			SecurityNotice::NewBrowser,
			SecurityNotice::Lockout,
			SecurityNotice::PasswordChanged,
			SecurityNotice::FactorEnrolled,
		];
		let mut literals: Vec<&str> = all.into_iter().map(notice_literal).collect();
		literals.sort_unstable();
		literals.dedup();
		assert_eq!(literals.len(), 4);
	}
}
