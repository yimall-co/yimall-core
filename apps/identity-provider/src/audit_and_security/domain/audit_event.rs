//! Evento de auditoría propia del servicio de seguridad (US-022, FR-068,
//! FR-069, BR-019).
//!
//! Es inmutable: se registra y se lee, nunca se modifica ni se borra, y se
//! conserva indefinidamente (NFR-007). No lleva secretos ni valores de
//! tokens: solo el tipo, el instante, el actor cuando lo hay y los
//! identificadores del objeto afectado (id de alerta, IP, `client_id` o `jti`).

use super::{AdministratorId, AlertId, ClientId, ClientIp, InvalidValue, Jti};
use crate::shared_kernel::Timestamp;

const MAX_CONTEXT_LEN: usize = 64;

/// Qué ocurrió (lista cerrada de FR-068 más la consulta de FR-086).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AuditEventKind {
	AlertCreated,
	WebhookFailed,
	WebhookConfirmed,
	IpBlocked,
	IpUnblocked,
	IpBlockExpired,
	StreamCreated,
	StreamUpdated,
	StreamDeleted,
	StreamPaused,
	StreamResumed,
	/// Pasó a `disabled` (por el cliente o por el administrador).
	StreamDisabled,
	StreamVerified,
	/// SET entregado: push confirmado con 202 (FR-058).
	SetDelivered,
	/// SET entregado: poll reconocido por el cliente (FR-061).
	SetAcknowledged,
	SetDiscardedPushWindow,
	SetDiscardedPollWindow,
	SetDiscardedStreamNotEnabled,
	SetDiscardedEmissionExhausted,
	/// El cliente informó por poll que no pudo procesar un SET (`setErrs`).
	SetReceiverError,
	/// El administrador consultó esta auditoría (FR-086).
	AuditQueried,
}

/// A qué objeto se refiere un tipo de evento: fija qué identificadores son
/// obligatorios (y cuáles no pueden estar).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ObjectClass {
	Alert,
	Ip,
	Client,
	Set,
	Nothing,
}

impl AuditEventKind {
	pub const ALL: [AuditEventKind; 21] = [
		Self::AlertCreated,
		Self::WebhookFailed,
		Self::WebhookConfirmed,
		Self::IpBlocked,
		Self::IpUnblocked,
		Self::IpBlockExpired,
		Self::StreamCreated,
		Self::StreamUpdated,
		Self::StreamDeleted,
		Self::StreamPaused,
		Self::StreamResumed,
		Self::StreamDisabled,
		Self::StreamVerified,
		Self::SetDelivered,
		Self::SetAcknowledged,
		Self::SetDiscardedPushWindow,
		Self::SetDiscardedPollWindow,
		Self::SetDiscardedStreamNotEnabled,
		Self::SetDiscardedEmissionExhausted,
		Self::SetReceiverError,
		Self::AuditQueried,
	];

