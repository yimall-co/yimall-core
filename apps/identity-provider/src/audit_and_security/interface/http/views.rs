//! Proyección JSON de la copia central para la API de administración.

use serde_json::{Map, Value, json};

use crate::audit_and_security::application::ports::PAGE_SIZE;
use crate::audit_and_security::application::{
	PollOutcome, QueriedAlerts, QueriedAuditEvents, QueriedIpBlocks, QueriedPage,
	TransmitterMetadata,
};
use crate::audit_and_security::domain::{
	Alert, AlertSubject, AuditEvent, CentralEvent, DeliveryMethod, IpBlock, SignalType, Stream,
	StreamStatus,
};

/// Un evento: columnas comunes más la carga opaca del origen. Los instantes
/// van en segundos desde la época Unix, como en las demás APIs.
fn event(event: &CentralEvent) -> Value {
	let mut out = Map::new();
	out.insert(
		"source_event_id".into(),
		event.source_event_id().as_str().into(),
	);
	out.insert("source_context".into(), event.origin().as_str().into());
	out.insert("event_type".into(), event.event_type().as_str().into());
	if let Some(sub) = event.subject() {
		out.insert("sub".into(), sub.as_str().into());
	}
	if let Some(client_id) = event.client_id() {
		out.insert("client_id".into(), client_id.as_str().into());
	}
	if let Some(ip) = event.ip() {
		out.insert("ip".into(), ip.to_string().into());
	}
	out.insert(
		"occurred_at".into(),
		event.occurred_at().epoch_secs().into(),
	);
	out.insert("stored_at".into(), event.stored_at().epoch_secs().into());
	out.insert("payload".into(), event.payload().clone());
	Value::Object(out)
}

/// `{"events": [...], "page": n, "page_size": 100, "has_more": bool}`.
pub(super) fn page(queried: &QueriedPage) -> Value {
	json!({
		"events": queried.result.events.iter().map(event).collect::<Vec<_>>(),
		"page": queried.page,
		"page_size": PAGE_SIZE,
		"has_more": queried.result.has_more,
	})
}

/// Una alerta (FR-017): id, tipo, sujeto (objeto con la clave que aplica),
/// instante y, en las de umbral, ventana, umbral y conteos observados. Los
/// instantes van en segundos desde la época Unix.
fn alert(alert: &Alert) -> Value {
	let subject_key = match alert.subject() {
		AlertSubject::Ip(_) => "ip",
		AlertSubject::Account(_) => "sub",
		AlertSubject::Client(_) => "client_id",
		AlertSubject::Key(_) => "kid",
	};
	let mut out = Map::new();
	out.insert("id".into(), alert.id().as_str().into());
	out.insert("type".into(), alert.detection().as_str().into());
	out.insert(
		"subject".into(),
		json!({ subject_key: alert.subject().value() }),
	);
	if let Some(window) = alert.window() {
		out.insert("window_start".into(), window.start().epoch_secs().into());
		out.insert("window_end".into(), window.end().epoch_secs().into());
	}
	if let Some(evidence) = alert.evidence() {
		out.insert(
			"threshold".into(),
			json!({
				"failures": evidence.threshold_failures,
				"distinct": evidence.threshold_distinct,
			}),
		);
		out.insert(
			"observed".into(),
			json!({
				"failures": evidence.observed_failures,
				"distinct": evidence.observed_distinct,
			}),
		);
	}
	out.insert("occurred_at".into(), alert.raised_at().epoch_secs().into());
	Value::Object(out)
}

/// `{"alerts": [...], "page": n, "page_size": 100, "has_more": bool}`.
pub(super) fn alerts_page(queried: &QueriedAlerts) -> Value {
	json!({
		"alerts": queried.result.alerts.iter().map(alert).collect::<Vec<_>>(),
		"page": queried.page,
		"page_size": PAGE_SIZE,
		"has_more": queried.result.has_more,
	})
}

/// Un evento de auditoría propia (FR-069): tipo, instante, actor cuando lo
/// hay (`{"type": …, "id": …}`) y los identificadores del objeto que
/// correspondan (`alert_id`, `ip`, `client_id`, `jti`). Instantes en segundos
/// Unix. Nunca lleva secretos ni valores de tokens.
fn audit_event(event: &AuditEvent) -> Value {
	let mut out = Map::new();
	out.insert("type".into(), event.kind().as_str().into());
	out.insert("occurred_at".into(), event.at().epoch_secs().into());
	if let Some(actor) = event.actor() {
		out.insert(
			"actor".into(),
			json!({"type": actor.kind_name(), "id": actor.value()}),
		);
	}
	if let Some(alert_id) = event.alert_id() {
		out.insert("alert_id".into(), alert_id.as_str().into());
	}
	if let Some(ip) = event.ip() {
		out.insert("ip".into(), ip.to_string().into());
	}
	if let Some(client_id) = event.client_id() {
		out.insert("client_id".into(), client_id.as_str().into());
	}
	if let Some(jti) = event.jti() {
		out.insert("jti".into(), jti.as_str().into());
	}
	Value::Object(out)
}

