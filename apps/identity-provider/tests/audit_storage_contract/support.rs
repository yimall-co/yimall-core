//! Constructores de objetos de dominio para la suite de contrato. Solo usa
//! la API pública del crate.

use identity_provider::audit_and_security::application::ports::{
	CentralEventQueries, EventFilter, UnitOfWork,
};
use identity_provider::audit_and_security::domain::{
	Alert, AlertId, AlertSubject, CentralEvent, ClientId, ClientIp, DetectionType, EventType, Kid,
	NewCentralEvent, OperationalFailureKind, OriginContext, Subject,
};
use identity_provider::outbox::EventId;
use identity_provider::shared_kernel::Timestamp;
use serde_json::json;

pub const SUB_A: &str = "7f3c2a10-1b2c-4d3e-8f4a-5b6c7d8e9f00";
pub const SUB_B: &str = "11111111-2222-4333-8444-555555555555";

pub fn ts(secs: i64) -> Timestamp {
	Timestamp::from_epoch_secs(secs)
}

/// Identificador de evento de origen determinista.
pub fn event_id(n: u64) -> EventId {
	EventId::parse(&format!("00000000-0000-4000-8000-{n:012x}")).expect("id de prueba")
}

/// Evento mínimo del origen `origin`, sin campos opcionales.
pub fn event(
	n: u64,
	origin: OriginContext,
	kind: &str,
	occurred_at: i64,
	stored_at: i64,
) -> CentralEvent {
	CentralEvent::register(
		NewCentralEvent {
			source_event_id: event_id(n),
			origin,
			event_type: EventType::parse(kind).expect("tipo"),
			subject: None,
			client_id: None,
			ip: None,
			occurred_at: ts(occurred_at),
			payload: json!({"n": n}),
		},
		ts(stored_at),
	)
}

/// Variante con `sub`, `client_id` e IP.
pub fn full_event(
	n: u64,
	origin: OriginContext,
	kind: &str,
	sub: &str,
	client: &str,
	occurred_at: i64,
) -> CentralEvent {
	CentralEvent::register(
		NewCentralEvent {
			source_event_id: event_id(n),
			origin,
			event_type: EventType::parse(kind).expect("tipo"),
			subject: Some(Subject::parse(sub).expect("sub")),
			client_id: Some(ClientId::parse(client).expect("client_id")),
			ip: Some(ClientIp::parse("203.0.113.7").expect("ip")),
			occurred_at: ts(occurred_at),
			payload: json!({"n": n, "nested": {"a": [1, 2, 3]}}),
		},
		ts(occurred_at + 5),
	)
}

/// Guarda los eventos en una transacción.
pub async fn store(uow: &dyn UnitOfWork, events: &[CentralEvent]) {
	let mut tx = uow.begin().await.expect("transacción");
	for event in events {
		assert!(
			tx.central_events()
				.insert_if_absent(event)
				.await
				.expect("insertar"),
			"el evento {} ya existía",
			event.source_event_id().as_str()
		);
	}
	tx.commit().await.expect("confirmar");
}

/// Todos los eventos de la primera página sin filtros.
pub async fn first_page(queries: &dyn CentralEventQueries) -> Vec<CentralEvent> {
	queries
		.search(&EventFilter::default(), 1)
		.await
		.expect("consulta")
		.events
}

/// `sub` determinista número `n`.
pub fn sub_n(n: u32) -> String {
	format!("00000000-0000-4000-8000-{n:012x}")
}

/// Fallo de inicio de sesión (`login_failed`, `authentication`) de `sub`
/// desde `ip`; `None` omite el campo.
pub fn failure(n: u64, sub: Option<&str>, ip: Option<&str>, occurred_at: i64) -> CentralEvent {
	CentralEvent::register(
		NewCentralEvent {
			source_event_id: event_id(n),
			origin: OriginContext::Authentication,
			event_type: EventType::parse("login_failed").expect("tipo"),
			subject: sub.map(|s| Subject::parse(s).expect("sub")),
			client_id: None,
			ip: ip.map(|i| ClientIp::parse(i).expect("ip")),
			occurred_at: ts(occurred_at),
			payload: json!({"n": n}),
		},
		ts(occurred_at),
	)
}

pub fn alert_id(n: u64) -> AlertId {
	AlertId::parse(&format!("00000000-0000-4000-8000-{n:012x}")).expect("id de alerta")
}

/// Alerta de umbral `IpManyAccounts` para `ip` o `AccountManyIps` para
/// `sub`, creada en `at`.
pub fn threshold_alert(n: u64, subject: AlertSubject, at: i64) -> Alert {
	let (detection, distinct) = match subject {
		AlertSubject::Ip(_) => (DetectionType::IpManyAccounts, 20),
		_ => (DetectionType::AccountManyIps, 10),
	};
	Alert::raise_threshold(alert_id(n), detection, subject, 55, distinct + 1, ts(at))
		.expect("alerta de umbral")
}

pub fn ip_subject(ip: &str) -> AlertSubject {
	AlertSubject::Ip(ClientIp::parse(ip).expect("ip"))
}

pub fn sub_subject(sub: &str) -> AlertSubject {
	AlertSubject::Account(Subject::parse(sub).expect("sub"))
}

pub fn reuse_alert(n: u64, client: &str, at: i64) -> Alert {
	Alert::raise_fact(
		alert_id(n),
		DetectionType::CredentialReuse,
		AlertSubject::Client(ClientId::parse(client).expect("client_id")),
		None,
		ts(at),
	)
	.expect("alerta por hecho")
}

pub fn operational_alert(n: u64, kid: &str, kind: OperationalFailureKind, at: i64) -> Alert {
	Alert::raise_fact(
		alert_id(n),
		DetectionType::OperationalFailure,
		AlertSubject::Key(Kid::parse(kid).expect("kid")),
		Some(kind),
		ts(at),
	)
	.expect("alerta operativa")
}

/// Guarda alertas en una transacción.
pub async fn store_alerts(uow: &dyn UnitOfWork, alerts: &[Alert]) {
	let mut tx = uow.begin().await.expect("transacción");
	for alert in alerts {
		tx.alerts().insert(alert).await.expect("insertar alerta");
	}
	tx.commit().await.expect("confirmar");
}