	/// Nombre estable para la API y la persistencia.
	pub fn as_str(&self) -> &'static str {
		match self {
			Self::AlertCreated => "alert_created",
			Self::WebhookFailed => "webhook_failed",
			Self::WebhookConfirmed => "webhook_confirmed",
			Self::IpBlocked => "ip_blocked",
			Self::IpUnblocked => "ip_unblocked",
			Self::IpBlockExpired => "ip_block_expired",
			Self::StreamCreated => "stream_created",
			Self::StreamUpdated => "stream_updated",
			Self::StreamDeleted => "stream_deleted",
			Self::StreamPaused => "stream_paused",
			Self::StreamResumed => "stream_resumed",
			Self::StreamDisabled => "stream_disabled",
			Self::StreamVerified => "stream_verified",
			Self::SetDelivered => "set_delivered",
			Self::SetAcknowledged => "set_acknowledged",
			Self::SetDiscardedPushWindow => "set_discarded_push_window",
			Self::SetDiscardedPollWindow => "set_discarded_poll_window",
			Self::SetDiscardedStreamNotEnabled => "set_discarded_stream_not_enabled",
			Self::SetDiscardedEmissionExhausted => "set_discarded_emission_exhausted",
			Self::SetReceiverError => "set_receiver_error",
			Self::AuditQueried => "audit_queried",
		}
	}

	pub fn parse(raw: &str) -> Result<Self, InvalidValue> {
		Self::ALL
			.into_iter()
			.find(|kind| kind.as_str() == raw)
			.ok_or_else(|| InvalidValue::new("audit_event_type"))
	}

	fn object_class(&self) -> ObjectClass {
		match self {
			Self::AlertCreated | Self::WebhookFailed | Self::WebhookConfirmed => ObjectClass::Alert,
			Self::IpBlocked | Self::IpUnblocked | Self::IpBlockExpired => ObjectClass::Ip,
			Self::StreamCreated
			| Self::StreamUpdated
			| Self::StreamDeleted
			| Self::StreamPaused
			| Self::StreamResumed
			| Self::StreamDisabled
			| Self::StreamVerified => ObjectClass::Client,
			Self::SetDelivered
			| Self::SetAcknowledged
			| Self::SetDiscardedPushWindow
			| Self::SetDiscardedPollWindow
			| Self::SetDiscardedStreamNotEnabled
			| Self::SetDiscardedEmissionExhausted
			| Self::SetReceiverError => ObjectClass::Set,
			Self::AuditQueried => ObjectClass::Nothing,
		}
	}
}

/// Quién lo hizo (FR-069): el cliente, el administrador o el contexto que
/// avisa. «Ningún actor» se representa como `None` en el evento.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EventActor {
	Client(ClientId),
	Administrator(AdministratorId),
	/// Contexto que avisa (p. ej. `client-registry`).
	Context(String),
}

impl EventActor {
	/// Contexto que avisa: minúsculas, dígitos y guiones.
	pub fn context(name: &str) -> Result<Self, InvalidValue> {
		let valid = !name.is_empty()
			&& name.len() <= MAX_CONTEXT_LEN
			&& name
				.bytes()
				.all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-');
		if valid {
			Ok(Self::Context(name.to_owned()))
		} else {
			Err(InvalidValue::new("actor"))
		}
	}

	/// Clase del actor para la persistencia: `client`, `administrator` o
	/// `context`.
	pub fn kind_name(&self) -> &'static str {
		match self {
			Self::Client(_) => "client",
			Self::Administrator(_) => "administrator",
			Self::Context(_) => "context",
		}
	}

	pub fn value(&self) -> &str {
		match self {
			Self::Client(id) => id.as_str(),
			Self::Administrator(id) => id.as_str(),
			Self::Context(name) => name,
		}
	}

	/// Rehidratación desde la clase y el valor persistidos.
	pub fn restore(kind: &str, value: &str) -> Result<Self, InvalidValue> {
		match kind {
			"client" => Ok(Self::Client(ClientId::parse(value)?)),
			"administrator" => Ok(Self::Administrator(AdministratorId::parse(value)?)),
			"context" => Self::context(value),
			_ => Err(InvalidValue::new("actor")),
		}
	}
}

/// Datos de un evento a registrar o rehidratar.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewAuditEvent {
	pub kind: AuditEventKind,
	pub at: Timestamp,
	pub actor: Option<EventActor>,
	pub alert_id: Option<AlertId>,
	pub ip: Option<ClientIp>,
	pub client_id: Option<ClientId>,
	pub jti: Option<Jti>,
}

impl NewAuditEvent {
	/// Un evento sin actor ni identificadores, para completar con la
	/// sintaxis de actualización de estructura.
	pub fn of(kind: AuditEventKind, at: Timestamp) -> Self {
		Self {
			kind,
			at,
			actor: None,
			alert_id: None,
			ip: None,
			client_id: None,
			jti: None,
		}
	}
}

