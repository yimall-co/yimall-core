//! Lo que `authorization` necesita del registro: el scope base
//! `offline_access` (BR-021), la excepción de `ssf.manage` (FR-100, FR-101,
//! US-025) y el instante desde el que los tokens de un cliente suspendido
//! quedan revocados (FR-106 y BR-012 de `authorization`).

mod common;

#[allow(dead_code)]
#[path = "storage_contract/backends.rs"]
mod backends;

use common::*;
use serde_json::{Value, json};

/// Cuerpo web confidencial con los scopes y, si se indican, los grant types.
fn body(scope: &str, grant_types: Option<Value>) -> Value {
	let mut extra = json!({ "scope": scope });
	if let Some(grant_types) = grant_types {
		extra["grant_types"] = grant_types;
	}
	web_body_with(extra)
}

fn with_cc() -> Option<Value> {
	Some(json!(["authorization_code", "client_credentials"]))
}

// BR-021: `offline_access` es un scope base: un tercero lo conserva
#[tokio::test]
async fn br021_offline_access_is_a_base_scope() {
	let fx = Fixture::new();
	let json = ok_json(fx.register_open(&body("openid offline_access", None)).await);
	assert_eq!(scope_set(&json), vec!["offline_access", "openid"]);
}

// FR-039: sin scopes pedidos no se asigna `offline_access`
#[tokio::test]
async fn fr039_offline_access_is_not_assigned_by_default() {
	let fx = Fixture::new();
	let json = ok_json(fx.register_open(&web_body()).await);
	assert_eq!(scope_set(&json), vec!["email", "openid", "profile"]);
}

// FR-100: un cliente confidencial registra `ssf.manage` aunque sea tercero;
// uno público no
#[tokio::test]
async fn fr100_only_confidential_clients_can_register_ssf_manage() {
	let fx = Fixture::new();
	let confidential = ok_json(fx.register_open(&body("openid ssf.manage", None)).await);
	assert_eq!(scope_set(&confidential), vec!["openid", "ssf.manage"]);

	let public = merge(native_body(), json!({ "scope": "openid ssf.manage" }));
	let public = ok_json(fx.register_open(&public).await);
	assert_eq!(scope_set(&public), vec!["openid"]);
}

// FR-100: la degradación de un cliente confidencial conserva `ssf.manage`
#[tokio::test]
async fn fr100_promoting_and_demoting_keep_ssf_manage() {
	let fx = Fixture::new();
	let (id, _) = fx.registered_client(&body("openid ssf.manage", None)).await;
	fx.promote(&id).await;
	fx.demote(&id).await;
	assert_eq!(
		fx.admin.detail(&id).await.metadata.scope,
		"openid ssf.manage"
	);
}

// FR-101: registro abierto con `client_credentials` y el scope exacto
#[tokio::test]
async fn fr101_open_registration_accepts_client_credentials_with_only_ssf_manage() {
	let fx = Fixture::new();
	for grant_types in [
		json!(["client_credentials"]),
		json!(["authorization_code", "client_credentials"]),
	] {
		let response_types = if grant_types.as_array().is_some_and(|g| g.len() == 1) {
			json!([])
		} else {
			json!(["code"])
		};
		let request = merge(
			body("ssf.manage", Some(grant_types.clone())),
			json!({ "response_types": response_types }),
		);
		let json = ok_json(fx.register_open(&request).await);
		assert_eq!(json["grant_types"], grant_types);
		assert_eq!(scope_set(&json), vec!["ssf.manage"]);
	}
}

// FR-101, FR-021, FR-022: fuera del caso exacto se sigue rechazando
#[tokio::test]
async fn fr101_fr021_any_other_case_is_rejected() {
	let fx = Fixture::new();
	for scope in [
		"openid ssf.manage",
		"ssf.manage offline_access",
		"ssf.manage scope-inexistente",
		"openid profile",
		"",
	] {
		assert_invalid_client_metadata(fx.register_open(&body(scope, with_cc())).await);
	}
	let public = merge(
		native_body(),
		json!({ "scope": "ssf.manage", "grant_types": ["authorization_code", "client_credentials"] }),
	);
	assert_invalid_client_metadata(fx.register_open(&public).await);
	assert_eq!(fx.client_count().await, 0);
}

