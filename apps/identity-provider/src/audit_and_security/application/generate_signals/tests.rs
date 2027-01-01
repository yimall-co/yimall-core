//! Pruebas de la generación de señales, de extremo a extremo por la ingesta
//! (suscriptor del outbox + memoria). Los tipos de evento de entrada son
//! **sintéticos** (`test.*`): ningún contexto publica todavía sus literales.

use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use serde_json::{Value, json};

use super::*;
use crate::audit_and_security::application::ports::{
	AuditActor, PendingSetStore, SetSignError, SetSigner, StreamAuditEvent,
};
use crate::audit_and_security::application::{
	ApprovedTypes, CentralCopySubscriber, DetectionRules, EvaluateDetections, SignalRules,
};
use crate::audit_and_security::domain::{
	ChangeType, CredentialType, Delivery, DeliveryMethod, RequestedEvents, SetState, Stream,
};
use crate::audit_and_security::infrastructure::memory::{
	InMemoryStore, ManualClock, RecordingAuditTrail,
};
use crate::audit_and_security::infrastructure::{NoopAlertSink, StaticClientMembership};
use crate::outbox::{EventId, NewOutboxMessage, OutboxMessage};

const T0: i64 = 1_800_000_000;
const SUB: &str = "7f3c2a10-1b2c-4d3e-8f4a-5b6c7d8e9f00";
const ISSUER: &str = "https://idp.yimall.co";
const A: &str = "app-a";
const B: &str = "app-b";
const C: &str = "app-c";

// Tipos sintéticos de prueba: NO son nombres de producción.
const SESSION: &str = "test.authz.session_revoked";
const PWD_REVOCATION: &str = "test.authz.password_revoked";
const ACCOUNT_REMOVAL: &str = "test.authz.account_removed";
const PASSWORD: &str = "test.ia.password_changed";
const FACTOR_ADDED: &str = "test.ia.factor_added";
const FACTOR_REMOVED: &str = "test.ia.factor_removed";
const REACTIVATED: &str = "test.ia.account_reactivated";
const LOGIN_FAILED: &str = "test.authn.login_failed";

const URI_SESSION: &str = "https://schemas.openid.net/secevent/caep/event-type/session-revoked";
const URI_CREDENTIAL_CHANGE: &str =
	"https://schemas.openid.net/secevent/caep/event-type/credential-change";
const URI_DISABLED: &str = "https://schemas.openid.net/secevent/risc/event-type/account-disabled";
const URI_PURGED: &str = "https://schemas.openid.net/secevent/risc/event-type/account-purged";
const URI_ENABLED: &str = "https://schemas.openid.net/secevent/risc/event-type/account-enabled";
const URI_COMPROMISE: &str =
	"https://schemas.openid.net/secevent/risc/event-type/credential-compromise";

/// Firmador de prueba que puede caerse.
struct TestSigner(Mutex<bool>);

#[async_trait]
impl SetSigner for TestSigner {
	async fn sign(&self, claims: &[u8]) -> Result<String, SetSignError> {
		if *self.0.lock().unwrap() {
			Ok(format!("jws:{}", String::from_utf8_lossy(claims).len()))
		} else {
			Err(SetSignError)
		}
	}
}

struct Fx {
	store: InMemoryStore,
	audit: Arc<RecordingAuditTrail>,
	membership: Arc<StaticClientMembership>,
	signer: Arc<TestSigner>,
	signing: Arc<SetSigning>,
	authz: CentralCopySubscriber,
	ia: CentralCopySubscriber,
	authn: CentralCopySubscriber,
}

fn rules() -> SignalRules {
	SignalRules::none()
		.with_session_revocation([SESSION])
		.unwrap()
		.with_password_change_revocation([PWD_REVOCATION])
		.unwrap()
		.with_account_removal([ACCOUNT_REMOVAL])
		.unwrap()
		.with_credential_changes([
			(PASSWORD, CredentialType::Password, ChangeType::Update),
			(FACTOR_ADDED, CredentialType::Totp, ChangeType::Create),
			(FACTOR_REMOVED, CredentialType::Totp, ChangeType::Delete),
		])
		.unwrap()
		.with_account_reactivation([REACTIVATED])
		.unwrap()
}

fn fixture() -> Fx {
	fixture_with(rules())
}

