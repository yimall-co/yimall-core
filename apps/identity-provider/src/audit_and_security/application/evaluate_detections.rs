//! Detecciones de seguridad evaluadas al ingerir un evento (US-003 en su
//! parte de detección, US-004 y US-005; FR-009 a FR-015).
//!
//! No abre su propia transacción: corre **dentro de la transacción de la
//! ingesta**, después de guardar la copia, de modo que la copia, su marca de
//! idempotencia y las alertas se confirman o se descartan juntas (ADR-004).
//! Un evento duplicado no llega aquí (la ingesta lo descarta antes), por lo
//! que no crea alertas duplicadas (FR-015).

use super::audit_facts::alert_created;
use super::detection_rules::{DetectionRules, EventClass};
use super::ip_blocking::block_ip;
use super::ports::{EventSelector, Transaction};
use super::webhook_body::webhook_body;
use crate::audit_and_security::domain::{
	Alert, AlertId, AlertSubject, CentralEvent, DetectionType, DetectionWindow, Kid,
	WebhookDelivery,
};
use crate::outbox::EventId;
use crate::shared_kernel::{DomainError, Timestamp};

pub struct EvaluateDetections {
	rules: DetectionRules,
	/// ¿Hay webhook configurado? Si sí, cada alerta deja su entrega
	/// pendiente en la misma transacción (FR-018).
	webhook_deliveries: bool,
}

impl EvaluateDetections {
	pub fn new(rules: DetectionRules) -> Self {
		Self {
			rules,
			webhook_deliveries: false,
		}
	}

	/// Con `enabled`, cada alerta nueva crea su entrega pendiente al
	/// webhook dentro de la transacción de la ingesta (entrega fiable). Sin
	/// webhook configurado no se crea nada (FR-018, FR-022).
	pub fn with_webhook_deliveries(mut self, enabled: bool) -> Self {
		self.webhook_deliveries = enabled;
		self
	}

	pub fn rules(&self) -> &DetectionRules {
		&self.rules
	}

	/// Evalúa las detecciones que `event` puede disparar en el instante
	/// `now` y guarda las alertas resultantes en `tx` (sin confirmar). El
	/// evento ya debe estar guardado en `tx` para que la ventana lo cuente.
	pub async fn evaluate(
		&self,
		tx: &mut dyn Transaction,
		event: &CentralEvent,
		now: Timestamp,
	) -> Result<Vec<Alert>, DomainError> {
		let alert = match self.rules.classify(event) {
			EventClass::FailedLogin => return self.failed_login(tx, event, now).await,
			EventClass::CredentialReuse => event.client_id().map(|client| {
				(
					DetectionType::CredentialReuse,
					AlertSubject::Client(client.clone()),
					None,
				)
			}),
			EventClass::OperationalFailure(kind) => kid_of(event).map(|kid| {
				(
					DetectionType::OperationalFailure,
					AlertSubject::Key(kid),
					Some(kind),
				)
			}),
			EventClass::Other => None,
		};
		// Sin sujeto en el evento (`client_id` o `kid` ausentes) no hay a
		// quién señalar: la copia se guardó y no se crea alerta.
		let Some((detection, subject, kind)) = alert else {
			return Ok(Vec::new());
		};
		let alert = Alert::raise_fact(new_id()?, detection, subject, kind, now)
			.map_err(|_| DomainError::unavailable("no se pudo crear la alerta"))?;
		tx.alerts().insert(&alert).await?;
		self.react(tx, &alert, now).await?;
		Ok(vec![alert])
	}

	/// Reacciones a una alerta recién creada, **en la misma transacción**:
	/// audita su creación (FR-068), bloquea la IP de «una IP, muchas cuentas» o reinicia su bloqueo (FR-023,
	/// FR-082) y deja la entrega pendiente al webhook (FR-018). Si algo falla,
	/// la ingesta entera se descarta y se reintenta: la alerta, el bloqueo y
	/// la entrega nacen juntos o no nacen.
	async fn react(
		&self,
		tx: &mut dyn Transaction,
		alert: &Alert,
		now: Timestamp,
	) -> Result<(), DomainError> {
		// FR-068: «alerta creada», en la misma transacción que la alerta.
		tx.audit_events()
			.append(&alert_created(alert.id(), now)?)
			.await?;
		if let (DetectionType::IpManyAccounts, AlertSubject::Ip(ip)) =
			(alert.detection(), alert.subject())
		{
			block_ip(tx, ip, alert.id(), now).await?;
		}
		if self.webhook_deliveries {
			let delivery = WebhookDelivery::pending(alert.id().clone(), webhook_body(alert)?, now)
				.map_err(|_| DomainError::unavailable("no se pudo preparar el webhook"))?;
			tx.webhook_deliveries().insert(&delivery).await?;
		}
		Ok(())
	}

