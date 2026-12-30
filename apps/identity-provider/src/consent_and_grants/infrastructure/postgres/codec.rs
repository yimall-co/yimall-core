//! Explicit translation between the entities and the domain (ADR-003). What
//! cannot be translated is reported as a corrupt record, never guessed.

use std::collections::BTreeSet;

use sea_orm::ActiveValue::{NotSet, Set};
use sea_orm::prelude::DateTimeUtc;
use serde_json::Value;

use super::entity::{audit_event, consent_result, grant, outbox_failed_event, outbox_message};
use super::error::corrupt;
use crate::consent_and_grants::domain::{
	Actor, AuditEvent, AuditEventData, AuditKind, Cause, ClaimName, ClientId, ConsentOutcome,
	ConsentRecord, Grant, GrantKey, Permissions, RequestContext, RequestHash, Scope, Subject,
	UserAgent,
};
use crate::outbox::{EventId, FailedEvent, OutboxMessage};
use crate::shared_kernel::{DomainError, Timestamp};

pub(super) fn to_datetime(at: Timestamp) -> Result<DateTimeUtc, DomainError> {
	DateTimeUtc::from_timestamp(at.epoch_secs(), 0)
		.ok_or_else(|| DomainError::unavailable("instant out of the range of the storage"))
}

fn to_timestamp(at: DateTimeUtc) -> Timestamp {
	Timestamp::from_epoch_secs(at.timestamp())
}

fn unreadable<E>(_: E) -> DomainError {
	corrupt()
}

pub(super) fn scopes_to_json(scopes: &BTreeSet<Scope>) -> Value {
	scopes.iter().map(Scope::as_str).collect()
}

fn claims_to_json(claims: &BTreeSet<ClaimName>) -> Value {
	claims.iter().map(ClaimName::as_str).collect()
}

fn names<T: Ord, E>(
	raw: &Value,
	parse: impl Fn(&str) -> Result<T, E>,
) -> Result<BTreeSet<T>, DomainError> {
	raw.as_array()
		.ok_or_else(corrupt)?
		.iter()
		.map(|name| parse(name.as_str().ok_or_else(corrupt)?).map_err(unreadable))
		.collect()
}

fn permissions(scopes: &Value, claims: &Value) -> Result<Permissions, DomainError> {
	Ok(Permissions::new(
		names(scopes, Scope::parse)?,
		names(claims, ClaimName::parse)?,
	))
}

// ---- Grants ------------------------------------------------------------------

pub(super) fn grant_to_active(grant: &Grant) -> Result<grant::ActiveModel, DomainError> {
	Ok(grant::ActiveModel {
		sub: Set(grant.key().sub.as_str().to_owned()),
		client_id: Set(grant.key().client_id.as_str().to_owned()),
		scopes: Set(scopes_to_json(grant.permissions().scopes())),
		claims: Set(claims_to_json(grant.permissions().claims())),
		first_granted_at: Set(to_datetime(grant.first_granted_at())?),
		last_extended_at: Set(to_datetime(grant.last_extended_at())?),
	})
}

pub(super) fn grant_from_model(row: grant::Model) -> Result<Grant, DomainError> {
	Grant::restore(
		GrantKey::new(
			Subject::parse(&row.sub).map_err(unreadable)?,
			ClientId::parse(&row.client_id).map_err(unreadable)?,
		),
		permissions(&row.scopes, &row.claims)?,
		to_timestamp(row.first_granted_at),
		to_timestamp(row.last_extended_at),
	)
	.map_err(unreadable)
}

// ---- Results -----------------------------------------------------------------

pub(super) fn record_to_active(
	record: &ConsentRecord,
) -> Result<consent_result::ActiveModel, DomainError> {
	let (accepted, permissions) = match record.outcome() {
		ConsentOutcome::Accepted(accepted) => (true, accepted.clone()),
		ConsentOutcome::Rejected => (false, Permissions::default()),
	};
	Ok(consent_result::ActiveModel {
		request_hash: Set(record.request().as_str().to_owned()),
		sub: Set(record.sub().as_str().to_owned()),
		accepted: Set(accepted),
		scopes: Set(scopes_to_json(permissions.scopes())),
		claims: Set(claims_to_json(permissions.claims())),
		expires_at: Set(to_datetime(record.expires_at())?),
	})
}

/// `request` is the digest the row was found by.
pub(super) fn record_from_model(
	request: &RequestHash,
	row: consent_result::Model,
) -> Result<ConsentRecord, DomainError> {
	let outcome = if row.accepted {
		ConsentOutcome::Accepted(permissions(&row.scopes, &row.claims)?)
	} else {
		ConsentOutcome::Rejected
	};
	Ok(ConsentRecord::new(
		request.clone(),
		Subject::parse(&row.sub).map_err(unreadable)?,
		outcome,
		to_timestamp(row.expires_at),
	))
}