fn fixture_with(rules: SignalRules) -> Fx {
	let store = InMemoryStore::new();
	let clock = Arc::new(ManualClock::new(Timestamp::from_epoch_secs(T0)));
	let audit = Arc::new(RecordingAuditTrail::new());
	let membership = Arc::new(StaticClientMembership::empty());
	let signer = Arc::new(TestSigner(Mutex::new(true)));
	let signing = Arc::new(SetSigning::new(
		Arc::new(store.clone()),
		signer.clone(),
		audit.clone(),
		clock.clone(),
	));
	let clients: Vec<ClientId> = [A, B, C].map(|c| ClientId::parse(c).unwrap()).to_vec();
	let eligibility = Arc::new(
		crate::audit_and_security::infrastructure::client_auth::StaticClientEligibility::new(
			clients.iter(),
		),
	);
	let generator = Arc::new(GenerateSignals::new(
		rules.clone(),
		ISSUER,
		membership.clone(),
		eligibility,
		signing.clone(),
		audit.clone(),
	));
	let detection = DetectionRules::new([LOGIN_FAILED], [], []).unwrap();
	let subscriber = |origin: OriginContext| {
		let approved = ApprovedTypes::documented(origin)
			.with_extra(rules.types_for(origin))
			.with_extra(detection.types_for(origin));
		CentralCopySubscriber::new(origin, approved, Arc::new(store.clone()), clock.clone())
			.with_detection(
				Arc::new(EvaluateDetections::new(detection.clone())),
				Arc::new(NoopAlertSink),
			)
			.with_signals(generator.clone())
	};
	Fx {
		authz: subscriber(OriginContext::Authorization),
		ia: subscriber(OriginContext::IdentityAndAccounts),
		authn: subscriber(OriginContext::Authentication),
		store,
		audit,
		membership,
		signer,
		signing,
	}
}

fn msg(kind: &str, payload: Value) -> OutboxMessage {
	OutboxMessage::from_new(
		1,
		EventId::generate().unwrap(),
		NewOutboxMessage {
			schema_version: 1,
			event_type: kind.to_owned(),
			aggregate_type: "x".to_owned(),
			aggregate_id: "x".to_owned(),
			payload,
			occurred_at: Timestamp::from_epoch_secs(T0 - 5),
		},
	)
}

fn client(raw: &str) -> ClientId {
	ClientId::parse(raw).unwrap()
}

impl Fx {
	/// Un stream de `client_id` con los eventos pedidos, en el estado dado.
	async fn stream(&self, client_id: &str, events: &[&str], status: StreamStatus) {
		let mut stream = Stream::create(
			client(client_id),
			Delivery::new(DeliveryMethod::Poll, None).unwrap(),
			RequestedEvents::parse(events.iter().copied()).unwrap(),
			Timestamp::from_epoch_secs(T0 - 100),
		);
		if status != StreamStatus::Enabled {
			stream
				.request_status(status, Timestamp::from_epoch_secs(T0 - 50))
				.unwrap();
		}
		let mut tx = crate::audit_and_security::application::ports::UnitOfWork::begin(&self.store)
			.await
			.unwrap();
		assert!(tx.streams().insert_if_absent(&stream).await.unwrap());
		tx.commit().await.unwrap();
	}

	/// Un stream `enabled` que pide las seis señales.
	async fn enabled(&self, client_id: &str) {
		self.stream(
			client_id,
			&[
				"session-revoked",
				"credential-change",
				"account-disabled",
				"account-purged",
				"account-enabled",
				"credential-compromise",
			],
			StreamStatus::Enabled,
		)
		.await;
	}

	fn member(&self, clients: &[&str]) {
		self.membership.set(
			&Subject::parse(SUB).unwrap(),
			clients.iter().map(|c| client(c)).collect(),
		);
	}

	/// Claims de los SETs firmados y pendientes de `client_id`.
	async fn sets(&self, client_id: &str) -> Vec<Value> {
		PendingSetStore::deliverable_for_client(&self.store, &client(client_id), 100)
			.await
			.unwrap()
			.iter()
			.map(|set| serde_json::from_str(set.claims()).unwrap())
			.collect()
	}

	/// Cuántos SETs hay en total (firmados o no).
	fn total(&self) -> usize {
		self.store.pending_set_count()
	}
}

/// URI del único evento de unos claims.
fn uri(claims: &Value) -> &str {
	claims["events"].as_object().unwrap().keys().next().unwrap()
}

fn event_of(claims: &Value) -> &Value {
	&claims["events"][uri(claims)]
}

fn kinds(events: &[StreamAuditEvent]) -> Vec<StreamAuditKind> {
	events.iter().map(|event| event.kind).collect()
}