	/// Inicio de sesión fallido con `sub` e IP conocidos: evalúa las dos
	/// detecciones de umbral (FR-009, FR-011). Sin alguno de los dos no
	/// cuenta (FR-010).
	async fn failed_login(
		&self,
		tx: &mut dyn Transaction,
		event: &CentralEvent,
		now: Timestamp,
	) -> Result<Vec<Alert>, DomainError> {
		let (Some(sub), Some(ip)) = (event.subject(), event.ip()) else {
			return Ok(Vec::new());
		};
		let selector = self.rules.failed_login();
		let mut raised = Vec::new();
		let by_ip = AlertSubject::Ip(*ip);
		let by_account = AlertSubject::Account(sub.clone());
		for (detection, subject) in [
			(DetectionType::IpManyAccounts, by_ip),
			(DetectionType::AccountManyIps, by_account),
		] {
			if let Some(alert) = threshold_alert(tx, selector, detection, subject, now).await? {
				self.react(tx, &alert, now).await?;
				raised.push(alert);
			}
		}
		Ok(raised)
	}
}

/// Una detección de umbral para un sujeto: toma el candado del sujeto,
/// aplica la deduplicación fija (FR-014) y **después** cuenta la ventana (así
/// ve lo que confirmaron las transacciones concurrentes que lo tenían).
async fn threshold_alert(
	tx: &mut dyn Transaction,
	selector: &EventSelector,
	detection: DetectionType,
	subject: AlertSubject,
	now: Timestamp,
) -> Result<Option<Alert>, DomainError> {
	let (Some(threshold), Some(window_secs)) = (detection.threshold(), detection.window_secs())
	else {
		return Ok(None);
	};
	if let Some(last) = tx
		.alerts()
		.lock_latest_raised_at(detection, &subject)
		.await?
		&& detection.suppresses(last, now)
	{
		return Ok(None);
	}
	let window = DetectionWindow::ending_at(now, window_secs);
	let count = match &subject {
		AlertSubject::Ip(ip) => {
			tx.detection_window()
				.failures_from_ip(selector, ip, &window)
				.await?
		}
		AlertSubject::Account(sub) => {
			tx.detection_window()
				.failures_against_account(selector, sub, &window)
				.await?
		}
		AlertSubject::Client(_) | AlertSubject::Key(_) => return Ok(None),
	};
	if !threshold.is_met_by(count.failures, count.distinct) {
		return Ok(None);
	}
	let alert = Alert::raise_threshold(
		new_id()?,
		detection,
		subject,
		count.failures,
		count.distinct,
		now,
	)
	.map_err(|_| DomainError::unavailable("no se pudo crear la alerta"))?;
	tx.alerts().insert(&alert).await?;
	Ok(Some(alert))
}

/// `kid` del evento de `key-management`: clave de primer nivel de la carga.
fn kid_of(event: &CentralEvent) -> Option<Kid> {
	event
		.payload()
		.get("kid")
		.and_then(serde_json::Value::as_str)
		.and_then(|raw| Kid::parse(raw).ok())
}

fn new_id() -> Result<AlertId, DomainError> {
	let generated = EventId::generate()?;
	AlertId::parse(generated.as_str())
		.map_err(|_| DomainError::unavailable("no se pudo generar el id de la alerta"))
}

#[cfg(test)]
mod tests {
	use std::sync::{Arc, Mutex};

	use async_trait::async_trait;
	use serde_json::{Value, json};

