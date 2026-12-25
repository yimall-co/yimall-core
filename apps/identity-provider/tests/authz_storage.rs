//! In-memory adapters, audit trail and configuration of `authorization` (T-02).

use std::collections::HashMap;

use identity_provider::authorization::application::ports::{
	Entropy, TokenQueries, UnitOfWork, random,
};
use identity_provider::authorization::application::{parse_claims, record};
use identity_provider::authorization::domain::*;
use identity_provider::authorization::infrastructure::memory::InMemoryStore;
use identity_provider::authorization::infrastructure::{OsEntropy, resource_catalog_from};
use identity_provider::outbox::OutboxStore;
use identity_provider::shared_kernel::Timestamp;

const SUB: &str = "7d4f0c1e-3b52-4a0e-9a53-0c4b1f5f2a10";

fn at(offset: i64) -> Timestamp {
	Timestamp::from_epoch_secs(1_800_000_000 + offset)
}

fn client(raw: &str) -> ClientId {
	ClientId::parse(raw).unwrap()
}

fn family(seed: u8) -> RefreshFamily {
	let scopes = ScopeSet::parse("openid offline_access").unwrap();
	RefreshFamily::start(
		NewRefreshFamily {
			id: FamilyId::from_entropy([seed; 16]),
			client_id: client("app-web"),
			scopes,
			resources: ResourceSet::new([ResourceUri::parse("https://api.yimall.co").unwrap()])
				.unwrap(),
			claims: RequestedClaims::default(),
			authentication: UserAuthentication {
				sub: Subject::parse(SUB).unwrap(),
				auth_time: at(0),
				acr: Acr::Pwd,
				amr: Amr::new(vec!["pwd".into()]).unwrap(),
				sid: SessionId::parse("s-1").unwrap(),
			},
			code: AuthorizationCodeValue::from_entropy([1; 32]).hash(),
			token: RefreshTokenValue::from_entropy([seed; 32]).hash(),
		},
		at(0),
	)
}

#[tokio::test]
async fn a_transaction_dropped_without_commit_saves_nothing() {
	let store = InMemoryStore::new();
	let mut tx = store.begin().await.unwrap();
	tx.refresh_families().insert(&family(2)).await.unwrap();
	drop(tx);
	let sub = Subject::parse(SUB).unwrap();
	let ids = store.active_client_ids(&sub, at(1));
	assert!(ids.await.unwrap().is_empty());
}

// BR-006, FR-064, FR-138, FR-139: a rotated token still leads to its family,
// and the revocation commits with its audit and its outbox message
#[tokio::test]
async fn reuse_revokes_the_family_with_audit_and_outbox() {
	let store = InMemoryStore::new();
	let first = RefreshTokenValue::from_entropy([2; 32]).hash();
	let next = RefreshTokenValue::from_entropy([3; 32]).hash();
	let mut tx = store.begin().await.unwrap();
	let mut stored = family(2);
	tx.refresh_families().insert(&stored).await.unwrap();
	stored
		.rotate(&first, &client("app-web"), None, next.clone(), None, at(1))
		.unwrap();
	tx.refresh_families().save(&stored).await.unwrap();
	tx.commit().await.unwrap();

	let mut tx = store.begin().await.unwrap();
	let mut found = tx
		.refresh_families()
		.find_by_token_for_update(&first)
		.await
		.unwrap()
		.unwrap();
	assert!(found.pull_events().is_empty(), "storage keeps no events");
	assert_eq!(
		found.rotate(&first, &client("app-web"), None, next, None, at(2)),
		Err(RefreshError::Reused)
	);
	assert!(found.revoke(RevocationCause::RefreshTokenReuse, at(2)));
	tx.refresh_families().save(&found).await.unwrap();
	let revoked = found
		.pull_events()
		.into_iter()
		.filter_map(|event| match event {
			TokenEvent::Revoked(token) => Some(token),
			TokenEvent::Issued(_) => None,
		})
		.collect();
	let context = AuditContext {
		ip: Some("::ffff:203.0.113.7".parse().unwrap()),
		correlation_id: None,
	};
	for event in AuditEvent::revocations(revoked, &context) {
		record(tx.as_mut(), &event).await.unwrap();
	}
	tx.commit().await.unwrap();

	assert_eq!(store.audit_events().len(), 1);
	let pending = store.outbox().pending().await.unwrap();
	assert_eq!(pending.len(), 1);
	let message = &pending[0].message;
	assert_eq!(message.event_type, "tokens_revoked_refresh_token_reuse");
	assert_eq!(message.payload["sub"], SUB);
	assert_eq!(message.payload["client_id"], "app-web");
	assert_eq!(message.payload["client_ids"][0], "app-web");
	assert_eq!(message.payload["ip"], "203.0.113.7");
	assert!(message.payload.get("account_state").is_none());
	assert!(
		store
			.active_client_ids(&Subject::parse(SUB).unwrap(), at(3))
			.await
			.unwrap()
			.is_empty()
	);
}