// ---- US-014: formato y session-revoked --------------------------------------

// FR-052, FR-049, FR-050, BR-028: un SET por par (sub, client_id)
#[tokio::test]
async fn fr052_one_session_revoked_set_per_sub_and_client_pair() {
	let f = fixture();
	f.enabled(A).await;
	f.enabled(B).await;
	let m = msg(
		SESSION,
		json!({"sub": SUB, "client_id": A, "client_ids": [B]}),
	);
	f.authz.ingest(&m).await.unwrap();
	for (client_id, other) in [(A, B), (B, A)] {
		let sets = f.sets(client_id).await;
		assert_eq!(sets.len(), 1, "{client_id}");
		let claims = &sets[0];
		assert_eq!(uri(claims), URI_SESSION);
		assert_eq!(claims["aud"], client_id);
		assert_ne!(claims["aud"], other);
		assert_eq!(claims["iss"], ISSUER);
		assert_eq!(claims["iat"], T0);
		assert_eq!(
			event_of(claims)["subject"],
			json!({"format": "iss_sub", "iss": ISSUER, "sub": SUB})
		);
		assert!(claims["jti"].as_str().is_some_and(|jti| !jti.is_empty()));
	}
}

// FR-052: el mismo client_id repetido no duplica el SET
#[tokio::test]
async fn fr052_a_client_listed_twice_gets_one_set() {
	let f = fixture();
	f.enabled(A).await;
	let m = msg(
		SESSION,
		json!({"sub": SUB, "client_id": A, "client_ids": [A, "x y"]}),
	);
	f.authz.ingest(&m).await.unwrap();
	assert_eq!(f.sets(A).await.len(), 1);
	assert_eq!(f.total(), 1);
}

// FR-049: el SET queda firmado (RS256 lo pide el firmante) y pendiente
#[tokio::test]
async fn fr049_the_set_is_signed_and_left_pending_for_delivery() {
	let f = fixture();
	f.enabled(A).await;
	f.authz
		.ingest(&msg(SESSION, json!({"sub": SUB, "client_id": A})))
		.await
		.unwrap();
	let sets = PendingSetStore::deliverable_for_client(&f.store, &client(A), 10)
		.await
		.unwrap();
	assert_eq!(sets.len(), 1);
	assert_eq!(sets[0].state(), SetState::Pending);
	assert!(sets[0].jws().unwrap().starts_with("jws:"));
}

// FR-052: sin `sub` o sin clientes no hay a quién señalar
#[tokio::test]
async fn fr052_without_sub_or_clients_no_set_is_generated() {
	let f = fixture();
	f.enabled(A).await;
	f.authz
		.ingest(&msg(SESSION, json!({"client_id": A})))
		.await
		.unwrap();
	f.authz
		.ingest(&msg(SESSION, json!({"sub": SUB})))
		.await
		.unwrap();
	assert_eq!(f.total(), 0);
}

// FR-051, FR-046: solo destinatarios con stream que pidió la señal
#[tokio::test]
async fn fr051_no_stream_or_unrequested_signal_means_no_set_and_no_audit() {
	let f = fixture();
	// B no tiene stream; C pide otra señal
	f.stream(C, &["account-enabled"], StreamStatus::Enabled)
		.await;
	f.enabled(A).await;
	f.authz
		.ingest(&msg(
			SESSION,
			json!({"sub": SUB, "client_id": A, "client_ids": [B, C]}),
		))
		.await
		.unwrap();
	assert_eq!(f.sets(A).await.len(), 1);
	assert!(f.sets(B).await.is_empty());
	assert!(f.sets(C).await.is_empty());
	assert_eq!(f.total(), 1);
	assert!(f.audit.events().is_empty());
}

// FR-051: un cliente no elegible no recibe SETs
#[tokio::test]
async fn fr051_an_ineligible_client_does_not_receive_sets() {
	let f = fixture();
	f.enabled("app-fuera").await; // con stream pero no elegible
	f.authz
		.ingest(&msg(SESSION, json!({"sub": SUB, "client_id": "app-fuera"})))
		.await
		.unwrap();
	assert_eq!(f.total(), 0);
	assert!(f.audit.events().is_empty());
}