/// Un evento de auditoría. Inmutable: no hay ninguna operación que cambie
/// sus campos (BR-019, NFR-007).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AuditEvent {
	kind: AuditEventKind,
	at: Timestamp,
	actor: Option<EventActor>,
	alert_id: Option<AlertId>,
	ip: Option<ClientIp>,
	client_id: Option<ClientId>,
	jti: Option<Jti>,
}

impl AuditEvent {
	/// Registra o rehidrata un evento. Exige la **forma** de su tipo: los
	/// identificadores del objeto que le corresponden (FR-069) y ninguno
	/// ajeno; el bloqueo de IP admite además la alerta que lo originó, y la
	/// consulta de la auditoría exige al administrador como actor (FR-086).
	/// No valida políticas vigentes.
	pub fn new(new: NewAuditEvent) -> Result<Self, InvalidValue> {
		let NewAuditEvent {
			kind,
			at,
			actor,
			alert_id,
			ip,
			client_id,
			jti,
		} = new;
		let has = (
			alert_id.is_some(),
			ip.is_some(),
			client_id.is_some(),
			jti.is_some(),
		);
		let shaped = match kind.object_class() {
			ObjectClass::Alert => has == (true, false, false, false),
			ObjectClass::Ip => {
				let alert_allowed = kind == AuditEventKind::IpBlocked;
				has.1 && !has.2 && !has.3 && (alert_allowed || !has.0)
			}
			ObjectClass::Client => has == (false, false, true, false),
			ObjectClass::Set => has == (false, false, true, true),
			ObjectClass::Nothing => has == (false, false, false, false),
		};
		let actor_ok = kind != AuditEventKind::AuditQueried
			|| matches!(actor, Some(EventActor::Administrator(_)));
		if shaped && actor_ok {
			Ok(Self {
				kind,
				at,
				actor,
				alert_id,
				ip,
				client_id,
				jti,
			})
		} else {
			Err(InvalidValue::new("audit_event"))
		}
	}

	pub fn kind(&self) -> AuditEventKind {
		self.kind
	}

	pub fn at(&self) -> Timestamp {
		self.at
	}

	pub fn actor(&self) -> Option<&EventActor> {
		self.actor.as_ref()
	}

	pub fn alert_id(&self) -> Option<&AlertId> {
		self.alert_id.as_ref()
	}

	pub fn ip(&self) -> Option<&ClientIp> {
		self.ip.as_ref()
	}

	pub fn client_id(&self) -> Option<&ClientId> {
		self.client_id.as_ref()
	}

