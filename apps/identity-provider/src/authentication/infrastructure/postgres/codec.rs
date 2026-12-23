//! Translation between the domain and the SeaORM entities.
//!
//! Instants are stored as `timestamptz` and hold whole epoch seconds. A row
//! that cannot be interpreted is a storage failure (`Unavailable`), not an
//! error of the caller.

use std::net::IpAddr;

use sea_orm::ActiveValue::{NotSet, Set};
use sea_orm::prelude::DateTimeUtc;

use super::entity::{
	audit_event, email_code, known_browser, outbox_failed_event, outbox_message, password_recovery,
	pending_login, session,
};
use super::error::corrupt;
use crate::authentication::domain::{
	Acr, AdministratorId, AuditKind, AuthnAuditEvent, BrowserIdHash, CloseCause, CodeHash,
	CodePurpose, EmailCode, IdentifierHash, KnownBrowser, NewPendingLogin, NewRecovery,
	PasswordRecovery, PendingLogin, PendingLoginHash, PendingStep, RecoveryHash, RecoveryStage,
	RequestContext, RestoredSession, Session, SessionCookieHash, SessionId, SessionSlot, SourceIp,
	StoredAuditEvent, Subject, UserAgent,
};
use crate::outbox::{EventId, FailedEvent, OutboxMessage};
use crate::shared_kernel::{DomainError, Timestamp};

/// Epoch seconds -> instant of a `timestamptz` column.
pub(super) fn to_datetime(at: Timestamp) -> Result<DateTimeUtc, DomainError> {
	DateTimeUtc::from_timestamp(at.epoch_secs(), 0)
		.ok_or_else(|| DomainError::unavailable("instant outside the storage range"))
}

/// Instant of a `timestamptz` column -> [`Timestamp`].
pub(super) fn to_timestamp(at: DateTimeUtc) -> Timestamp {
	Timestamp::from_epoch_secs(at.timestamp())
}

fn subject(raw: &str) -> Result<Subject, DomainError> {
	Subject::restore(raw).map_err(|_| corrupt())
}

fn browser(raw: &str) -> Result<BrowserIdHash, DomainError> {
	BrowserIdHash::restore(raw).map_err(|_| corrupt())
}

fn session_id(raw: &str) -> Result<SessionId, DomainError> {
	SessionId::restore(raw).map_err(|_| corrupt())
}

fn source_ip(raw: Option<String>) -> Result<Option<SourceIp>, DomainError> {
	raw.map(|raw| raw.parse::<IpAddr>().map(SourceIp::new))
		.transpose()
		.map_err(|_| corrupt())
}

fn user_agent(raw: Option<String>) -> Result<Option<UserAgent>, DomainError> {
	raw.map(|raw| UserAgent::restore(&raw).ok_or_else(corrupt))
		.transpose()
}

// ---- Sessions --------------------------------------------------------------

pub(super) fn session_to_active(value: &Session) -> Result<session::ActiveModel, DomainError> {
	let closed = value.closed();
	Ok(session::ActiveModel {
		sid: Set(value.sid().as_str().to_owned()),
		cookie_hash: Set(value.cookie_hash().as_str().to_owned()),
		sub: Set(value.sub().as_str().to_owned()),
		acr: Set(value.acr().as_str().to_owned()),
		amr: Set(value.acr().amr_values().join(",")),
		browser_id_hash: Set(value.browser().as_str().to_owned()),
		slot: Set(i16::from(value.slot().index())),
		remember: Set(value.remember()),
		auth_time: Set(to_datetime(value.auth_time())?),
		created_at: Set(to_datetime(value.created_at())?),
		last_seen_at: Set(to_datetime(value.last_seen_at())?),
		expires_at: Set(to_datetime(value.expires_at())?),
		ip: Set(value.context().ip().map(|ip| ip.to_string())),
		user_agent: Set(value
			.context()
			.user_agent()
			.map(|ua| ua.as_str().to_owned())),
		closed_at: Set(closed.map(|(at, _)| to_datetime(at)).transpose()?),
		close_cause: Set(closed.map(|(_, cause)| cause.as_str().to_owned())),
	})
}