// FR-064, FR-070: stream pausado o deshabilitado: se descarta, no se
// acumula y se audita con el jti y sin actor
#[tokio::test]
async fn fr070_a_paused_or_disabled_stream_discards_and_audits_each_set() {
	let f = fixture();
	f.stream(A, &["session-revoked"], StreamStatus::Paused)
		.await;
	f.stream(B, &["session-revoked"], StreamStatus::Disabled)
		.await;
	f.authz
		.ingest(&msg(
			SESSION,
			json!({"sub": SUB, "client_id": A, "client_ids": [B]}),
		))
		.await
		.unwrap();
	assert_eq!(f.total(), 0, "sin acumular");
	let events = f.audit.events();
	assert_eq!(
		kinds(&events),
		[
			StreamAuditKind::SetDiscardedStreamNotEnabled,
			StreamAuditKind::SetDiscardedStreamNotEnabled
		]
	);
	assert_eq!(events[0].client_id.as_str(), A);
	assert_eq!(events[1].client_id.as_str(), B);
	assert!(events.iter().all(|e| e.actor == AuditActor::System));
	assert!(
		events
			.iter()
			.all(|e| e.jti.as_deref().is_some_and(|j| !j.is_empty()))
	);
	assert_ne!(events[0].jti, events[1].jti);
	assert_eq!(events[0].at, Timestamp::from_epoch_secs(T0));
	// al reanudarse el stream no queda nada que entregar
	assert!(f.sets(A).await.is_empty());
}

// FR-064: un stream pausado por la suspensión del cliente también descarta
#[tokio::test]
async fn fr064_a_stream_paused_by_client_suspension_discards() {
	let f = fixture();
	f.enabled(A).await;
	let mut tx = crate::audit_and_security::application::ports::UnitOfWork::begin(&f.store)
		.await
		.unwrap();
	let mut stream = tx
		.streams()
		.lock_by_client(&client(A))
		.await
		.unwrap()
		.unwrap();
	assert!(stream.suspend(Timestamp::from_epoch_secs(T0 - 1)));
	tx.streams().save(&stream).await.unwrap();
	tx.commit().await.unwrap();
	f.authz
		.ingest(&msg(SESSION, json!({"sub": SUB, "client_id": A})))
		.await
		.unwrap();
	assert_eq!(f.total(), 0);
	assert_eq!(
		kinds(&f.audit.events()),
		[StreamAuditKind::SetDiscardedStreamNotEnabled]
	);
}

// FR-046: se entrega solo lo pedido
#[tokio::test]
async fn fr046_only_requested_signals_are_delivered() {
	let f = fixture();
	f.stream(
		A,
		&["session-revoked", "https://ejemplo.co/otra"],
		StreamStatus::Enabled,
	)
	.await;
	f.member(&[A]);
	f.authz
		.ingest(&msg(SESSION, json!({"sub": SUB, "client_id": A})))
		.await
		.unwrap();
	f.ia.ingest(&msg(PASSWORD, json!({"sub": SUB})))
		.await
		.unwrap();
	let sets = f.sets(A).await;
	assert_eq!(sets.len(), 1);
	assert_eq!(uri(&sets[0]), URI_SESSION);
}

// Entrega al menos una vez: reprocesar el mismo evento no duplica SETs
#[tokio::test]
async fn a_redelivered_event_does_not_duplicate_sets() {
	let f = fixture();
	f.enabled(A).await;
	let m = msg(SESSION, json!({"sub": SUB, "client_id": A}));
	f.authz.ingest(&m).await.unwrap();
	f.authz.ingest(&m).await.unwrap();
	assert_eq!(f.total(), 1);
}

// ---- US-015: credential-change ----------------------------------------------

// FR-053, FR-078: consulta de pertenencia; contraseña = password/update
#[tokio::test]
async fn fr078_password_change_goes_to_the_members_as_password_update() {
	let f = fixture();
	f.enabled(A).await;
	f.enabled(B).await;
	f.enabled(C).await;
	f.member(&[A, B]);
	f.ia.ingest(&msg(PASSWORD, json!({"sub": SUB})))
		.await
		.unwrap();
	for client_id in [A, B] {
		let sets = f.sets(client_id).await;
		assert_eq!(sets.len(), 1);
		assert_eq!(uri(&sets[0]), URI_CREDENTIAL_CHANGE);
		assert_eq!(event_of(&sets[0])["credential_type"], "password");
		assert_eq!(event_of(&sets[0])["change_type"], "update");
	}
	assert!(f.sets(C).await.is_empty());
}