	use super::*;
	use crate::audit_and_security::application::ports::{AlertFilter, AlertQueries, AlertSink};
	use crate::audit_and_security::application::{
		ApprovedTypes, CentralCopySubscriber, DetectionRules, IngestOutcome,
	};
	use crate::audit_and_security::domain::{AlertSubject, OperationalFailureKind, OriginContext};
	use crate::audit_and_security::infrastructure::memory::{InMemoryStore, ManualClock};
	use crate::outbox::{NewOutboxMessage, OutboxMessage};

	const T0: i64 = 1_800_000_000;
	const IP: &str = "203.0.113.7";
	const MIN: i64 = 60;

	/// Sumidero que anota las alertas y cuántas había confirmadas en el
	/// almacén cuando las recibió.
	#[derive(Clone)]
	struct RecordingSink {
		store: InMemoryStore,
		seen: Arc<Mutex<Vec<(Alert, usize)>>>,
		fail: bool,
	}

	#[async_trait]
	impl AlertSink for RecordingSink {
		async fn alert_raised(&self, alert: &Alert) -> Result<(), DomainError> {
			self.seen
				.lock()
				.unwrap()
				.push((alert.clone(), self.store.alert_count()));
			if self.fail {
				Err(DomainError::unavailable("destino caído"))
			} else {
				Ok(())
			}
		}
	}

	struct Fixture {
		store: InMemoryStore,
		clock: Arc<ManualClock>,
		sink: RecordingSink,
		auth: CentralCopySubscriber,
		authz: CentralCopySubscriber,
		keys: CentralCopySubscriber,
	}

	fn rules() -> DetectionRules {
		DetectionRules::new(
			["login_failed"],
			["code_reuse", "refresh_reuse"],
			[
				("rotation_failed", OperationalFailureKind::RotationFailure),
				("disabled_by_limit", OperationalFailureKind::LimitDisable),
			],
		)
		.unwrap()
	}

	fn fixture_with(fail_sink: bool) -> Fixture {
		let store = InMemoryStore::new();
		let clock = Arc::new(ManualClock::new(Timestamp::from_epoch_secs(T0)));
		let sink = RecordingSink {
			store: store.clone(),
			seen: Arc::default(),
			fail: fail_sink,
		};
		let evaluator = Arc::new(EvaluateDetections::new(rules()));
		let subscriber = |origin: OriginContext| {
			CentralCopySubscriber::new(
				origin,
				ApprovedTypes::documented(origin).with_extra(rules().types_for(origin)),
				Arc::new(store.clone()),
				clock.clone(),
			)
			.with_detection(evaluator.clone(), Arc::new(sink.clone()))
		};
		Fixture {
			auth: subscriber(OriginContext::Authentication),
			authz: subscriber(OriginContext::Authorization),
			keys: subscriber(OriginContext::KeyManagement),
			store,
			clock,
			sink,
		}
	}

	fn fixture() -> Fixture {
		fixture_with(false)
	}

	fn sub(n: u32) -> String {
		format!("00000000-0000-4000-8000-{n:012x}")
	}

	fn message(kind: &str, payload: Value, occurred_at: i64) -> OutboxMessage {
		OutboxMessage::from_new(
			1,
			EventId::generate().unwrap(),
			NewOutboxMessage {
				schema_version: 1,
				event_type: kind.to_owned(),
				aggregate_type: "x".to_owned(),
				aggregate_id: "x".to_owned(),
				payload,
				occurred_at: Timestamp::from_epoch_secs(occurred_at),
			},
		)
	}

	impl Fixture {
		/// Un fallo de inicio de sesión de `sub` desde `ip`, ocurrido `ago`
		/// segundos antes del reloj.
		async fn fail(&self, sub_n: u32, ip: &str, ago: i64) -> IngestOutcome {
			let now = self.clock.now_secs();
			let msg = message(
				"login_failed",
				json!({"sub": sub(sub_n), "ip": ip}),
				now - ago,
			);
			self.auth.ingest(&msg).await.unwrap()
		}

		/// `count` fallos desde `ip`, contra `accounts` cuentas distintas.
		async fn fail_many(&self, count: u32, accounts: u32, ip: &str, ago: i64) {
			for n in 0..count {
				self.fail(n % accounts, ip, ago).await;
			}
		}

