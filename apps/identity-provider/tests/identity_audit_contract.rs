//! Contrato de extremo a extremo `identity-and-accounts` → *outbox* → relay →
//! copia central de `audit-and-security` (US-025, FR-107, decisión 13): los
//! eventos publicados se guardan en la copia, los rechazos repetidos de
//! credenciales disparan la detección y los cambios de factor generan señal
//! CAEP `credential-change`. Identidad corre contra memoria y, con
//! `TEST_DATABASE_URL`, PostgreSQL; la copia central, en memoria.

#[allow(dead_code)]
#[path = "identity_storage_contract/backends.rs"]
mod backends;
#[path = "identity_storage_contract/harness.rs"]
mod harness;

use std::net::IpAddr;
use std::sync::Arc;

use async_trait::async_trait;
use backends::{MemoryBackend, PgBackend};
use harness::{Harness, PASSWORD};
use identity_provider::audit_and_security::application::TransmitterMetadata;
use identity_provider::audit_and_security::application::ports::{
	EventFilter, SetSignError, SetSigner,
};
use identity_provider::audit_and_security::domain::{
	ClientId, Delivery, DeliveryMethod, EventType, OriginContext, RequestedEvents, Stream, Subject,
};
use identity_provider::audit_and_security::infrastructure::client_auth::StaticClientEligibility;
use identity_provider::audit_and_security::infrastructure::memory::ManualClock as AuditClock;
use identity_provider::audit_and_security::infrastructure::{
	AuditAdapters, StaticClientMembership,
};
use identity_provider::identity_and_accounts::domain::{
	AccountState, AdminRole, RequestContext, SecretText, SourceIp,
};
use identity_provider::identity_and_accounts::infrastructure::TOTP_KEY_VAR;
use identity_provider::outbox::{OutboxRelay, SubscriberRegistry};
use identity_provider::shared_kernel::Timestamp;

const IP: &str = "203.0.113.7";
const KEY_B64: &str = "AAECAwQFBgcICQoLDA0ODxAREhMUFRYXGBkaGxwdHh8=";

struct OkSigner;

#[async_trait]
impl SetSigner for OkSigner {
	async fn sign(&self, claims: &[u8]) -> Result<String, SetSignError> {
		Ok(format!("jws.{}", claims.len()))
	}
}

fn context() -> RequestContext {
	RequestContext::none().with_ip(SourceIp::new(IP.parse::<IpAddr>().unwrap()))
}

/// `audit-and-security` con la copia central de identidad suscrita al
/// *outbox* del contexto, como lo cablea `app.rs`.
struct Central {
	adapters: AuditAdapters,
	relay: OutboxRelay,
	membership: Arc<StaticClientMembership>,
}

fn central(h: &Harness) -> Central {
	let clock = Arc::new(AuditClock::new(Timestamp::from_epoch_secs(harness::T0)));
	let membership = Arc::new(StaticClientMembership::empty());
	let app = ClientId::parse("app-a").unwrap();
	let adapters = AuditAdapters::in_memory()
		.with_clock(clock)
		.with_set_signer(Arc::new(OkSigner))
		.with_transmitter(TransmitterMetadata::from_issuer(
			"https://idp.yimall.co",
			"https://idp.yimall.co/jwks.json".to_owned(),
		))
		.with_membership(membership.clone())
		.with_client_eligibility(Arc::new(StaticClientEligibility::new([&app])));
	let subscriber = adapters.central_copy_subscriber(OriginContext::IdentityAndAccounts);
	let registry = subscriber
		.approved_types()
		.sorted()
		.into_iter()
		.fold(SubscriberRegistry::new(), |registry, event_type| {
			registry.subscribe(event_type, subscriber.clone())
		});
	let identity_clock = h.clock.clone();
	let relay = OutboxRelay::new(
		h.adapters.outbox.clone(),
		registry,
		Arc::new(move || {
			use identity_provider::identity_and_accounts::application::ports::Clock;
			identity_clock.now()
		}),
	);
	Central {
		adapters,
		relay,
		membership,
	}
}

/// Sondea hasta que el relay no avance.
async fn drain(central: &Central) {
	for _ in 0..500 {
		let report = central.relay.poll_once().await.expect("sondeo");
		if !report.progress() {
			return;
		}
	}
	panic!("el relay no termina");
}

async fn stored(central: &Central, event_type: &str) -> usize {
	central
		.adapters
		.queries
		.search(
			&EventFilter {
				event_type: Some(EventType::parse(event_type).unwrap()),
				..EventFilter::default()
			},
			1,
		)
		.await
		.unwrap()
		.events
		.len()
}

mod flows {
	use super::*;