// FR-078: alta y baja de un factor = totp/create y totp/delete
#[tokio::test]
async fn fr078_factor_changes_are_totp_create_and_delete() {
	let f = fixture();
	f.enabled(A).await;
	f.member(&[A]);
	f.ia.ingest(&msg(FACTOR_ADDED, json!({"sub": SUB})))
		.await
		.unwrap();
	f.ia.ingest(&msg(FACTOR_REMOVED, json!({"sub": SUB})))
		.await
		.unwrap();
	let sets = f.sets(A).await;
	let pairs: Vec<(String, String)> = sets
		.iter()
		.map(|s| {
			(
				event_of(s)["credential_type"].as_str().unwrap().to_owned(),
				event_of(s)["change_type"].as_str().unwrap().to_owned(),
			)
		})
		.collect();
	assert_eq!(
		pairs,
		[
			("totp".into(), "create".into()),
			("totp".into(), "delete".into())
		]
	);
}

// FR-053: suma los client_id de la revocación del mismo cambio ya guardada
#[tokio::test]
async fn fr053_adds_the_clients_of_the_correlated_password_revocation() {
	let f = fixture();
	f.enabled(A).await;
	f.enabled(C).await;
	f.member(&[A]);
	f.authz
		.ingest(&msg(
			PWD_REVOCATION,
			json!({"sub": SUB, "client_id": C, "correlation_id": "cambio-1"}),
		))
		.await
		.unwrap();
	// la revocación sola no genera señal
	assert_eq!(f.total(), 0);
	f.ia.ingest(&msg(
		PASSWORD,
		json!({"sub": SUB, "correlation_id": "cambio-1"}),
	))
	.await
	.unwrap();
	assert_eq!(f.sets(A).await.len(), 1);
	assert_eq!(f.sets(C).await.len(), 1);
}

// FR-053: sin clave explícita común (o de otro usuario) no se correlaciona
#[tokio::test]
async fn fr053_an_uncorrelatable_revocation_is_not_added() {
	let f = fixture();
	f.enabled(A).await;
	f.enabled(B).await;
	f.enabled(C).await;
	f.member(&[A]);
	// otra correlation_id
	f.authz
		.ingest(&msg(
			PWD_REVOCATION,
			json!({"sub": SUB, "client_id": C, "correlation_id": "otro"}),
		))
		.await
		.unwrap();
	// misma correlation_id pero de otra cuenta
	f.authz
		.ingest(&msg(
			PWD_REVOCATION,
			json!({"sub": "11111111-2222-4333-8444-555555555555", "client_id": B, "correlation_id": "cambio-1"}),
		))
		.await
		.unwrap();
	// sin correlation_id en el cambio
	f.ia.ingest(&msg(PASSWORD, json!({"sub": SUB})))
		.await
		.unwrap();
	f.ia.ingest(&msg(
		PASSWORD,
		json!({"sub": SUB, "correlation_id": "cambio-1"}),
	))
	.await
	.unwrap();
	assert_eq!(f.sets(A).await.len(), 2);
	assert!(f.sets(B).await.is_empty());
	assert!(f.sets(C).await.is_empty());
}

// FR-053: la emisión no espera: una revocación que llega después no añade
#[tokio::test]
async fn fr053_a_late_revocation_does_not_defer_or_add_recipients() {
	let f = fixture();
	f.enabled(A).await;
	f.enabled(C).await;
	f.member(&[A]);
	f.ia.ingest(&msg(
		PASSWORD,
		json!({"sub": SUB, "correlation_id": "cambio-1"}),
	))
	.await
	.unwrap();
	assert_eq!(f.sets(A).await.len(), 1, "se emitió sin esperar");
	f.authz
		.ingest(&msg(
			PWD_REVOCATION,
			json!({"sub": SUB, "client_id": C, "correlation_id": "cambio-1"}),
		))
		.await
		.unwrap();
	assert!(f.sets(C).await.is_empty());
	assert_eq!(f.total(), 1);
}

// FR-053: un cliente que está en ambas fuentes recibe un solo SET
#[tokio::test]
async fn fr053_a_client_in_both_sources_gets_a_single_set() {
	let f = fixture();
	f.enabled(A).await;
	f.member(&[A]);
	f.authz
		.ingest(&msg(
			PWD_REVOCATION,
			json!({"sub": SUB, "client_id": A, "correlation_id": "c"}),
		))
		.await
		.unwrap();
	f.ia.ingest(&msg(PASSWORD, json!({"sub": SUB, "correlation_id": "c"})))
		.await
		.unwrap();
	assert_eq!(f.sets(A).await.len(), 1);
}

