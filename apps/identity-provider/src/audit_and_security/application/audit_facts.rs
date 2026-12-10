//! Construcción de los eventos de auditoría propia de cada hecho (FR-068,
//! FR-069) y su traducción desde los eventos de stream.
//!
//! Dos formas de registrar:
//!
//! - **Dentro de la transacción del hecho** (alerta creada, IP bloqueada,
//!   desbloqueada o expirada): `tx.audit_events().append(…)`; el hecho y su
//!   auditoría se confirman o se descartan juntos.
//! - **Tras confirmar el hecho** (streams, SETs, envíos al webhook, consultas):
//!   [`AuditRecorder`], que además es el adaptador real del puerto
//!   [`StreamAuditTrail`]. Un fallo del registro no deshace el hecho ya
//!   confirmado (ver «Dudas de la SPEC» de T-04 y T-07).
//!
//! Ningún evento lleva secretos ni valores de tokens: solo identificadores.

use std::sync::Arc;

use async_trait::async_trait;

use super::ports::{
	AuditActor, AuditEventLog, StreamAuditEvent, StreamAuditKind, StreamAuditTrail,
};
use crate::audit_and_security::domain::{
	AdministratorId, AlertId, AuditEvent, AuditEventKind, ClientIp, EventActor, Jti, NewAuditEvent,
};
use crate::shared_kernel::{DomainError, Timestamp};

/// Un evento que no cumple su forma es un defecto interno, no un dato del
/// llamante: se informa sin copiar valores.
fn incoherent<T>(_: T) -> DomainError {
	DomainError::unavailable("evento de auditoría incoherente")
}

pub(super) fn alert_created(alert_id: &AlertId, at: Timestamp) -> Result<AuditEvent, DomainError> {
	AuditEvent::new(NewAuditEvent {
		alert_id: Some(alert_id.clone()),
		..NewAuditEvent::of(AuditEventKind::AlertCreated, at)
	})
	.map_err(incoherent)
}

/// Bloqueo automático (o reinicio de uno vigente) de `ip` por `alert_id`.
pub(super) fn ip_blocked(
	ip: &ClientIp,
	alert_id: &AlertId,
	at: Timestamp,
) -> Result<AuditEvent, DomainError> {
	AuditEvent::new(NewAuditEvent {
		ip: Some(*ip),
		alert_id: Some(alert_id.clone()),
		..NewAuditEvent::of(AuditEventKind::IpBlocked, at)
	})
	.map_err(incoherent)
}

pub(super) fn ip_unblocked(
	ip: &ClientIp,
	admin: &AdministratorId,
	at: Timestamp,
) -> Result<AuditEvent, DomainError> {
	AuditEvent::new(NewAuditEvent {
		ip: Some(*ip),
		actor: Some(EventActor::Administrator(admin.clone())),
		..NewAuditEvent::of(AuditEventKind::IpUnblocked, at)
	})
	.map_err(incoherent)
}

/// Fin por expiración: el instante es el de la expiración, no el del cierre.
pub(super) fn ip_block_expired(ip: &ClientIp, at: Timestamp) -> Result<AuditEvent, DomainError> {
	AuditEvent::new(NewAuditEvent {
		ip: Some(*ip),
		..NewAuditEvent::of(AuditEventKind::IpBlockExpired, at)
	})
	.map_err(incoherent)
}

pub(super) fn webhook_outcome(
	alert_id: &AlertId,
	confirmed: bool,
	at: Timestamp,
) -> Result<AuditEvent, DomainError> {
	let kind = if confirmed {
		AuditEventKind::WebhookConfirmed
	} else {
		AuditEventKind::WebhookFailed
	};
	AuditEvent::new(NewAuditEvent {
		alert_id: Some(alert_id.clone()),
		..NewAuditEvent::of(kind, at)
	})
	.map_err(incoherent)
}

/// La consulta de la auditoría (FR-086): solo el administrador y el
/// instante; no se copian los valores de los filtros.
pub(super) fn audit_queried(
	admin: &AdministratorId,
	at: Timestamp,
) -> Result<AuditEvent, DomainError> {
	AuditEvent::new(NewAuditEvent {
		actor: Some(EventActor::Administrator(admin.clone())),
		..NewAuditEvent::of(AuditEventKind::AuditQueried, at)
	})
	.map_err(incoherent)
}

fn kind_of(kind: StreamAuditKind) -> AuditEventKind {
	match kind {
		StreamAuditKind::Created => AuditEventKind::StreamCreated,
		StreamAuditKind::Updated => AuditEventKind::StreamUpdated,
		StreamAuditKind::Deleted => AuditEventKind::StreamDeleted,
		StreamAuditKind::Paused => AuditEventKind::StreamPaused,
		StreamAuditKind::Resumed => AuditEventKind::StreamResumed,
		StreamAuditKind::Disabled => AuditEventKind::StreamDisabled,
		StreamAuditKind::Verified => AuditEventKind::StreamVerified,
		StreamAuditKind::SetDiscardedStreamNotEnabled => {
			AuditEventKind::SetDiscardedStreamNotEnabled
		}
		StreamAuditKind::SetDiscardedEmissionExhausted => {
			AuditEventKind::SetDiscardedEmissionExhausted
		}
		StreamAuditKind::SetPushDelivered => AuditEventKind::SetDelivered,
		StreamAuditKind::SetPollAcknowledged => AuditEventKind::SetAcknowledged,
		StreamAuditKind::SetDiscardedPushWindow => AuditEventKind::SetDiscardedPushWindow,
		StreamAuditKind::SetDiscardedPollWindow => AuditEventKind::SetDiscardedPollWindow,
		StreamAuditKind::SetReceiverError => AuditEventKind::SetReceiverError,
	}
}

