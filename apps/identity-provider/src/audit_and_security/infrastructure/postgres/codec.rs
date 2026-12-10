//! Traducción entre filas SeaORM y el dominio. Las entidades no salen de
//! `infrastructure`.

use sea_orm::ActiveValue::{NotSet, Set};
use sea_orm::prelude::DateTimeUtc;

use super::entity::{
	alert, audit_event, central_event, ip_block, pending_set, stream, webhook_delivery,
};
use super::error::corrupt_data;
use crate::audit_and_security::domain::{
	Alert, AlertId, AlertSnapshot, AlertSubject, AuditEvent, AuditEventKind, BlockEndCause,
	CentralEvent, CentralEventSnapshot, ClientId, ClientIp, Delivery, DeliveryEndpoint,
	DeliveryMethod, DetectionType, DetectionWindow, EventActor, EventType, IpBlock, IpBlockEnd,
	IpBlockId, IpBlockSnapshot, Jti, NewAuditEvent, OperationalFailureKind, OriginContext,
	PendingSet, PendingSetSnapshot, RequestedEvents, SetDiscardReason, SetState, Stream,
	StreamSnapshot, StreamStatus, Subject, ThresholdEvidence, WebhookDelivery,
	WebhookDeliverySnapshot,
};
use crate::outbox::EventId;
use crate::shared_kernel::{DomainError, Timestamp};

/// Segundos desde la época -> instante de la columna `timestamptz`.
pub(super) fn to_datetime(at: Timestamp) -> Result<DateTimeUtc, DomainError> {
	DateTimeUtc::from_timestamp(at.epoch_secs(), 0)
		.ok_or_else(|| DomainError::unavailable("instante fuera del rango del almacenamiento"))
}

/// Instante de la columna `timestamptz` -> [`Timestamp`].
pub(super) fn to_timestamp(at: DateTimeUtc) -> Timestamp {
	Timestamp::from_epoch_secs(at.timestamp())
}

/// Evento -> fila (el `id` lo asigna la base).
pub(super) fn event_to_active(
	event: &CentralEvent,
) -> Result<central_event::ActiveModel, DomainError> {
	Ok(central_event::ActiveModel {
		id: NotSet,
		source_event_id: Set(event.source_event_id().as_str().to_owned()),
		source_context: Set(event.origin().as_str().to_owned()),
		event_type: Set(event.event_type().as_str().to_owned()),
		sub: Set(event.subject().map(|sub| sub.as_str().to_owned())),
		client_id: Set(event.client_id().map(|client| client.as_str().to_owned())),
		ip: Set(event.ip().map(ToString::to_string)),
		occurred_at: Set(to_datetime(event.occurred_at())?),
		stored_at: Set(to_datetime(event.stored_at())?),
		payload: Set(event.payload().clone()),
	})
}

/// Fila -> evento. Un dato que no se puede interpretar es un fallo de
/// almacenamiento (`Unavailable`), no un error del llamante.
pub(super) fn event_from_model(model: central_event::Model) -> Result<CentralEvent, DomainError> {
	Ok(CentralEvent::restore(CentralEventSnapshot {
		source_event_id: EventId::parse(&model.source_event_id)?,
		origin: OriginContext::parse(&model.source_context).map_err(|_| corrupt_data())?,
		event_type: EventType::parse(&model.event_type).map_err(|_| corrupt_data())?,
		subject: model
			.sub
			.as_deref()
			.map(Subject::parse)
			.transpose()
			.map_err(|_| corrupt_data())?,
		client_id: model
			.client_id
			.as_deref()
			.map(ClientId::parse)
			.transpose()
			.map_err(|_| corrupt_data())?,
		ip: model
			.ip
			.as_deref()
			.map(ClientIp::parse)
			.transpose()
			.map_err(|_| corrupt_data())?,
		occurred_at: to_timestamp(model.occurred_at),
		stored_at: to_timestamp(model.stored_at),
		payload: model.payload,
	}))
}