	// FR-107: lo que identidad publica llega a la copia central, una vez por
	// evento (el relay entrega y confirma)
	pub async fn published_events_reach_the_central_copy(h: Harness) {
		let central = central(&h);
		h.seed_credentials(
			"ana@yimall.co",
			PASSWORD,
			AccountState::Active,
			AdminRole::NotGranted,
		)
		.await;
		h.credentials
			.execute_with_context("ana@yimall.co", &SecretText::new(PASSWORD), &context())
			.await
			.unwrap();
		h.credentials
			.execute_with_context(
				"ana@yimall.co",
				&SecretText::new("Mala.Clave99x"),
				&context(),
			)
			.await
			.unwrap();
		drain(&central).await;
		assert_eq!(stored(&central, "credentials_verified").await, 1);
		assert_eq!(stored(&central, "credentials_rejected").await, 1);
		let event = &central
			.adapters
			.queries
			.search(&EventFilter::default(), 1)
			.await
			.unwrap()
			.events[0];
		assert_eq!(event.origin(), OriginContext::IdentityAndAccounts);
		assert_eq!(event.ip().map(|ip| ip.to_string()), Some(IP.to_owned()));
		assert!(event.subject().is_some());
		// Entregado: no queda nada pendiente y repetir no duplica.
		assert!(h.adapters.outbox.pending().await.unwrap().is_empty());
		drain(&central).await;
		assert_eq!(stored(&central, "credentials_rejected").await, 1);
	}

	// FR-107, detecciones: rechazos repetidos desde una IP contra 20 cuentas
	// disparan «una IP, muchas cuentas»
	pub async fn repeated_rejections_trigger_the_ip_detection(h: Harness) {
		let central = central(&h);
		let mut emails = Vec::new();
		for n in 0..20 {
			let email = format!("u{n:02}@yimall.co");
			h.seed_credentials(
				&email,
				PASSWORD,
				AccountState::Active,
				AdminRole::NotGranted,
			)
			.await;
			emails.push(email);
		}
		for round in 0..50 {
			let email = &emails[round % 20];
			h.credentials
				.execute_with_context(email, &SecretText::new("Mala.Clave99x"), &context())
				.await
				.unwrap();
		}
		drain(&central).await;
		assert_eq!(stored(&central, "credentials_rejected").await, 50);
		let alerts = central
			.adapters
			.alert_queries
			.search(&Default::default(), 1)
			.await
			.unwrap()
			.alerts;
		assert_eq!(alerts.len(), 1, "una alerta");
	}

	// FR-078: un factor nuevo es un cambio de credencial y genera la señal
	pub async fn a_factor_change_generates_a_credential_change_signal(h: Harness) {
		let central = central(&h);
		let id = h
			.seed_credentials(
				"ana@yimall.co",
				PASSWORD,
				AccountState::Active,
				AdminRole::NotGranted,
			)
			.await
			.id()
			.clone();
		let app = ClientId::parse("app-a").unwrap();
		central
			.membership
			.set(&Subject::parse(id.as_str()).unwrap(), vec![app.clone()]);
		let mut tx = central.adapters.unit_of_work.begin().await.unwrap();
		let stream = Stream::create(
			app.clone(),
			Delivery::new(DeliveryMethod::Poll, None).unwrap(),
			RequestedEvents::parse(["credential-change"]).unwrap(),
			Timestamp::from_epoch_secs(harness::T0 - 10),
		);
		assert!(tx.streams().insert_if_absent(&stream).await.unwrap());
		tx.commit().await.unwrap();

		let adapters = h
			.adapters
			.clone()
			.with_totp_key_from_lookup(|name| (name == TOTP_KEY_VAR).then(|| KEY_B64.to_owned()))
			.unwrap();
		adapters
			.store_email_factor()
			.execute_with_context(&id, &context())
			.await
			.unwrap();
		drain(&central).await;
		assert_eq!(stored(&central, "second_factor_enrolled").await, 1);
		let sets = central
			.adapters
			.pending_set_store
			.deliverable_for_client(&app, 10)
			.await
			.unwrap();
		assert_eq!(sets.len(), 1, "una señal credential-change");
		let claims: serde_json::Value = serde_json::from_str(sets[0].claims()).unwrap();
		assert!(claims.to_string().contains("credential-change"), "{claims}");
	}
}

macro_rules! flow_tests {
	($($name:ident),+ $(,)?) => {
		mod memory {
			use super::*;
			$(
				#[tokio::test(flavor = "multi_thread")]
				async fn $name() {
					let backend = MemoryBackend::new();
					flows::$name(Harness::from_adapters(backend.adapters(), backend.uow())).await;
				}
			)+
		}

		mod postgres {
			use super::*;
			$(
				#[tokio::test(flavor = "multi_thread")]
				async fn $name() {
					let Some(backend) = PgBackend::connect_or_skip(stringify!($name)).await else {
						return;
					};
					flows::$name(Harness::from_adapters(backend.adapters(), backend.uow())).await;
				}
			)+
		}
	};
}

flow_tests!(
	published_events_reach_the_central_copy,
	repeated_rejections_trigger_the_ip_detection,
	a_factor_change_generates_a_credential_change_signal,
);