		async fn alerts(&self) -> Vec<Alert> {
			self.store
				.search(&AlertFilter::default(), 1)
				.await
				.unwrap()
				.alerts
		}

		async fn alerts_of(&self, detection: DetectionType) -> Vec<Alert> {
			let mut found = self.alerts().await;
			found.retain(|alert| alert.detection() == detection);
			found
		}
	}

	impl ManualClock {
		fn now_secs(&self) -> i64 {
			use crate::audit_and_security::application::ports::Clock;
			self.now().epoch_secs()
		}
	}

	// FR-009: 50 fallos contra 20 cuentas desde una IP en 15 minutos
	#[tokio::test]
	async fn fifty_failures_against_twenty_accounts_from_one_ip_raise_an_alert() {
		let f = fixture();
		f.fail_many(49, 20, IP, 0).await;
		assert!(f.alerts().await.is_empty());
		f.fail(5, IP, 0).await;
		let alerts = f.alerts_of(DetectionType::IpManyAccounts).await;
		assert_eq!(alerts.len(), 1);
		let alert = &alerts[0];
		assert_eq!(alert.subject().value(), IP);
		let window = alert.window().unwrap();
		assert_eq!(window.end().epoch_secs() - window.start().epoch_secs(), 900);
		assert_eq!(alert.raised_at(), Timestamp::from_epoch_secs(T0));
		let evidence = alert.evidence().unwrap();
		assert_eq!(
			(evidence.observed_failures, evidence.observed_distinct),
			(50, 20)
		);
		assert_eq!(
			(evidence.threshold_failures, evidence.threshold_distinct),
			(50, 20)
		);
		// el sumidero la recibe una vez, ya confirmada
		let seen = f.sink.seen.lock().unwrap();
		assert_eq!(seen.len(), 1);
		assert_eq!(seen[0].1, 1);
	}

	// FR-009: 49 fallos / 20 cuentas y 50 fallos / 19 cuentas no alertan
	#[tokio::test]
	async fn just_below_either_threshold_there_is_no_ip_alert() {
		let a = fixture();
		a.fail_many(49, 20, IP, 0).await;
		assert!(a.alerts().await.is_empty());

		let b = fixture();
		b.fail_many(50, 19, IP, 0).await;
		assert!(b.alerts().await.is_empty());
		assert!(b.sink.seen.lock().unwrap().is_empty());
	}

	// FR-009: los fallos fuera de la ventana no cuentan; el borde cuenta
	#[tokio::test]
	async fn failures_outside_the_window_do_not_count_and_the_edge_does() {
		// 30 hace 20 minutos y 25 en los últimos 10, contra 25 cuentas
		let f = fixture();
		f.fail_many(30, 25, IP, 20 * MIN).await;
		f.fail_many(25, 25, IP, 10 * MIN).await;
		assert!(f.alerts().await.is_empty());

		// hace exactamente 900 s todavía cuenta (49 + el disparador = 50)
		let edge = fixture();
		edge.fail_many(49, 20, IP, 900).await;
		assert!(edge.alerts().await.is_empty());
		edge.fail(0, IP, 0).await;
		assert_eq!(edge.alerts().await.len(), 1);

		// hace 901 s ya no
		let outside = fixture();
		outside.fail_many(49, 20, IP, 901).await;
		outside.fail(0, IP, 0).await;
		assert!(outside.alerts().await.is_empty());
	}

	// FR-010: los fallos sin `sub` (o sin IP) no cuentan
	#[tokio::test]
	async fn failures_without_a_known_account_or_ip_do_not_count() {
		let f = fixture();
		f.fail_many(45, 20, IP, 0).await;
		for _ in 0..100 {
			let anonymous = message("login_failed", json!({"ip": IP}), T0);
			f.auth.ingest(&anonymous).await.unwrap();
		}
		for n in 0..100 {
			let no_ip = message("login_failed", json!({"sub": sub(n)}), T0);
			f.auth.ingest(&no_ip).await.unwrap();
		}
		assert!(f.alerts().await.is_empty());
		// con 5 más con `sub` conocido (45 + 5 = 50 contra 20 cuentas) sí
		f.fail_many(5, 20, IP, 0).await;
		assert_eq!(f.alerts().await.len(), 1);
	}