/// Alerta -> fila (el `id` lo asigna la base).
pub(super) fn alert_to_active(alert: &Alert) -> Result<alert::ActiveModel, DomainError> {
	let window = alert.window();
	let evidence = alert.evidence();
	Ok(alert::ActiveModel {
		id: NotSet,
		alert_id: Set(alert.id().as_str().to_owned()),
		detection_type: Set(alert.detection().as_str().to_owned()),
		subject_kind: Set(alert.subject().kind_name().to_owned()),
		subject_value: Set(alert.subject().value()),
		window_start: Set(window.map(|w| to_datetime(w.start())).transpose()?),
		window_end: Set(window.map(|w| to_datetime(w.end())).transpose()?),
		threshold_failures: Set(evidence
			.map(|e| i32::try_from(e.threshold_failures))
			.transpose()
			.map_err(|_| corrupt_data())?),
		threshold_distinct: Set(evidence
			.map(|e| i32::try_from(e.threshold_distinct))
			.transpose()
			.map_err(|_| corrupt_data())?),
		observed_failures: Set(evidence
			.map(|e| i64::try_from(e.observed_failures))
			.transpose()
			.map_err(|_| corrupt_data())?),
		observed_distinct: Set(evidence
			.map(|e| i64::try_from(e.observed_distinct))
			.transpose()
			.map_err(|_| corrupt_data())?),
		operational_kind: Set(alert.operational_kind().map(|k| k.as_str().to_owned())),
		raised_at: Set(to_datetime(alert.raised_at())?),
	})
}

/// Fila -> alerta. Un dato incoherente es un fallo de almacenamiento.
pub(super) fn alert_from_model(model: alert::Model) -> Result<Alert, DomainError> {
	let window = match (model.window_start, model.window_end) {
		(Some(start), Some(end)) => Some(
			DetectionWindow::restore(to_timestamp(start), to_timestamp(end))
				.map_err(|_| corrupt_data())?,
		),
		(None, None) => None,
		_ => return Err(corrupt_data()),
	};
	let evidence = match (
		model.threshold_failures,
		model.threshold_distinct,
		model.observed_failures,
		model.observed_distinct,
	) {
		(Some(tf), Some(td), Some(of), Some(od)) => Some(ThresholdEvidence {
			threshold_failures: u32::try_from(tf).map_err(|_| corrupt_data())?,
			threshold_distinct: u32::try_from(td).map_err(|_| corrupt_data())?,
			observed_failures: u64::try_from(of).map_err(|_| corrupt_data())?,
			observed_distinct: u64::try_from(od).map_err(|_| corrupt_data())?,
		}),
		(None, None, None, None) => None,
		_ => return Err(corrupt_data()),
	};
	Alert::restore(AlertSnapshot {
		id: AlertId::parse(&model.alert_id).map_err(|_| corrupt_data())?,
		detection: DetectionType::parse(&model.detection_type).map_err(|_| corrupt_data())?,
		subject: AlertSubject::from_parts(&model.subject_kind, &model.subject_value)
			.map_err(|_| corrupt_data())?,
		window,
		evidence,
		operational_kind: model
			.operational_kind
			.as_deref()
			.map(OperationalFailureKind::parse)
			.transpose()
			.map_err(|_| corrupt_data())?,
		raised_at: to_timestamp(model.raised_at),
	})
	.map_err(|_| corrupt_data())
}

/// Bloqueo -> fila (el `id` lo asigna la base).
pub(super) fn ip_block_to_active(block: &IpBlock) -> Result<ip_block::ActiveModel, DomainError> {
	let ended = block.ended();
	Ok(ip_block::ActiveModel {
		id: NotSet,
		block_id: Set(block.id().as_str().to_owned()),
		ip: Set(block.ip().to_string()),
		alert_id: Set(block.alert_id().as_str().to_owned()),
		started_at: Set(to_datetime(block.started_at())?),
		expires_at: Set(to_datetime(block.expires_at())?),
		ended_at: Set(ended.map(|end| to_datetime(end.at)).transpose()?),
		end_cause: Set(ended.map(|end| end.cause.as_str().to_owned())),
	})
}

/// Fila -> bloqueo. Un dato incoherente es un fallo de almacenamiento.
pub(super) fn ip_block_from_model(model: ip_block::Model) -> Result<IpBlock, DomainError> {
	let ended = match (model.ended_at, model.end_cause.as_deref()) {
		(Some(at), Some(cause)) => Some(IpBlockEnd {
			at: to_timestamp(at),
			cause: BlockEndCause::parse(cause).map_err(|_| corrupt_data())?,
		}),
		(None, None) => None,
		_ => return Err(corrupt_data()),
	};
	IpBlock::restore(IpBlockSnapshot {
		id: IpBlockId::parse(&model.block_id).map_err(|_| corrupt_data())?,
		ip: ClientIp::parse(&model.ip).map_err(|_| corrupt_data())?,
		alert_id: AlertId::parse(&model.alert_id).map_err(|_| corrupt_data())?,
		started_at: to_timestamp(model.started_at),
		expires_at: to_timestamp(model.expires_at),
		ended,
	})
	.map_err(|_| corrupt_data())
}