// FR-077: los eventos de `authentication` no generan credential-change
#[tokio::test]
async fn fr077_authentication_events_never_generate_credential_change() {
	let f = fixture();
	f.enabled(A).await;
	f.member(&[A]);
	// el mismo nombre que el de identity-and-accounts, pero de authentication
	let outcome = f
		.authn
		.ingest(&msg(PASSWORD, json!({"sub": SUB})))
		.await
		.unwrap();
	assert_eq!(
		outcome,
		crate::audit_and_security::application::IngestOutcome::NotApproved
	);
	assert_eq!(f.total(), 0);
}

// ---- US-016: account-disabled y account-purged --------------------------------

// FR-054: baja de la cuenta con estado desactivada → account-disabled
#[tokio::test]
async fn fr054_a_deactivated_account_sends_account_disabled_to_the_event_clients() {
	let f = fixture();
	f.enabled(A).await;
	f.enabled(B).await;
	f.authz
		.ingest(&msg(
			ACCOUNT_REMOVAL,
			json!({"sub": SUB, "client_id": A, "account_state": "desactivada"}),
		))
		.await
		.unwrap();
	assert_eq!(uri(&f.sets(A).await[0]), URI_DISABLED);
	assert!(f.sets(B).await.is_empty());
}

// FR-054, FR-055, FR-080, BR-023: sin estado, ninguna señal RISC account-*
#[tokio::test]
async fn br023_an_account_removal_without_state_generates_no_risc_signal() {
	let f = fixture();
	f.enabled(A).await;
	for state in [
		json!({}),
		json!({"account_state": null}),
		json!({"account_state": "otra"}),
	] {
		let mut payload = json!({"sub": SUB, "client_id": A});
		payload
			.as_object_mut()
			.unwrap()
			.extend(state.as_object().unwrap().clone());
		f.authz
			.ingest(&msg(ACCOUNT_REMOVAL, payload))
			.await
			.unwrap();
	}
	assert_eq!(f.total(), 0);
	assert_eq!(f.store.len(), 3, "se guardan en la copia central");
}

// FR-080: «en borrado» envía account-disabled y guarda los client_id
#[tokio::test]
async fn fr080_pending_deletion_sends_account_disabled_and_remembers_the_clients() {
	let f = fixture();
	f.enabled(A).await;
	// B no tiene stream: aun así se guarda
	f.authz
		.ingest(&msg(
			ACCOUNT_REMOVAL,
			json!({"sub": SUB, "client_id": A, "client_ids": [B], "account_state": "en borrado"}),
		))
		.await
		.unwrap();
	assert_eq!(uri(&f.sets(A).await[0]), URI_DISABLED);
	let mut tx = crate::audit_and_security::application::ports::UnitOfWork::begin(&f.store)
		.await
		.unwrap();
	let stored = tx
		.account_clients()
		.recall(&Subject::parse(SUB).unwrap())
		.await
		.unwrap();
	assert_eq!(stored, [client(A), client(B)]);
}

// FR-055: «borrada» envía account-purged a los guardados y a los del evento,
// sin consultar la pertenencia; luego se olvidan
#[tokio::test]
async fn fr055_deleted_sends_account_purged_to_the_stored_and_event_clients() {
	let f = fixture();
	f.enabled(A).await;
	f.enabled(B).await;
	f.enabled(C).await;
	// la consulta de pertenencia caída no importa
	f.membership.set_failing(true);
	f.authz
		.ingest(&msg(
			ACCOUNT_REMOVAL,
			json!({"sub": SUB, "client_ids": [A, B], "account_state": "en borrado"}),
		))
		.await
		.unwrap();
	f.authz
		.ingest(&msg(
			ACCOUNT_REMOVAL,
			json!({"sub": SUB, "client_id": C, "account_state": "borrada"}),
		))
		.await
		.unwrap();
	for client_id in [A, B, C] {
		let sets = f.sets(client_id).await;
		let purged: Vec<&Value> = sets.iter().filter(|s| uri(s) == URI_PURGED).collect();
		assert_eq!(purged.len(), 1, "{client_id}");
	}
	// ya se usaron: un segundo «borrada» solo llega a los del evento
	f.authz
		.ingest(&msg(
			ACCOUNT_REMOVAL,
			json!({"sub": SUB, "client_id": C, "account_state": "borrada"}),
		))
		.await
		.unwrap();
	let a_sets = f.sets(A).await;
	assert_eq!(a_sets.iter().filter(|s| uri(s) == URI_PURGED).count(), 1);
	assert_eq!(a_sets.len(), 2, "disabled + un solo purged");
	assert_eq!(f.sets(C).await.len(), 2);
}