/// `{"events": [...], "page": n, "page_size": 100, "has_more": bool}`.
pub(super) fn audit_page(queried: &QueriedAuditEvents) -> Value {
	json!({
		"events": queried.result.events.iter().map(audit_event).collect::<Vec<_>>(),
		"page": queried.page,
		"page_size": PAGE_SIZE,
		"has_more": queried.result.has_more,
	})
}

/// Un bloqueo (FR-026): IP, alerta de origen, inicio, expiración prevista y,
/// si terminó, instante y causa (`expired` | `unblocked`). Instantes en
/// segundos Unix.
fn ip_block(block: &IpBlock) -> Value {
	let mut out = Map::new();
	out.insert("ip".into(), block.ip().to_string().into());
	out.insert("alert_id".into(), block.alert_id().as_str().into());
	out.insert("started_at".into(), block.started_at().epoch_secs().into());
	out.insert("expires_at".into(), block.expires_at().epoch_secs().into());
	if let Some(end) = block.ended() {
		out.insert("ended_at".into(), end.at.epoch_secs().into());
		out.insert("end_cause".into(), end.cause.as_str().into());
	}
	Value::Object(out)
}

/// `{"blocks": [...], "page": n, "page_size": 100, "has_more": bool}`.
pub(super) fn ip_blocks_page(queried: &QueriedIpBlocks) -> Value {
	json!({
		"blocks": queried.result.blocks.iter().map(ip_block).collect::<Vec<_>>(),
		"page": queried.page,
		"page_size": PAGE_SIZE,
		"has_more": queried.result.has_more,
	})
}

/// Configuración de un stream (SSF 1.0): `stream_id` (el `client_id`: hay uno
/// por cliente), `iss` y el endpoint de poll solo si el transmisor está
/// configurado, `aud`, `delivery`, `events_supported`, `events_requested` y
/// `events_delivered` (FR-046). Con `with_status`, también `status` (vista
/// del administrador, FR-047).
pub(super) fn stream(
	stream: &Stream,
	transmitter: Option<&TransmitterMetadata>,
	with_status: bool,
) -> Value {
	let mut out = Map::new();
	out.insert("stream_id".into(), stream.client_id().as_str().into());
	if let Some(transmitter) = transmitter {
		out.insert("iss".into(), transmitter.issuer.clone().into());
	}
	out.insert("aud".into(), stream.client_id().as_str().into());
	let mut delivery = Map::new();
	delivery.insert("method".into(), stream.delivery().method().urn().into());
	let endpoint = match stream.delivery().method() {
		DeliveryMethod::Push => stream.delivery().endpoint().map(|e| e.as_str().to_owned()),
		DeliveryMethod::Poll => transmitter.map(|t| t.poll_endpoint.clone()),
	};
	if let Some(endpoint) = endpoint {
		delivery.insert("endpoint_url".into(), endpoint.into());
	}
	out.insert("delivery".into(), Value::Object(delivery));
	out.insert(
		"events_supported".into(),
		SignalType::ALL.iter().map(SignalType::uri).collect(),
	);
	out.insert(
		"events_requested".into(),
		stream.requested().as_slice().to_vec().into(),
	);
	out.insert(
		"events_delivered".into(),
		stream
			.delivered_events()
			.iter()
			.map(SignalType::uri)
			.collect(),
	);
	if with_status {
		out.insert("status".into(), stream.status().as_str().into());
	}
	Value::Object(out)
}

/// Estado del stream para `/ssf/status`.
pub(super) fn status(client_id: &str, status: StreamStatus) -> Value {
	json!({"stream_id": client_id, "status": status.as_str()})
}

/// Respuesta del poll (RFC 8936): `sets` es un objeto `jti -> JWS`.
pub(super) fn poll(outcome: &PollOutcome) -> Value {
	let sets: Map<String, Value> = outcome
		.sets
		.iter()
		.map(|(jti, jws)| (jti.clone(), Value::from(jws.as_str())))
		.collect();
	json!({"sets": sets, "moreAvailable": outcome.more_available})
}