/// Traduce el evento del puerto de streams al de la auditoría propia. Un
/// evento de SET sin `jti` válido (o uno de stream con `jti`) no tiene la
/// forma de su tipo y se rechaza.
pub(super) fn from_stream_event(event: &StreamAuditEvent) -> Result<AuditEvent, DomainError> {
	let actor = match &event.actor {
		AuditActor::Client(client) => Some(EventActor::Client(client.clone())),
		AuditActor::Administrator(admin) => Some(EventActor::Administrator(admin.clone())),
		AuditActor::Context(name) => Some(EventActor::context(name).map_err(incoherent)?),
		AuditActor::System => None,
	};
	let jti = event
		.jti
		.as_deref()
		.map(Jti::parse)
		.transpose()
		.map_err(incoherent)?;
	AuditEvent::new(NewAuditEvent {
		kind: kind_of(event.kind),
		at: event.at,
		actor,
		alert_id: None,
		ip: None,
		client_id: Some(event.client_id.clone()),
		jti,
	})
	.map_err(incoherent)
}

/// Registro de la auditoría propia **tras confirmar** el hecho. Implementa
/// [`StreamAuditTrail`]: es el adaptador real que sustituye al destino que no
/// guardaba nada (FR-068).
pub struct AuditRecorder {
	log: Arc<dyn AuditEventLog>,
}

impl AuditRecorder {
	pub fn new(log: Arc<dyn AuditEventLog>) -> Self {
		Self { log }
	}

	/// Registra un evento ya construido.
	pub(super) async fn record_event(&self, event: &AuditEvent) -> Result<(), DomainError> {
		self.log.append(event).await
	}
}

#[async_trait]
impl StreamAuditTrail for AuditRecorder {
	async fn record(&self, event: StreamAuditEvent) -> Result<(), DomainError> {
		self.log.append(&from_stream_event(&event)?).await
	}
}

#[cfg(test)]
mod tests {
	use super::*;
	use crate::audit_and_security::domain::ClientId;

	fn at() -> Timestamp {
		Timestamp::from_epoch_secs(1_800_000_000)
	}

	fn client() -> ClientId {
		ClientId::parse("app-fletes").unwrap()
	}

	fn event(kind: StreamAuditKind, actor: AuditActor, jti: Option<&str>) -> StreamAuditEvent {
		StreamAuditEvent {
			kind,
			at: at(),
			actor,
			client_id: client(),
			jti: jti.map(str::to_owned),
		}
	}

	// FR-068: cada tipo del puerto de streams tiene su tipo de auditoría
	#[test]
	fn every_stream_audit_kind_maps_to_its_own_audit_kind() {
		use StreamAuditKind::*;
		let all = [
			(Created, "stream_created", false),
			(Updated, "stream_updated", false),
			(Deleted, "stream_deleted", false),
			(Paused, "stream_paused", false),
			(Resumed, "stream_resumed", false),
			(Disabled, "stream_disabled", false),
			(Verified, "stream_verified", false),
			(
				SetDiscardedStreamNotEnabled,
				"set_discarded_stream_not_enabled",
				true,
			),
			(
				SetDiscardedEmissionExhausted,
				"set_discarded_emission_exhausted",
				true,
			),
			(SetPushDelivered, "set_delivered", true),
			(SetPollAcknowledged, "set_acknowledged", true),
			(SetDiscardedPushWindow, "set_discarded_push_window", true),
			(SetDiscardedPollWindow, "set_discarded_poll_window", true),
			(SetReceiverError, "set_receiver_error", true),
		];
		for (kind, name, with_jti) in all {
			let source = event(kind, AuditActor::System, with_jti.then_some("s-1"));
			let audit = from_stream_event(&source).unwrap();
			assert_eq!(audit.kind().as_str(), name);
			assert_eq!(audit.at(), at());
			assert_eq!(audit.client_id(), Some(&client()));
			assert_eq!(audit.jti().is_some(), with_jti);
		}
	}

	// FR-069: el actor es el cliente, el administrador o el contexto; «ninguno»
	// cuando decidió el servicio
	#[test]
	fn the_actor_is_translated_or_absent() {
		let by = |actor| from_stream_event(&event(StreamAuditKind::Created, actor, None)).unwrap();
		assert_eq!(by(AuditActor::System).actor(), None);
		assert_eq!(
			by(AuditActor::Client(client())).actor(),
			Some(&EventActor::Client(client()))
		);
		let admin = AdministratorId::parse("admin-1").unwrap();
		assert_eq!(
			by(AuditActor::Administrator(admin.clone())).actor(),
			Some(&EventActor::Administrator(admin))
		);
		assert_eq!(
			by(AuditActor::Context("client-registry")).actor(),
			Some(&EventActor::Context("client-registry".into()))
		);
	}

	#[test]
	fn an_event_without_the_shape_of_its_kind_is_rejected() {
		// SET sin jti
		let no_jti = event(StreamAuditKind::SetPushDelivered, AuditActor::System, None);
		assert!(from_stream_event(&no_jti).is_err());
		// stream con jti
		let extra = event(StreamAuditKind::Created, AuditActor::System, Some("s-1"));
		assert!(from_stream_event(&extra).is_err());
		// contexto con un nombre que no es un identificador
		let bad = event(
			StreamAuditKind::Paused,
			AuditActor::Context("Cliente Raro"),
			None,
		);
		assert!(from_stream_event(&bad).is_err());
	}

	#[test]
	fn the_error_never_echoes_the_values() {
		let bad = event(
			StreamAuditKind::SetPushDelivered,
			AuditActor::System,
			Some("jti con espacios y secreto"),
		);
		let error = from_stream_event(&bad).unwrap_err().to_string();
		assert!(!error.contains("secreto"));
	}
}