// ---- Audit -------------------------------------------------------------------

const USER: &str = "user";
const ADMINISTRATOR: &str = "administrator";
const CLIENT_REGISTRY: &str = "client-registry";
const IDENTITY: &str = "identity-and-accounts";

pub(super) fn audit_to_active(event: &AuditEvent) -> Result<audit_event::ActiveModel, DomainError> {
	let data = event.data();
	let (actor_type, actor_id) = match &data.actor {
		Actor::User(sub) => (USER, Some(sub.as_str().to_owned())),
		Actor::Administrator(sub) => (ADMINISTRATOR, Some(sub.as_str().to_owned())),
		Actor::ClientRegistry => (CLIENT_REGISTRY, None),
		Actor::IdentityAndAccounts => (IDENTITY, None),
	};
	Ok(audit_event::ActiveModel {
		id: NotSet,
		event_type: Set(data.kind.as_str().to_owned()),
		occurred_at: Set(to_datetime(data.occurred_at)?),
		sub: Set(data.sub.as_ref().map(|sub| sub.as_str().to_owned())),
		client_id: Set(data.client_id.as_ref().map(|id| id.as_str().to_owned())),
		scopes: Set(scopes_to_json(data.permissions.scopes())),
		claims: Set(claims_to_json(data.permissions.claims())),
		cause: Set(data.cause.map(|cause| cause.as_str().to_owned())),
		actor_type: Set(actor_type.to_owned()),
		actor_id: Set(actor_id),
		ip: Set(data.context.ip.map(|ip| ip.to_string())),
		user_agent: Set(data
			.context
			.user_agent
			.as_ref()
			.map(|agent| agent.as_str().to_owned())),
	})
}

pub(super) fn audit_from_model(row: audit_event::Model) -> Result<AuditEvent, DomainError> {
	let account =
		|id: Option<String>| Subject::parse(id.as_deref().ok_or_else(corrupt)?).map_err(unreadable);
	let actor = match row.actor_type.as_str() {
		USER => Actor::User(account(row.actor_id)?),
		ADMINISTRATOR => Actor::Administrator(account(row.actor_id)?),
		CLIENT_REGISTRY => Actor::ClientRegistry,
		IDENTITY => Actor::IdentityAndAccounts,
		_ => return Err(corrupt()),
	};
	Ok(AuditEvent::restore(AuditEventData {
		kind: AuditKind::parse(&row.event_type).ok_or_else(corrupt)?,
		sub: row
			.sub
			.map(|sub| Subject::parse(&sub))
			.transpose()
			.map_err(unreadable)?,
		client_id: row
			.client_id
			.map(|id| ClientId::parse(&id))
			.transpose()
			.map_err(unreadable)?,
		permissions: permissions(&row.scopes, &row.claims)?,
		cause: row
			.cause
			.map(|cause| Cause::parse(&cause).ok_or_else(corrupt))
			.transpose()?,
		actor,
		context: RequestContext {
			ip: row
				.ip
				.map(|ip| ip.parse())
				.transpose()
				.map_err(unreadable)?,
			user_agent: row.user_agent.as_deref().and_then(UserAgent::new),
		},
		occurred_at: to_timestamp(row.occurred_at),
	}))
}

// ---- Outbox ------------------------------------------------------------------

fn version(raw: i16) -> Result<u16, DomainError> {
	u16::try_from(raw).map_err(unreadable)
}

pub(super) fn message_from_model(row: outbox_message::Model) -> Result<OutboxMessage, DomainError> {
	Ok(OutboxMessage {
		seq: row.seq,
		event_id: EventId::parse(&row.event_id).map_err(unreadable)?,
		schema_version: version(row.schema_version)?,
		event_type: row.event_type,
		aggregate_type: row.aggregate_type,
		aggregate_id: row.aggregate_id,
		payload: row.payload,
		occurred_at: to_timestamp(row.occurred_at),
	})
}

pub(super) fn failed_from_model(
	row: outbox_failed_event::Model,
) -> Result<FailedEvent, DomainError> {
	Ok(FailedEvent {
		event_id: EventId::parse(&row.event_id).map_err(unreadable)?,
		subscriber: row.subscriber,
		schema_version: version(row.schema_version)?,
		event_type: row.event_type,
		aggregate_type: row.aggregate_type,
		aggregate_id: row.aggregate_id,
		payload: row.payload,
		occurred_at: to_timestamp(row.occurred_at),
		reason: row.reason,
		failed_at: to_timestamp(row.failed_at),
	})
}