// Suposición FR-055: sin client_id guardados ni del evento, no se emite SET
#[tokio::test]
async fn fr055_deleted_without_any_client_id_sends_nothing() {
	let f = fixture();
	f.enabled(A).await;
	f.authz
		.ingest(&msg(
			ACCOUNT_REMOVAL,
			json!({"sub": SUB, "account_state": "borrada"}),
		))
		.await
		.unwrap();
	assert_eq!(f.total(), 0);
}

// FR-087, FR-080: al eliminar los datos ya no quedan tokens que revocar: avisa
// el evento de `identity-and-accounts`, a los guardados y una sola vez
#[tokio::test]
async fn fr087_the_erasure_sends_account_purged_to_the_stored_clients_once() {
	let f = fixture_with(SignalRules::documented());
	f.enabled(A).await;
	f.enabled(B).await;
	f.membership.set_failing(true);
	f.authz
		.ingest(&msg(
			"tokens_revoked_account_deactivation",
			json!({"sub": SUB, "client_id": A, "account_state": "en borrado"}),
		))
		.await
		.unwrap();
	for _ in 0..2 {
		f.ia.ingest(&msg("account_deleted", json!({"sub": SUB})))
			.await
			.unwrap();
	}
	let sets = f.sets(A).await;
	assert_eq!(
		sets.iter().filter(|set| uri(set) == URI_PURGED).count(),
		1,
		"once"
	);
	assert!(f.sets(B).await.is_empty());
}

// FR-054, FR-087: desactivada y borrada después: al borrarla ya no hay tokens, y
// `authorization` no publica ninguna revocación «en borrado»
#[tokio::test]
async fn fr054_an_account_deactivated_and_then_erased_is_purged_at_its_clients() {
	let f = fixture_with(SignalRules::documented());
	f.enabled(A).await;
	f.authz
		.ingest(&msg(
			"tokens_revoked_account_deactivation",
			json!({"sub": SUB, "client_id": A, "account_state": "desactivada"}),
		))
		.await
		.unwrap();
	f.ia.ingest(&msg("account_deleted", json!({"sub": SUB})))
		.await
		.unwrap();
	let sets = f.sets(A).await;
	let kinds: Vec<&str> = sets.iter().map(uri).collect();
	assert_eq!(kinds, [URI_DISABLED, URI_PURGED]);
}

// FR-081: cancelar el borrado solo habilita a la cuenta que vuelve a `activa`
#[tokio::test]
async fn fr081_a_cancellation_enables_only_an_account_that_is_active_again() {
	for (state, enabled) in [("activa", 1), ("desactivada", 0)] {
		let f = fixture_with(SignalRules::documented());
		f.enabled(A).await;
		f.member(&[A]);
		f.ia.ingest(&msg(
			"account_deletion_canceled",
			json!({"sub": SUB, "account_state": state}),
		))
		.await
		.unwrap();
		let sets = f.sets(A).await;
		assert_eq!(sets.len(), enabled, "{state}");
		assert!(sets.iter().all(|set| uri(set) == URI_ENABLED));
	}
}

// ---- US-017: account-enabled ------------------------------------------------

// FR-056, FR-081: reactivación → account-enabled a los de la pertenencia
#[tokio::test]
async fn fr056_reactivation_sends_account_enabled_to_the_members() {
	let f = fixture();
	f.enabled(A).await;
	f.enabled(B).await;
	f.member(&[A]);
	f.ia.ingest(&msg(REACTIVATED, json!({"sub": SUB})))
		.await
		.unwrap();
	assert_eq!(uri(&f.sets(A).await[0]), URI_ENABLED);
	assert!(f.sets(B).await.is_empty());
}

// ---- US-018: credential-compromise ------------------------------------------

// FR-057, FR-079: la alerta «muchas IP, una cuenta» genera credential-compromise
// con credential_type password para los de la pertenencia
#[tokio::test]
async fn fr057_the_many_ips_one_account_alert_sends_credential_compromise() {
	let f = fixture();
	f.enabled(A).await;
	f.enabled(B).await;
	f.member(&[A]);
	for n in 0..50_u32 {
		let ip = format!("203.0.113.{}", n % 10 + 1);
		f.authn
			.ingest(&msg(LOGIN_FAILED, json!({"sub": SUB, "ip": ip, "n": n})))
			.await
			.unwrap();
	}
	let sets = f.sets(A).await;
	assert_eq!(sets.len(), 1);
	assert_eq!(uri(&sets[0]), URI_COMPROMISE);
	assert_eq!(event_of(&sets[0])["credential_type"], "password");
	assert_eq!(
		event_of(&sets[0])["subject"],
		json!({"format": "iss_sub", "iss": ISSUER, "sub": SUB})
	);
	assert!(f.sets(B).await.is_empty());
}