/// Entrega -> fila (el `id` lo asigna la base).
pub(super) fn delivery_to_active(
	delivery: &WebhookDelivery,
) -> Result<webhook_delivery::ActiveModel, DomainError> {
	Ok(webhook_delivery::ActiveModel {
		id: NotSet,
		alert_id: Set(delivery.alert_id().as_str().to_owned()),
		body: Set(delivery.body().to_owned()),
		created_at: Set(to_datetime(delivery.created_at())?),
		failed_attempts: Set(i32::try_from(delivery.failed_attempts()).map_err(|_| corrupt_data())?),
		next_attempt_at: Set(to_datetime(delivery.next_attempt_at())?),
		delivered_at: Set(delivery.delivered_at().map(to_datetime).transpose()?),
	})
}

/// Fila -> entrega.
pub(super) fn delivery_from_model(
	model: webhook_delivery::Model,
) -> Result<WebhookDelivery, DomainError> {
	WebhookDelivery::restore(WebhookDeliverySnapshot {
		alert_id: AlertId::parse(&model.alert_id).map_err(|_| corrupt_data())?,
		body: model.body,
		created_at: to_timestamp(model.created_at),
		failed_attempts: u32::try_from(model.failed_attempts).map_err(|_| corrupt_data())?,
		next_attempt_at: to_timestamp(model.next_attempt_at),
		delivered_at: model.delivered_at.map(to_timestamp),
	})
	.map_err(|_| corrupt_data())
}

/// Stream -> fila (el `id` lo asigna la base).
pub(super) fn stream_to_active(stream: &Stream) -> Result<stream::ActiveModel, DomainError> {
	Ok(stream::ActiveModel {
		id: NotSet,
		client_id: Set(stream.client_id().as_str().to_owned()),
		delivery_method: Set(stream.delivery().method().as_str().to_owned()),
		endpoint_url: Set(stream
			.delivery()
			.endpoint()
			.map(|endpoint| endpoint.as_str().to_owned())),
		events_requested: Set(serde_json::Value::from(
			stream.requested().as_slice().to_vec(),
		)),
		status: Set(stream.status().as_str().to_owned()),
		disabled_by_admin: Set(stream.disabled_by_administrator()),
		suspended_from: Set(stream.suspended_from().map(|s| s.as_str().to_owned())),
		created_at: Set(to_datetime(stream.created_at())?),
		updated_at: Set(to_datetime(stream.updated_at())?),
	})
}

/// Fila -> stream. Un dato incoherente es un fallo de almacenamiento.
pub(super) fn stream_from_model(model: stream::Model) -> Result<Stream, DomainError> {
	let events: Vec<String> = match model.events_requested {
		serde_json::Value::Array(items) => items
			.into_iter()
			.map(|item| match item {
				serde_json::Value::String(text) => Ok(text),
				_ => Err(corrupt_data()),
			})
			.collect::<Result<_, _>>()?,
		_ => return Err(corrupt_data()),
	};
	let method = DeliveryMethod::parse(&model.delivery_method).map_err(|_| corrupt_data())?;
	let endpoint = model
		.endpoint_url
		.as_deref()
		.map(DeliveryEndpoint::parse)
		.transpose()
		.map_err(|_| corrupt_data())?;
	Stream::restore(StreamSnapshot {
		client_id: ClientId::parse(&model.client_id).map_err(|_| corrupt_data())?,
		delivery: Delivery::new(method, endpoint).map_err(|_| corrupt_data())?,
		requested: RequestedEvents::restore(events).map_err(|_| corrupt_data())?,
		status: StreamStatus::parse(&model.status).map_err(|_| corrupt_data())?,
		disabled_by_administrator: model.disabled_by_admin,
		suspended_from: model
			.suspended_from
			.as_deref()
			.map(StreamStatus::parse)
			.transpose()
			.map_err(|_| corrupt_data())?,
		created_at: to_timestamp(model.created_at),
		updated_at: to_timestamp(model.updated_at),
	})
	.map_err(|_| corrupt_data())
}