// FR-112, FR-124
#[tokio::test]
async fn active_tokens_are_paged_by_a_hundred() {
	let store = InMemoryStore::new();
	let mut tx = store.begin().await.unwrap();
	for seed in 0..101 {
		tx.refresh_families().insert(&family(seed)).await.unwrap();
	}
	assert!(tx.refresh_families().insert(&family(0)).await.is_err());
	tx.commit().await.unwrap();
	let filter = TokenFilter::User(Subject::parse(SUB).unwrap());
	let first = store.active_tokens(&filter, 1, at(1)).await.unwrap();
	let second = store.active_tokens(&filter, 2, at(1)).await.unwrap();
	assert_eq!(
		(first.items.len(), second.items.len(), first.total),
		(100, 1, 101)
	);
	assert_eq!(
		store.clients_with_active_tokens(at(1)).await.unwrap(),
		[client("app-web")]
	);
}

// FR-050
#[tokio::test]
async fn a_client_assertion_jti_is_used_once_until_it_expires() {
	let store = InMemoryStore::new();
	let assertion = UsedAssertion::new(client("svc-jwt"), "j-1", at(60)).unwrap();
	let mut tx = store.begin().await.unwrap();
	let seen = tx.used_assertions();
	assert!(seen.record_if_new(&assertion, at(0)).await.unwrap());
	assert!(!seen.record_if_new(&assertion, at(59)).await.unwrap());
	assert!(seen.record_if_new(&assertion, at(60)).await.unwrap());
}

// FR-016
#[test]
fn the_claims_parameter_must_be_the_object_of_the_specification() {
	for bad in [
		"{\"userinfo\":",
		"[1, 2]",
		"{\"id_token\": 1}",
		"{\"userinfo\": {\"a\": 1}}",
	] {
		assert_eq!(
			parse_claims(bad),
			Err(ProtocolError::InvalidRequest),
			"{bad}"
		);
	}
	let claims = parse_claims(
		r#"{"id_token": {"acr": {"essential": true, "values": ["mfa"]}}, "userinfo": {"email": null}, "x": 1}"#,
	)
	.unwrap();
	assert_eq!(claims.essential_acr_values(), [Acr::Mfa]);
	assert!(!claims.accepts_acr(Acr::Pwd));
	assert_eq!(claims.userinfo[0].name, "email");
}

// BR-011
#[test]
fn the_catalog_is_read_from_the_configuration() {
	let load = |pairs: &[(&str, &str)]| {
		let map: HashMap<String, String> = pairs
			.iter()
			.map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
			.collect();
		resource_catalog_from(|name| map.get(name).cloned())
	};
	let servers = "rs-api=https://api.yimall.co, rs-billing=https://billing.yimall.co";
	let list = "IDP_AUTHZ_RESOURCE_SERVERS";
	let default = "IDP_AUTHZ_DEFAULT_RESOURCE_SERVER";
	assert_eq!(load(&[]), Ok(None));
	assert_eq!(load(&[(list, " "), (default, "")]), Ok(None));
	let catalog = load(&[(list, servers), (default, "https://api.yimall.co")])
		.unwrap()
		.unwrap();
	assert_eq!(catalog.servers().len(), 2);
	assert_eq!(catalog.default_uri().as_str(), "https://api.yimall.co");
	for bad in [
		&[(list, servers)][..],
		&[(default, "https://api.yimall.co")],
		&[(list, servers), (default, "https://otro.example.com")],
		&[(list, "rs-api"), (default, "https://api.yimall.co")],
		&[(list, "rs-api=/api"), (default, "/api")],
	] {
		assert!(load(bad).is_err(), "{bad:?}");
	}
}

#[test]
fn the_system_entropy_yields_different_values() {
	let entropy: &dyn Entropy = &OsEntropy;
	assert_ne!(
		random::<32>(entropy).unwrap(),
		random::<32>(entropy).unwrap()
	);
}