// FR-057: la alerta «una IP, muchas cuentas» no genera señal
#[tokio::test]
async fn fr057_the_one_ip_many_accounts_alert_does_not_send_a_signal() {
	let f = fixture();
	f.enabled(A).await;
	f.member(&[A]);
	for n in 0..50_u32 {
		let sub = format!("00000000-0000-4000-8000-{:012x}", n % 25 + 1);
		f.authn
			.ingest(&msg(
				LOGIN_FAILED,
				json!({"sub": sub, "ip": "203.0.113.9", "n": n}),
			))
			.await
			.unwrap();
	}
	assert_eq!(f.total(), 0);
	assert_eq!(f.store.alert_count(), 1);
}

// ---- Fiabilidad y valores por omisión ------------------------------------------

// Un fallo de almacenamiento al confirmar no pierde la señal: la ingesta
// entera se reintenta (copia, alertas y SETs juntos)
#[tokio::test]
async fn a_commit_failure_loses_nothing_and_the_retry_generates_the_set() {
	let f = fixture();
	f.enabled(A).await;
	let m = msg(SESSION, json!({"sub": SUB, "client_id": A}));
	f.store.fail_next_commit();
	assert!(f.authz.ingest(&m).await.is_err());
	assert_eq!(f.total(), 0);
	assert_eq!(f.store.len(), 0);
	assert!(f.audit.events().is_empty());
	f.authz.ingest(&m).await.unwrap();
	assert_eq!(f.sets(A).await.len(), 1);
}

// BR-025: la pertenencia caída reintenta la ingesta, sin copia a medias
#[tokio::test]
async fn br025_a_membership_outage_retries_the_whole_ingestion() {
	let f = fixture();
	f.enabled(A).await;
	f.member(&[A]);
	f.membership.set_failing(true);
	let m = msg(PASSWORD, json!({"sub": SUB}));
	assert!(f.ia.ingest(&m).await.is_err());
	assert_eq!(f.store.len(), 0);
	assert_eq!(f.total(), 0);
	f.membership.set_failing(false);
	f.ia.ingest(&m).await.unwrap();
	assert_eq!(f.sets(A).await.len(), 1);
}

// BR-025: un fallo de la firma no pierde la señal; queda pendiente y se
// firma cuando `key-management` vuelve
#[tokio::test]
async fn br025_a_signing_outage_keeps_the_set_pending_unsigned() {
	let f = fixture();
	f.enabled(A).await;
	*f.signer.0.lock().unwrap() = false;
	f.authz
		.ingest(&msg(SESSION, json!({"sub": SUB, "client_id": A})))
		.await
		.unwrap();
	assert_eq!(f.total(), 1);
	assert!(f.sets(A).await.is_empty(), "sin firmar no se entrega");
	*f.signer.0.lock().unwrap() = true;
	// el primer reintento es a 1 s: antes de eso no es debido
	assert_eq!(f.signing.run_once().await.unwrap().signed, 0);
}

// Por omisión no hay tipos de entrada: ningún evento genera señal
#[tokio::test]
async fn by_default_no_input_event_generates_a_signal() {
	let f = fixture_with(SignalRules::none());
	f.enabled(A).await;
	f.member(&[A]);
	for subscriber in [&f.authz, &f.ia] {
		let outcome = subscriber
			.ingest(&msg(SESSION, json!({"sub": SUB, "client_id": A})))
			.await
			.unwrap();
		assert_eq!(
			outcome,
			crate::audit_and_security::application::IngestOutcome::NotApproved
		);
	}
	assert_eq!(f.total(), 0);
}

// Los jti de SETs distintos son distintos
#[tokio::test]
async fn every_set_has_its_own_jti() {
	let f = fixture();
	f.enabled(A).await;
	f.enabled(B).await;
	f.authz
		.ingest(&msg(
			SESSION,
			json!({"sub": SUB, "client_id": A, "client_ids": [B]}),
		))
		.await
		.unwrap();
	let a = f.sets(A).await[0]["jti"].clone();
	let b = f.sets(B).await[0]["jti"].clone();
	assert_ne!(a, b);
}