	// el tipo debe ser del contexto configurado: el mismo nombre en otro
	// origen no cuenta
	#[tokio::test]
	async fn a_failed_login_type_from_another_origin_does_not_count() {
		let f = fixture();
		for n in 0..60_u32 {
			let msg = message("login_failed", json!({"sub": sub(n % 25), "ip": IP}), T0);
			// `authorization` no aprueba `login_failed`: ni se copia
			assert_eq!(
				f.authz.ingest(&msg).await.unwrap(),
				IngestOutcome::NotApproved
			);
		}
		assert!(f.alerts().await.is_empty());
	}

	// FR-011: 50 fallos contra una cuenta desde 10 IP en 60 minutos
	#[tokio::test]
	async fn fifty_failures_against_one_account_from_ten_ips_raise_an_alert() {
		let f = fixture();
		let ip = |n: u32| format!("198.51.100.{n}");
		for n in 0..49_u32 {
			f.fail(1, &ip(n % 10), 30 * MIN).await;
		}
		assert!(f.alerts().await.is_empty());
		f.fail(1, &ip(3), 0).await;
		let alerts = f.alerts().await;
		assert_eq!(alerts.len(), 1, "ninguna IP supera 20 cuentas");
		let alert = &alerts[0];
		assert_eq!(alert.detection(), DetectionType::AccountManyIps);
		assert_eq!(alert.subject().value(), sub(1));
		let window = alert.window().unwrap();
		assert_eq!(
			window.end().epoch_secs() - window.start().epoch_secs(),
			3_600
		);
		let evidence = alert.evidence().unwrap();
		assert_eq!(
			(evidence.observed_failures, evidence.observed_distinct),
			(50, 10)
		);
	}

	// FR-011: 49 fallos / 10 IP y 50 fallos / 9 IP no alertan; fuera de la
	// ventana de 60 minutos no cuenta
	#[tokio::test]
	async fn just_below_either_threshold_there_is_no_account_alert() {
		let ip = |n: u32| format!("198.51.100.{n}");
		let a = fixture();
		for n in 0..49_u32 {
			a.fail(1, &ip(n % 10), 0).await;
		}
		assert!(a.alerts().await.is_empty());

		let b = fixture();
		for n in 0..50_u32 {
			b.fail(1, &ip(n % 9), 0).await;
		}
		assert!(b.alerts().await.is_empty());

		// 30 hace 70 minutos + 25 en los últimos 30, desde 12 IP
		let c = fixture();
		for n in 0..30_u32 {
			c.fail(1, &ip(n % 12), 70 * MIN).await;
		}
		for n in 0..25_u32 {
			c.fail(1, &ip(n % 12), 30 * MIN).await;
		}
		assert!(c.alerts().await.is_empty());
	}

	// FR-010 en «muchas IP, una cuenta»: sin `sub` no se cuenta
	#[tokio::test]
	async fn anonymous_failures_never_raise_an_account_alert() {
		let f = fixture();
		for n in 0..200_u32 {
			let msg = message(
				"login_failed",
				json!({"ip": format!("198.51.100.{}", n % 30)}),
				T0,
			);
			f.auth.ingest(&msg).await.unwrap();
		}
		assert!(f.alerts().await.is_empty());
	}

	// FR-014: ventana fija desde la alerta, en «una IP, muchas cuentas»
	#[tokio::test]
	async fn the_ip_alert_is_deduplicated_for_fifteen_minutes_from_the_first() {
		let f = fixture();
		f.fail_many(50, 20, IP, 0).await;
		assert_eq!(f.alerts().await.len(), 1);
		// hace 5 minutos: la detección se sigue cumpliendo y no hay otra
		f.clock.advance_secs(5 * MIN);
		f.fail(3, IP, 0).await;
		assert_eq!(f.alerts().await.len(), 1);
		// un segundo antes de cumplirse la ventana todavía no
		f.clock.advance_secs(10 * MIN - 1);
		f.fail(3, IP, 0).await;
		assert_eq!(f.alerts().await.len(), 1);
		// al cumplirse exactamente 15 minutos ya se puede alertar de nuevo
		// (los fallos de T0 siguen dentro de la ventana, extremo incluido)
		f.clock.advance_secs(1);
		f.fail(3, IP, 0).await;
		assert_eq!(f.alerts().await.len(), 2);
		// la nueva alerta abre su propia ventana fija
		f.clock.advance_secs(MIN);
		f.fail(3, IP, 0).await;
		assert_eq!(f.alerts().await.len(), 2);
	}