// FR-101: la actualización de un cliente sin initial access token
#[tokio::test]
async fn fr101_an_update_can_add_client_credentials_only_with_the_exact_scope() {
	let fx = Fixture::new();
	let (id, token) = fx.registered_client(&web_body()).await;
	let mut other = body("openid ssf.manage", with_cc());
	other["client_id"] = json!(id);
	assert_invalid_client_metadata(fx.put(&id, Some(&token), &other).await);

	let mut exact = body("ssf.manage", with_cc());
	exact["client_id"] = json!(id);
	let updated = ok_json(fx.put(&id, Some(&token), &exact).await);
	assert_eq!(updated["grant_types"], with_cc().unwrap());
	assert_eq!(updated["scope"], json!("ssf.manage"));
}

// BR-012 de `authorization`: la suspensión fija el instante y la
// reactivación no lo borra; una nueva suspensión lo adelanta
#[tokio::test]
async fn br012_suspension_records_tokens_invalid_before_and_reactivation_keeps_it() {
	let fx = Fixture::new();
	let (id, _) = fx.registered_client(&web_body()).await;
	let lookup = async || {
		fx.admin
			.lookup_client
			.handle(&id)
			.await
			.expect("el cliente existe")
			.tokens_invalid_before
	};
	assert_eq!(lookup().await, None);

	fx.advance(10);
	fx.suspend(&id).await;
	assert_eq!(lookup().await, Some(ts(T0 + 10)));

	fx.advance(10);
	fx.reactivate(&id).await;
	assert_eq!(lookup().await, Some(ts(T0 + 10)));

	fx.advance(10);
	fx.suspend(&id).await;
	assert_eq!(lookup().await, Some(ts(T0 + 30)));
}

// El instante sobrevive a la columna de PostgreSQL (se omite sin base)
mod postgres {
	use super::backends::PgBackend;
	use super::common::{FIXED_CLIENT_ID, ts};
	use identity_provider::client_registry::domain::{
		Actor, AlgorithmPolicy, Client, ClientId, ClientMetadata, ClientMetadataDraft,
		ClientSecretHash, RegistrationData, RegistrationOrigin, ScopeCatalog, TokenHash,
		TrustLevel, ValidationContext,
	};

	fn client() -> Client {
		let catalog = ScopeCatalog::default_mvp();
		let policy = AlgorithmPolicy::default_mvp();
		let draft = ClientMetadataDraft {
			redirect_uris: Some(vec!["https://panel.ejemplo.co/callback".to_owned()]),
			..ClientMetadataDraft::default()
		};
		let metadata = ClientMetadata::validate(
			draft,
			&ValidationContext {
				origin: RegistrationOrigin::Open,
				scope_catalog: &catalog,
				trust_level: TrustLevel::ThirdParty,
				algorithm_policy: &policy,
			},
		)
		.expect("metadatos válidos");
		Client::register(RegistrationData {
			client_id: ClientId::parse(FIXED_CLIENT_ID).expect("id"),
			metadata,
			origin: RegistrationOrigin::Open,
			secret_hash: Some(ClientSecretHash::from_bytes(vec![1; 32]).expect("hash")),
			registration_token_hash: TokenHash::from_bytes(vec![2; 32]).expect("hash"),
			issued_at: ts(1000),
		})
		.expect("cliente válido")
	}

	#[tokio::test(flavor = "multi_thread")]
	async fn br012_tokens_invalid_before_is_persisted_and_queried() {
		let Some(backend) = PgBackend::connect_or_skip("br012_tokens_invalid_before").await else {
			return;
		};
		let mut client = client();
		let id = client.id().clone();
		let mut tx = backend.uow().begin().await.expect("tx");
		tx.clients().insert(&client).await.expect("insertar");
		tx.commit().await.expect("confirmar");
		let detail = backend.queries().get_client(&id).await.expect("consulta");
		assert_eq!(detail.expect("existe").tokens_invalid_before, None);

		client
			.suspend(ts(2000), Actor::Administrator)
			.expect("suspender");
		let mut tx = backend.uow().begin().await.expect("tx");
		tx.clients().save(&client).await.expect("guardar");
		tx.commit().await.expect("confirmar");

		let mut tx = backend.uow().begin().await.expect("tx");
		let stored = tx.clients().get(&id).await.expect("leer").expect("existe");
		assert_eq!(stored.tokens_invalid_before(), Some(ts(2000)));
		drop(tx);
		let detail = backend.queries().get_client(&id).await.expect("consulta");
		assert_eq!(
			detail.expect("existe").tokens_invalid_before,
			Some(ts(2000))
		);
	}
}