pub(super) fn session_from_model(row: session::Model) -> Result<Session, DomainError> {
	let closed = match (row.closed_at, row.close_cause) {
		(Some(at), Some(cause)) => Some((
			to_timestamp(at),
			CloseCause::parse(&cause).ok_or_else(corrupt)?,
		)),
		(None, None) => None,
		_ => return Err(corrupt()),
	};
	Session::restore(RestoredSession {
		sid: session_id(&row.sid)?,
		cookie_hash: SessionCookieHash::restore(&row.cookie_hash).map_err(|_| corrupt())?,
		sub: subject(&row.sub)?,
		auth_time: to_timestamp(row.auth_time),
		acr: Acr::parse(&row.acr).ok_or_else(corrupt)?,
		browser: browser(&row.browser_id_hash)?,
		slot: u8::try_from(row.slot)
			.ok()
			.and_then(SessionSlot::new)
			.ok_or_else(corrupt)?,
		remember: row.remember,
		created_at: to_timestamp(row.created_at),
		last_seen_at: to_timestamp(row.last_seen_at),
		context: RequestContext::restored(source_ip(row.ip)?, user_agent(row.user_agent)?),
		closed,
	})
	.map_err(|_| corrupt())
}

// ---- Known browsers --------------------------------------------------------

pub(super) fn known_to_active(
	known: &KnownBrowser,
) -> Result<known_browser::ActiveModel, DomainError> {
	Ok(known_browser::ActiveModel {
		sub: Set(known.sub().as_str().to_owned()),
		browser_id_hash: Set(known.browser().as_str().to_owned()),
		last_authenticated_at: Set(to_datetime(known.last_authenticated_at())?),
	})
}

pub(super) fn known_from_model(row: known_browser::Model) -> Result<KnownBrowser, DomainError> {
	Ok(KnownBrowser::restore(
		subject(&row.sub)?,
		browser(&row.browser_id_hash)?,
		to_timestamp(row.last_authenticated_at),
	))
}

// ---- Pending logins --------------------------------------------------------

pub(super) fn pending_to_active(
	pending: &PendingLogin,
) -> Result<pending_login::ActiveModel, DomainError> {
	Ok(pending_login::ActiveModel {
		handle_hash: Set(pending.hash().as_str().to_owned()),
		request_id: Set(pending.request_id().to_owned()),
		sub: Set(pending.sub().as_str().to_owned()),
		identifier_hash: Set(pending.identifier().as_str().to_owned()),
		browser_id_hash: Set(pending.browser().as_str().to_owned()),
		remember: Set(pending.remember()),
		close_sid: Set(pending.close_session().map(|sid| sid.as_str().to_owned())),
		step: Set(pending.step().as_str().to_owned()),
		step_up_sid: Set(pending.step_up().map(|sid| sid.as_str().to_owned())),
		created_at: Set(to_datetime(pending.created_at())?),
	})
}

pub(super) fn pending_from_model(row: pending_login::Model) -> Result<PendingLogin, DomainError> {
	let close_session = row.close_sid.map(|raw| session_id(&raw)).transpose()?;
	let step_up = row.step_up_sid.map(|raw| session_id(&raw)).transpose()?;
	Ok(PendingLogin::restore(
		NewPendingLogin {
			hash: PendingLoginHash::restore(&row.handle_hash).map_err(|_| corrupt())?,
			request_id: row.request_id,
			sub: subject(&row.sub)?,
			identifier: IdentifierHash::restore(&row.identifier_hash).map_err(|_| corrupt())?,
			browser: browser(&row.browser_id_hash)?,
			remember: row.remember,
			close_session,
			step: PendingStep::parse(&row.step).ok_or_else(corrupt)?,
			step_up,
		},
		to_timestamp(row.created_at),
	))
}

// ---- Password recoveries ---------------------------------------------------

pub(super) fn recovery_to_active(
	recovery: &PasswordRecovery,
) -> Result<password_recovery::ActiveModel, DomainError> {
	Ok(password_recovery::ActiveModel {
		handle_hash: Set(recovery.hash().as_str().to_owned()),
		request_id: Set(recovery.request_id().to_owned()),
		sub: Set(recovery.sub().as_str().to_owned()),
		identifier_hash: Set(recovery.identifier().as_str().to_owned()),
		browser_id_hash: Set(recovery.browser().as_str().to_owned()),
		stage: Set(recovery.stage().as_str().to_owned()),
		second_factor_verified: Set(recovery.has_verified_second_factor()),
		created_at: Set(to_datetime(recovery.created_at())?),
	})
}

pub(super) fn recovery_from_model(
	row: password_recovery::Model,
) -> Result<PasswordRecovery, DomainError> {
	Ok(PasswordRecovery::restore(
		NewRecovery {
			hash: RecoveryHash::restore(&row.handle_hash).map_err(|_| corrupt())?,
			request_id: row.request_id,
			sub: subject(&row.sub)?,
			identifier: IdentifierHash::restore(&row.identifier_hash).map_err(|_| corrupt())?,
			browser: browser(&row.browser_id_hash)?,
			stage: RecoveryStage::parse(&row.stage).ok_or_else(corrupt)?,
			second_factor_verified: row.second_factor_verified,
		},
		to_timestamp(row.created_at),
	))
}