	// FR-014: pasada la ventana y con hechos nuevos (16 minutos)
	#[tokio::test]
	async fn after_sixteen_minutes_a_new_batch_raises_a_new_ip_alert() {
		let f = fixture();
		f.fail_many(50, 20, IP, 0).await;
		f.clock.advance_secs(16 * MIN);
		f.fail_many(49, 20, IP, 0).await;
		assert_eq!(f.alerts().await.len(), 1);
		f.fail(0, IP, 0).await;
		assert_eq!(f.alerts().await.len(), 2);
	}

	// FR-014: «muchas IP, una cuenta» deduplica 60 minutos
	#[tokio::test]
	async fn the_account_alert_is_deduplicated_for_sixty_minutes() {
		let f = fixture();
		let ip = |n: u32| format!("198.51.100.{n}");
		for n in 0..50_u32 {
			f.fail(1, &ip(n % 10), 0).await;
		}
		assert_eq!(f.alerts().await.len(), 1);
		for advance in [30 * MIN, 30 * MIN - 1] {
			f.clock.advance_secs(advance);
			f.fail(1, &ip(0), 0).await;
			assert_eq!(f.alerts().await.len(), 1);
		}
		f.clock.advance_secs(1);
		f.fail(1, &ip(0), 0).await;
		assert_eq!(f.alerts().await.len(), 2);
	}

	// la deduplicación es por sujeto: otra IP o cuenta alerta aparte
	#[tokio::test]
	async fn the_deduplication_is_per_subject() {
		let f = fixture();
		f.fail_many(50, 20, IP, 0).await;
		f.fail_many(50, 20, "203.0.113.8", 0).await;
		let alerts = f.alerts_of(DetectionType::IpManyAccounts).await;
		assert_eq!(alerts.len(), 2);
		assert!(alerts.iter().any(|a| a.subject().value() == "203.0.113.8"));
	}

	// FR-012: un rechazo por reuso crea una alerta con el `client_id`
	#[tokio::test]
	async fn a_credential_reuse_rejection_raises_an_alert_for_its_client() {
		let f = fixture();
		for kind in ["code_reuse", "refresh_reuse"] {
			let msg = message(kind, json!({"client_id": "app-fletes"}), T0);
			assert_eq!(f.authz.ingest(&msg).await.unwrap(), IngestOutcome::Stored);
		}
		let alerts = f.alerts_of(DetectionType::CredentialReuse).await;
		assert_eq!(alerts.len(), 2);
		for alert in &alerts {
			assert_eq!(alert.subject().value(), "app-fletes");
			assert!(alert.window().is_none() && alert.evidence().is_none());
		}
		// otros rechazos de `authorization` no alertan: ni se copian
		let pkce = message("pkce_failure", json!({"client_id": "app-fletes"}), T0);
		assert_eq!(
			f.authz.ingest(&pkce).await.unwrap(),
			IngestOutcome::NotApproved
		);
		assert_eq!(f.alerts().await.len(), 2);
	}

	// FR-015: un hecho por alerta; el mismo hecho dos veces, una sola
	#[tokio::test]
	async fn one_alert_per_fact_and_never_a_duplicate() {
		let f = fixture();
		let first = message("code_reuse", json!({"client_id": "app-fletes"}), T0);
		let second = message("code_reuse", json!({"client_id": "app-fletes"}), T0);
		f.authz.ingest(&first).await.unwrap();
		f.clock.advance_secs(MIN);
		f.authz.ingest(&second).await.unwrap();
		assert_eq!(f.alerts().await.len(), 2);
		// el evento `first` otra vez: Duplicate y sin alerta nueva
		f.clock.advance_secs(MIN);
		assert_eq!(
			f.authz.ingest(&first).await.unwrap(),
			IngestOutcome::Duplicate
		);
		assert_eq!(f.alerts().await.len(), 2);
		assert_eq!(f.sink.seen.lock().unwrap().len(), 2);
	}