/// SET pendiente -> fila (el `id` lo asigna la base).
pub(super) fn pending_set_to_active(
	set: &PendingSet,
) -> Result<pending_set::ActiveModel, DomainError> {
	Ok(pending_set::ActiveModel {
		id: NotSet,
		jti: Set(set.jti().as_str().to_owned()),
		client_id: Set(set.client_id().as_str().to_owned()),
		event_uri: Set(set.event_uri().to_owned()),
		claims: Set(set.claims().to_owned()),
		jws: Set(set.jws().map(str::to_owned)),
		generated_at: Set(to_datetime(set.generated_at())?),
		state: Set(set.state().as_str().to_owned()),
		sign_attempts: Set(i32::try_from(set.sign_attempts()).map_err(|_| corrupt_data())?),
		next_sign_attempt_at: Set(to_datetime(set.next_sign_attempt_at())?),
		delivery_attempts: Set(i32::try_from(set.delivery_attempts()).map_err(|_| corrupt_data())?),
		next_delivery_attempt_at: Set(set
			.next_delivery_attempt_at()
			.map(to_datetime)
			.transpose()?),
		resolved_at: Set(set.resolved_at().map(to_datetime).transpose()?),
		discard_reason: Set(set.discard_reason().map(|r| r.as_str().to_owned())),
	})
}

/// Fila -> SET pendiente. Un dato incoherente es un fallo de almacenamiento.
pub(super) fn pending_set_from_model(model: pending_set::Model) -> Result<PendingSet, DomainError> {
	PendingSet::restore(PendingSetSnapshot {
		jti: Jti::parse(&model.jti).map_err(|_| corrupt_data())?,
		client_id: ClientId::parse(&model.client_id).map_err(|_| corrupt_data())?,
		event_uri: model.event_uri,
		claims: model.claims,
		jws: model.jws,
		generated_at: to_timestamp(model.generated_at),
		state: SetState::parse(&model.state).map_err(|_| corrupt_data())?,
		sign_attempts: u32::try_from(model.sign_attempts).map_err(|_| corrupt_data())?,
		next_sign_attempt_at: to_timestamp(model.next_sign_attempt_at),
		delivery_attempts: u32::try_from(model.delivery_attempts).map_err(|_| corrupt_data())?,
		next_delivery_attempt_at: model.next_delivery_attempt_at.map(to_timestamp),
		resolved_at: model.resolved_at.map(to_timestamp),
		discard_reason: model
			.discard_reason
			.as_deref()
			.map(SetDiscardReason::parse)
			.transpose()
			.map_err(|_| corrupt_data())?,
	})
	.map_err(|_| corrupt_data())
}

/// Evento de auditoría -> fila (el `id` lo asigna la base).
pub(super) fn audit_to_active(event: &AuditEvent) -> Result<audit_event::ActiveModel, DomainError> {
	Ok(audit_event::ActiveModel {
		id: NotSet,
		event_type: Set(event.kind().as_str().to_owned()),
		occurred_at: Set(to_datetime(event.at())?),
		actor_kind: Set(event.actor().map(|actor| actor.kind_name().to_owned())),
		actor_value: Set(event.actor().map(|actor| actor.value().to_owned())),
		alert_id: Set(event.alert_id().map(|id| id.as_str().to_owned())),
		ip: Set(event.ip().map(ToString::to_string)),
		client_id: Set(event.client_id().map(|id| id.as_str().to_owned())),
		jti: Set(event.jti().map(|jti| jti.as_str().to_owned())),
	})
}

/// Fila -> evento de auditoría. Un dato incoherente es un fallo de
/// almacenamiento.
pub(super) fn audit_from_model(model: audit_event::Model) -> Result<AuditEvent, DomainError> {
	let actor = match (model.actor_kind.as_deref(), model.actor_value.as_deref()) {
		(Some(kind), Some(value)) => {
			Some(EventActor::restore(kind, value).map_err(|_| corrupt_data())?)
		}
		(None, None) => None,
		_ => return Err(corrupt_data()),
	};
	AuditEvent::new(NewAuditEvent {
		kind: AuditEventKind::parse(&model.event_type).map_err(|_| corrupt_data())?,
		at: to_timestamp(model.occurred_at),
		actor,
		alert_id: model
			.alert_id
			.as_deref()
			.map(AlertId::parse)
			.transpose()
			.map_err(|_| corrupt_data())?,
		ip: model
			.ip
			.as_deref()
			.map(ClientIp::parse)
			.transpose()
			.map_err(|_| corrupt_data())?,
		client_id: model
			.client_id
			.as_deref()
			.map(ClientId::parse)
			.transpose()
			.map_err(|_| corrupt_data())?,
		jti: model
			.jti
			.as_deref()
			.map(Jti::parse)
			.transpose()
			.map_err(|_| corrupt_data())?,
	})
	.map_err(|_| corrupt_data())
}