// ---- Email codes -----------------------------------------------------------

pub(super) fn code_to_active(code: &EmailCode) -> Result<email_code::ActiveModel, DomainError> {
	Ok(email_code::ActiveModel {
		sub: Set(code.sub().as_str().to_owned()),
		purpose: Set(code.purpose().as_str().to_owned()),
		code_hash: Set(code.hash().as_str().to_owned()),
		issued_at: Set(to_datetime(code.issued_at())?),
		attempts: Set(i32::try_from(code.attempts()).map_err(|_| corrupt())?),
	})
}

/// `sub` is the one the row was looked up by.
pub(super) fn code_from_model(
	sub: &Subject,
	row: email_code::Model,
) -> Result<EmailCode, DomainError> {
	let attempts = u32::try_from(row.attempts).map_err(|_| corrupt())?;
	Ok(EmailCode::restore(
		sub.clone(),
		CodePurpose::parse(&row.purpose).ok_or_else(corrupt)?,
		CodeHash::restore(&row.code_hash).map_err(|_| corrupt())?,
		to_timestamp(row.issued_at),
		attempts,
	))
}

// ---- Audit -----------------------------------------------------------------

pub(super) fn audit_to_active(
	event: &AuthnAuditEvent,
) -> Result<audit_event::ActiveModel, DomainError> {
	Ok(audit_event::ActiveModel {
		id: NotSet,
		event_type: Set(event.kind().as_str().to_owned()),
		subject: Set(event.subject().map(|sub| sub.as_str().to_owned())),
		client_id: Set(event.client_id().map(str::to_owned)),
		sid: Set(event.sid().map(|sid| sid.as_str().to_owned())),
		cause: Set(event.cause().map(str::to_owned)),
		administrator_id: Set(event.administrator().map(|a| a.as_str().to_owned())),
		ip: Set(event.ip().map(|ip| ip.to_string())),
		user_agent: Set(event.user_agent().map(|ua| ua.as_str().to_owned())),
		occurred_at: Set(to_datetime(event.occurred_at())?),
		source_event_id: Set(event.source_event_id().map(str::to_owned)),
	})
}

pub(super) fn audit_from_model(row: audit_event::Model) -> Result<AuthnAuditEvent, DomainError> {
	Ok(AuthnAuditEvent::restore(StoredAuditEvent {
		kind: AuditKind::parse(&row.event_type).ok_or_else(corrupt)?,
		subject: row.subject.map(|raw| subject(&raw)).transpose()?,
		client_id: row.client_id,
		sid: row.sid.map(|raw| session_id(&raw)).transpose()?,
		cause: row.cause,
		administrator: row
			.administrator_id
			.map(|raw| AdministratorId::parse(&raw))
			.transpose()
			.map_err(|_| corrupt())?,
		ip: source_ip(row.ip)?,
		user_agent: user_agent(row.user_agent)?,
		occurred_at: to_timestamp(row.occurred_at),
		source_event_id: row.source_event_id,
	}))
}

// ---- Outbox ----------------------------------------------------------------

pub(super) fn message_from_model(row: outbox_message::Model) -> Result<OutboxMessage, DomainError> {
	Ok(OutboxMessage {
		seq: row.seq,
		event_id: EventId::parse(&row.event_id)?,
		schema_version: u16::try_from(row.schema_version).map_err(|_| corrupt())?,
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
		event_id: EventId::parse(&row.event_id)?,
		subscriber: row.subscriber,
		schema_version: u16::try_from(row.schema_version).map_err(|_| corrupt())?,
		event_type: row.event_type,
		aggregate_type: row.aggregate_type,
		aggregate_id: row.aggregate_id,
		payload: row.payload,
		occurred_at: to_timestamp(row.occurred_at),
		reason: row.reason,
		failed_at: to_timestamp(row.failed_at),
	})
}

#[cfg(test)]
mod tests {
	use super::*;

	// NFR-007: a model never prints hashes or personal data
	#[test]
	fn a_model_does_not_print_its_fields() {
		let row = email_code::Model {
			sub: "a-subject".to_owned(),
			purpose: "recovery".to_owned(),
			code_hash: "a-hash".to_owned(),
			issued_at: DateTimeUtc::default(),
			attempts: 0,
		};
		assert_eq!(format!("{row:?}"), "Model { .. }");
	}
}