	// FR-012: sin `client_id` en el evento no hay a quién señalar
	#[tokio::test]
	async fn a_reuse_event_without_a_client_is_stored_but_raises_nothing() {
		let f = fixture();
		let msg = message("code_reuse", json!({}), T0);
		assert_eq!(f.authz.ingest(&msg).await.unwrap(), IngestOutcome::Stored);
		assert_eq!(f.store.len(), 1);
		assert!(f.alerts().await.is_empty());
	}

	// FR-013: fallo de rotación y deshabilitación por límite señalan el `kid`
	#[tokio::test]
	async fn key_failures_raise_an_operational_alert_for_the_kid() {
		let f = fixture();
		for (kind, expected) in [
			("rotation_failed", "key_rotation_failure"),
			("disabled_by_limit", "key_disabled_by_limit"),
		] {
			let msg = message(kind, json!({"kid": "k-2026-12", "alg": "RS256"}), T0);
			assert_eq!(f.keys.ingest(&msg).await.unwrap(), IngestOutcome::Stored);
			let alerts = f.alerts_of(DetectionType::OperationalFailure).await;
			let newest = &alerts[0];
			assert_eq!(
				newest.subject(),
				&AlertSubject::Key(Kid::parse("k-2026-12").unwrap())
			);
			assert_eq!(newest.webhook_type().map(|t| t.as_str()), Some(expected));
			f.clock.advance_secs(1);
		}
		assert_eq!(f.alerts().await.len(), 2);
		// una revocación se copia pero no es un fallo operativo
		let revoked = message("key_revoked", json!({"kid": "k-2026-12"}), T0);
		assert_eq!(
			f.keys.ingest(&revoked).await.unwrap(),
			IngestOutcome::Stored
		);
		assert_eq!(f.alerts().await.len(), 2);
		// sin `kid` utilizable no hay a quién señalar
		let nameless = message("rotation_failed", json!({"kid": 7}), T0);
		f.keys.ingest(&nameless).await.unwrap();
		assert_eq!(f.alerts().await.len(), 2);
	}

	// ADR-004: la copia, su marca y la alerta se confirman o se descartan
	// juntas; el reintento crea la alerta una sola vez
	#[tokio::test]
	async fn a_failed_commit_leaves_no_alert_and_the_retry_creates_exactly_one() {
		let f = fixture();
		let msg = message("rotation_failed", json!({"kid": "k"}), T0);
		f.store.fail_next_commit();
		assert!(f.keys.ingest(&msg).await.is_err());
		assert!(f.store.is_empty() && f.alerts().await.is_empty());
		assert!(f.sink.seen.lock().unwrap().is_empty());
		f.keys.ingest(&msg).await.unwrap();
		assert_eq!(f.alerts().await.len(), 1);
		assert_eq!(f.sink.seen.lock().unwrap().len(), 1);
	}

	// el fallo del destino no deshace la alerta ni la ingesta
	#[tokio::test]
	async fn a_failing_sink_does_not_undo_the_alert_or_the_ingestion() {
		let f = fixture_with(true);
		let msg = message("rotation_failed", json!({"kid": "k"}), T0);
		assert_eq!(f.keys.ingest(&msg).await.unwrap(), IngestOutcome::Stored);
		assert_eq!(f.alerts().await.len(), 1);
		assert_eq!(f.store.len(), 1);
	}

	// sin detección encadenada el suscriptor solo copia (T-01 intacto)
	#[tokio::test]
	async fn a_subscriber_without_detection_only_copies() {
		let store = InMemoryStore::new();
		let clock = Arc::new(ManualClock::new(Timestamp::from_epoch_secs(T0)));
		let plain = CentralCopySubscriber::new(
			OriginContext::KeyManagement,
			ApprovedTypes::documented(OriginContext::KeyManagement),
			Arc::new(store.clone()),
			clock,
		);
		let msg = message("rotation_failed", json!({"kid": "k"}), T0);
		plain.ingest(&msg).await.unwrap();
		assert_eq!(store.len(), 1);
		assert_eq!(store.alert_count(), 0);
	}
}