	pub fn jti(&self) -> Option<&Jti> {
		self.jti.as_ref()
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	fn at() -> Timestamp {
		Timestamp::from_epoch_secs(1_800_000_000)
	}

	fn alert() -> AlertId {
		AlertId::parse("00000000-0000-4000-8000-000000000001").unwrap()
	}

	fn ip() -> ClientIp {
		ClientIp::parse("203.0.113.7").unwrap()
	}

	fn client() -> ClientId {
		ClientId::parse("app-fletes").unwrap()
	}

	fn jti() -> Jti {
		Jti::parse("s-1").unwrap()
	}

	fn admin() -> EventActor {
		EventActor::Administrator(AdministratorId::parse("admin-1").unwrap())
	}

	// FR-068: la lista de tipos es cerrada y cada nombre se parsea de vuelta
	#[test]
	fn every_kind_round_trips_through_its_stable_name() {
		let mut names: Vec<&str> = AuditEventKind::ALL
			.iter()
			.map(AuditEventKind::as_str)
			.collect();
		for kind in AuditEventKind::ALL {
			assert_eq!(AuditEventKind::parse(kind.as_str()), Ok(kind));
		}
		names.sort_unstable();
		names.dedup();
		assert_eq!(names.len(), 21, "nombres únicos");
		assert!(AuditEventKind::parse("alert-created").is_err());
		assert!(AuditEventKind::parse("").is_err());
	}

	// FR-069: cada tipo exige los identificadores de su objeto
	#[test]
	fn each_kind_requires_the_identifiers_of_its_object() {
		let ok = |kind, f: &dyn Fn(&mut NewAuditEvent)| {
			let mut new = NewAuditEvent::of(kind, at());
			f(&mut new);
			AuditEvent::new(new).is_ok()
		};
		assert!(ok(AuditEventKind::AlertCreated, &|n| n.alert_id =
			Some(alert())));
		assert!(ok(AuditEventKind::WebhookFailed, &|n| n.alert_id =
			Some(alert())));
		assert!(ok(AuditEventKind::IpUnblocked, &|n| n.ip = Some(ip())));
		assert!(ok(AuditEventKind::StreamCreated, &|n| n.client_id =
			Some(client())));
		assert!(ok(AuditEventKind::SetDelivered, &|n| {
			n.client_id = Some(client());
			n.jti = Some(jti());
		}));
		assert!(ok(AuditEventKind::AuditQueried, &|n| n.actor = Some(admin())));
		// sin su identificador, no
		for kind in AuditEventKind::ALL {
			if kind != AuditEventKind::AuditQueried {
				assert!(!ok(kind, &|_| {}), "{kind:?} sin identificadores");
			}
		}
	}

	#[test]
	fn identifiers_of_another_object_are_rejected() {
		let mut new = NewAuditEvent::of(AuditEventKind::StreamCreated, at());
		new.client_id = Some(client());
		new.ip = Some(ip());
		assert!(AuditEvent::new(new).is_err());
		let mut new = NewAuditEvent::of(AuditEventKind::SetDelivered, at());
		new.client_id = Some(client());
		assert!(AuditEvent::new(new).is_err(), "un SET exige su jti");
		let mut new = NewAuditEvent::of(AuditEventKind::IpUnblocked, at());
		new.ip = Some(ip());
		new.alert_id = Some(alert());
		assert!(AuditEvent::new(new).is_err());
	}

	// El bloqueo automático admite la alerta que lo originó
	#[test]
	fn an_automatic_block_may_carry_its_alert() {
		let mut new = NewAuditEvent::of(AuditEventKind::IpBlocked, at());
		new.ip = Some(ip());
		new.alert_id = Some(alert());
		let event = AuditEvent::new(new).unwrap();
		assert_eq!(event.alert_id(), Some(&alert()));
		assert_eq!(event.actor(), None);
	}

	// FR-086: la consulta se audita con el administrador como actor
	#[test]
	fn a_query_event_requires_the_administrator_as_actor() {
		let mut new = NewAuditEvent::of(AuditEventKind::AuditQueried, at());
		assert!(AuditEvent::new(new.clone()).is_err());
		new.actor = Some(EventActor::Client(client()));
		assert!(AuditEvent::new(new.clone()).is_err());
		new.actor = Some(admin());
		assert!(AuditEvent::new(new).is_ok());
	}

	#[test]
	fn actors_keep_their_class_and_value() {
		assert_eq!(admin().kind_name(), "administrator");
		assert_eq!(admin().value(), "admin-1");
		let context = EventActor::context("client-registry").unwrap();
		assert_eq!(context.kind_name(), "context");
		for (kind, value) in [
			("client", "app-fletes"),
			("administrator", "admin-1"),
			("context", "client-registry"),
		] {
			let actor = EventActor::restore(kind, value).unwrap();
			assert_eq!((actor.kind_name(), actor.value()), (kind, value));
		}
		for bad in ["", "Client-Registry", "con espacio", &"a".repeat(65)] {
			assert!(EventActor::context(bad).is_err(), "{bad:?}");
		}
		assert!(EventActor::restore("system", "x").is_err());
	}
}
