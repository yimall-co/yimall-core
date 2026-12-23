//! End-to-end contract `authentication` -> outbox -> relay -> central copy of
//! `audit-and-security` (FR-106, BR-034, decision 3): what authentication
//! publishes reaches the central copy once per event with the origin
//! `authentication` and its fields; what stays local (`credentials_rejected`,
//! `totp_rejected`) never arrives; the failures are not double counted by the
//! detections. Authentication runs over memory and, with `TEST_DATABASE_URL`,
//! over PostgreSQL; the central copy is in memory.

#[allow(dead_code)]
#[path = "authn_storage_contract/backends.rs"]
mod backends;
#[allow(dead_code)]
#[path = "authn_storage_contract/harness.rs"]
mod harness;

use std::sync::Arc;

use backends::{MemoryBackend, PgBackend};
use harness::{ANA, ANA_PASSWORD, FlowHarness};
use identity_provider::audit_and_security::application::ports::EventFilter;
use identity_provider::audit_and_security::domain::{EventType, OriginContext};
use identity_provider::audit_and_security::infrastructure::AuditAdapters;
use identity_provider::authentication::application::ports::Clock;
use identity_provider::authentication::domain::BrowserId;
use identity_provider::outbox::{OutboxRelay, SubscriberRegistry};

struct Central {
	adapters: AuditAdapters,
	relay: OutboxRelay,
}

fn central(h: &FlowHarness) -> Central {
	let adapters = AuditAdapters::in_memory();
	let subscriber = adapters.central_copy_subscriber(OriginContext::Authentication);
	let registry = subscriber
		.approved_types()
		.sorted()
		.into_iter()
		.fold(SubscriberRegistry::new(), |registry, event_type| {
			registry.subscribe(event_type, subscriber.clone())
		});
	let clock = h.clock.clone();
	let relay = OutboxRelay::new(
		Arc::clone(&h.stores.outbox),
		registry,
		Arc::new(move || clock.now()),
	);
	Central { adapters, relay }
}

async fn drain(central: &Central) {
	for _ in 0..500 {
		if !central.relay.poll_once().await.expect("poll").progress() {
			return;
		}
	}
	panic!("the relay does not finish");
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

macro_rules! flow_tests {
	($($name:ident),+ $(,)?) => {
		mod memory {
			use super::*;
			$(
				#[tokio::test(flavor = "multi_thread")]
				async fn $name() {
					let backend = MemoryBackend::new();
					super::$name(FlowHarness::new(backend.stores())).await;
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
					super::$name(FlowHarness::new(backend.stores())).await;
				}
			)+
		}
	};
}

flow_tests!(
	published_events_reach_the_central_copy_once,
	local_only_events_never_reach_the_central_copy,
	every_documented_literal_is_approved_for_the_origin,
);

// FR-106: login and closing arrive with origin, subject and IP
async fn published_events_reach_the_central_copy_once(h: FlowHarness) {
	let central = central(&h);
	let browser = BrowserId::generate().unwrap();
	let sid = h.sign_in(ANA, ANA_PASSWORD, &browser).await;
	h.flow
		.confirm_logout(&h.cookies(&browser), &sid)
		.await
		.unwrap();
	drain(&central).await;
	assert_eq!(stored(&central, "login_succeeded").await, 1);
	assert_eq!(stored(&central, "session_closed").await, 1);
	let event = &central
		.adapters
		.queries
		.search(
			&EventFilter {
				event_type: Some(EventType::parse("login_succeeded").unwrap()),
				..EventFilter::default()
			},
			1,
		)
		.await
		.unwrap()
		.events[0];
	assert_eq!(event.origin(), OriginContext::Authentication);
	assert_eq!(
		event.subject().map(|s| s.as_str()),
		Some(h.sub(ANA).as_str())
	);
	assert_eq!(
		event.ip().map(|ip| ip.to_string()).as_deref(),
		Some(harness::IP)
	);
	assert!(h.stores.outbox.pending().await.unwrap().is_empty());
	// a second drain does not duplicate
	drain(&central).await;
	assert_eq!(stored(&central, "login_succeeded").await, 1);
}

// decision 3: identity publishes the credential failures, not this context;
// the lockout is ours and arrives once
async fn local_only_events_never_reach_the_central_copy(h: FlowHarness) {
	let central = central(&h);
	let browser = BrowserId::generate().unwrap();
	for n in 0..10 {
		let request = h.request(&format!("req-{n}"), "");
		let _ = h.login(&request, ANA, "wrong", &browser).await;
	}
	drain(&central).await;
	assert_eq!(stored(&central, "credentials_rejected").await, 0);
	assert_eq!(stored(&central, "login_blocked").await, 1);
}

// BR-001: the approved list of the origin is exactly the documented one
async fn every_documented_literal_is_approved_for_the_origin(h: FlowHarness) {
	let central = central(&h);
	let subscriber = central
		.adapters
		.central_copy_subscriber(OriginContext::Authentication);
	let mut approved = subscriber.approved_types().sorted();
	approved.sort();
	let mut documented: Vec<String> = OriginContext::Authentication
		.documented_event_types()
		.iter()
		.map(|s| (*s).to_owned())
		.collect();
	documented.sort();
	assert_eq!(approved, documented);
	assert!(
		!approved
			.iter()
			.any(|t| *t == "credentials_rejected" || *t == "totp_rejected")
	);
}
