//! US-018 (nivel de confianza) y US-019 (rotación del client_secret por el
//! administrador): FR-070, FR-078, FR-080…FR-084, BR-001, BR-007, BR-021,
//! NFR-002, con los handlers reales de administración.

mod common;

use common::*;
use identity_provider::client_registry::application::ports::SecretHasher;
use identity_provider::client_registry::application::queries::ClientSummary;
use identity_provider::client_registry::application::{
	AdminError, RegistryConfig, SecretVerification,
};
use identity_provider::client_registry::domain::{
	ClientStatus, ScopeCatalog, ScopeSet, TrustLevel,
};
use serde_json::{Value, json};

#[derive(Debug, Clone, Copy)]
enum Level {
	Promote,
	Demote,
}

async fn change_level(
	fx: &Fixture,
	op: Level,
	auth: Option<&str>,
	id: &str,
) -> Result<ClientSummary, AdminError> {
	let command = AdminUseCases::command(auth, id);
	match op {
		Level::Promote => fx.admin.promote_client.handle(command).await,
		Level::Demote => fx.admin.demote_client.handle(command).await,
	}
}

/// Catálogo con un scope `X` que no es base (BR-021).
fn catalog_with_x() -> ScopeCatalog {
	ScopeCatalog::new(
		ScopeSet::parse("openid profile email X").unwrap(),
		ScopeSet::parse("openid profile email").unwrap(),
	)
	.unwrap()
}

fn fixture_with_x() -> Fixture {
	Fixture::with_config(
		RegistryConfig::new(REGISTRATION_ENDPOINT).with_scope_catalog(catalog_with_x()),
	)
}

async fn trust_of(fx: &Fixture, id: &str) -> TrustLevel {
	fx.client(id)
		.await
		.expect("el cliente existe")
		.trust_level()
}

async fn scopes_of(fx: &Fixture, id: &str) -> Vec<String> {
	let mut scopes: Vec<String> = fx
		.admin
		.detail(id)
		.await
		.metadata
		.scope
		.split_whitespace()
		.map(str::to_owned)
		.collect();
	scopes.sort();
	scopes
}

fn put_body(id: &str, extra: Value) -> Value {
	merge(web_body(), merge(json!({ "client_id": id }), extra))
}

// ---- US-018: nivel de confianza ------------------------------------------

// FR-080, BR-001: promover un cliente tercero lo deja como propio
#[tokio::test]
async fn fr080_br001_promoting_a_third_party_client_makes_it_first_party() {
	let fx = Fixture::new();
	let (id, _) = fx.registered_client(&web_body()).await;
	assert_eq!(trust_of(&fx, &id).await, TrustLevel::ThirdParty);
	let summary = change_level(&fx, Level::Promote, Some(ADMIN_AUTH), &id)
		.await
		.unwrap();
	assert_eq!(summary.trust_level, TrustLevel::FirstParty);
	assert_eq!(trust_of(&fx, &id).await, TrustLevel::FirstParty);
}

// FR-081, BR-001: degradar un cliente propio lo deja como tercero
#[tokio::test]
async fn fr081_br001_demoting_a_first_party_client_makes_it_third_party() {
	let fx = Fixture::new();
	let (id, _) = fx.registered_client(&web_body()).await;
	fx.promote(&id).await;
	let summary = change_level(&fx, Level::Demote, Some(ADMIN_AUTH), &id)
		.await
		.unwrap();
	assert_eq!(summary.trust_level, TrustLevel::ThirdParty);
	assert_eq!(trust_of(&fx, &id).await, TrustLevel::ThirdParty);
}

// FR-082, BR-021: degradar recorta los scopes a los base del nivel tercero
#[tokio::test]
async fn fr082_br021_demoting_trims_the_scopes_to_the_base_ones() {
	let fx = fixture_with_x();
	let (id, rat) = fx.registered_client(&web_body()).await;
	fx.promote(&id).await;
	// Con nivel propio el cliente se queda con `X` al actualizarse.
	let updated = ok_json(
		fx.put(
			&id,
			Some(&rat),
			&put_body(&id, json!({ "scope": "openid profile X" })),
		)
		.await,
	);
	assert_eq!(scope_set(&updated), ["X", "openid", "profile"]);
	assert_eq!(scopes_of(&fx, &id).await, ["X", "openid", "profile"]);

	fx.demote(&id).await;
	assert_eq!(scopes_of(&fx, &id).await, ["openid", "profile"]);
}

// FR-082, BR-021: promover conserva los scopes y no añade ninguno
#[tokio::test]
async fn fr082_br021_promoting_keeps_the_scopes_and_adds_none() {
	let fx = fixture_with_x();
	let requested = web_body_with(json!({ "scope": "openid profile email X" }));
	let registered = ok_json(fx.register_open(&requested).await);
	let id = registered["client_id"].as_str().unwrap().to_owned();
	assert_eq!(
		scopes_of(&fx, &id).await,
		["email", "openid", "profile"],
		"tercero: sin X"
	);

	fx.promote(&id).await;
	assert_eq!(scopes_of(&fx, &id).await, ["email", "openid", "profile"]);
}

// FR-078: un cliente revocado no admite cambios de nivel de confianza
#[tokio::test]
async fn fr078_a_revoked_client_admits_no_trust_level_change() {
	for (initial_promoted, op) in [(false, Level::Promote), (true, Level::Demote)] {
		let fx = Fixture::new();
		let (id, _) = fx.registered_client(&web_body()).await;
		if initial_promoted {
			fx.promote(&id).await;
		}
		let before = trust_of(&fx, &id).await;
		fx.revoke(&id).await;
		let audit = fx.audit().await.len();
		assert_conflict(change_level(&fx, op, Some(ADMIN_AUTH), &id).await);
		assert_eq!(trust_of(&fx, &id).await, before, "{op:?}");
		assert_eq!(fx.audit().await.len(), audit, "{op:?}");
	}
}

// D-12: promover a un cliente ya propio o degradar a uno ya tercero es conflicto
#[tokio::test]
async fn d12_promoting_a_first_party_or_demoting_a_third_party_is_a_conflict() {
	let fx = Fixture::new();
	let (id, _) = fx.registered_client(&web_body()).await;
	assert_conflict(change_level(&fx, Level::Demote, Some(ADMIN_AUTH), &id).await);
	fx.promote(&id).await;
	assert_conflict(change_level(&fx, Level::Promote, Some(ADMIN_AUTH), &id).await);
	assert_eq!(trust_of(&fx, &id).await, TrustLevel::FirstParty);
	assert_eq!(
		fx.audit_types()
			.await
			.iter()
			.filter(|t| *t == "client_promoted")
			.count(),
		1
	);
}

// FR-080: un cliente suspendido (no revocado) sí admite el cambio de nivel y
// conserva su estado
#[tokio::test]
async fn fr080_a_suspended_client_can_be_promoted_and_stays_suspended() {
	let fx = Fixture::new();
	let (id, _) = fx.registered_client(&web_body()).await;
	fx.suspend(&id).await;
	let summary = change_level(&fx, Level::Promote, Some(ADMIN_AUTH), &id)
		.await
		.unwrap();
	assert_eq!(summary.status, ClientStatus::Suspended);
	assert_eq!(summary.trust_level, TrustLevel::FirstParty);
}

// D-11: cliente inexistente o client_id mal formado → no encontrado
#[tokio::test]
async fn d11_trust_changes_of_an_unknown_client_are_not_found() {
	let fx = Fixture::new();
	for op in [Level::Promote, Level::Demote] {
		assert_not_found(change_level(&fx, op, Some(ADMIN_AUTH), OTHER_CLIENT_ID).await);
		assert_not_found(change_level(&fx, op, Some(ADMIN_AUTH), "corto").await);
	}
}

// FR-070: sin autenticar como administrador no se ejecuta nada
#[tokio::test]
async fn fr070_an_unauthenticated_trust_change_runs_nothing() {
	let fx = Fixture::new();
	let (id, _) = fx.registered_client(&web_body()).await;
	let (begins, audit) = (fx.begins(), fx.audit().await.len());
	assert_unauthenticated(change_level(&fx, Level::Promote, None, &id).await);
	assert_forbidden(change_level(&fx, Level::Promote, Some(USER_AUTH), &id).await);
	assert_eq!(fx.begins(), begins);
	assert_eq!(fx.audit().await.len(), audit);
	assert_eq!(trust_of(&fx, &id).await, TrustLevel::ThirdParty);
}

// FR-080, FR-081, SPEC sección 13: si falla el almacenamiento no cambia nada
#[tokio::test]
async fn fr080_fr081_a_storage_failure_changes_neither_the_level_nor_the_scopes() {
	let fx = fixture_with_x();
	let (id, rat) = fx.registered_client(&web_body()).await;
	fx.promote(&id).await;
	ok_json(
		fx.put(
			&id,
			Some(&rat),
			&put_body(&id, json!({ "scope": "openid X" })),
		)
		.await,
	);
	let (audit, published) = (fx.audit().await.len(), fx.publisher.published().len());

	fx.store.fail_next_commit();
	assert_unavailable(change_level(&fx, Level::Demote, Some(ADMIN_AUTH), &id).await);
	assert_eq!(trust_of(&fx, &id).await, TrustLevel::FirstParty);
	assert_eq!(scopes_of(&fx, &id).await, ["X", "openid"]);
	assert_eq!(fx.audit().await.len(), audit);
	assert_eq!(fx.publisher.published().len(), published);

	let (fresh, _) = fx.registered_client(&web_body()).await;
	fx.store.fail_next_commit();
	assert_unavailable(change_level(&fx, Level::Promote, Some(ADMIN_AUTH), &fresh).await);
	assert_eq!(trust_of(&fx, &fresh).await, TrustLevel::ThirdParty);
}

// ---- US-019: rotación del client_secret -------------------------------------

async fn secret_client_with(fx: &Fixture, method: &str) -> (String, String, String) {
	let body = web_body_with(json!({ "token_endpoint_auth_method": method }));
	let json = ok_json(fx.register_open(&body).await);
	(
		json["client_id"].as_str().unwrap().to_owned(),
		json["registration_access_token"]
			.as_str()
			.unwrap()
			.to_owned(),
		json["client_secret"].as_str().unwrap().to_owned(),
	)
}

// FR-083, BR-007: la rotación genera un secreto nuevo distinto y el anterior
// deja de coincidir de inmediato
#[tokio::test]
async fn fr083_br007_rotation_issues_a_new_secret_and_kills_the_old_one() {
	for method in ["client_secret_basic", "client_secret_post"] {
		let fx = Fixture::new();
		let (id, _, old) = secret_client_with(&fx, method).await;
		assert_eq!(
			fx.verify(&id, &old).await.unwrap(),
			SecretVerification::Matches
		);

		let rotated = fx
			.admin
			.rotate_secret
			.handle(AdminUseCases::command(Some(ADMIN_AUTH), &id))
			.await
			.unwrap();
		assert_eq!(rotated.client_id().as_str(), id);
		let new = rotated.client_secret().expose().to_owned();
		assert_ne!(new, old, "{method}");

		assert_eq!(
			fx.verify(&id, &old).await.unwrap(),
			SecretVerification::DoesNotMatch,
			"{method}"
		);
		assert_eq!(
			fx.verify(&id, &new).await.unwrap(),
			SecretVerification::Matches,
			"{method}"
		);
	}
}

// NFR-002: el secreto rotado se guarda solo como hash y no aparece en el
// `Debug` del cliente ni de la respuesta
#[tokio::test]
async fn nfr002_the_rotated_secret_is_stored_only_as_a_hash() {
	let fx = Fixture::new();
	let (id, _, _) = secret_client_with(&fx, "client_secret_basic").await;
	let rotated = fx
		.admin
		.rotate_secret
		.handle(AdminUseCases::command(Some(ADMIN_AUTH), &id))
		.await
		.unwrap();
	let new = rotated.client_secret().expose();
	let stored = fx.client(&id).await.unwrap();
	assert_eq!(
		stored.secret_hash().unwrap().as_bytes(),
		fx.hasher.hash_client_secret(new).unwrap().as_bytes()
	);
	assert!(!format!("{stored:?} {rotated:?} {:?}", fx.audit().await).contains(new));
}

// FR-083, FR-074: el secreto rotado se entrega una sola vez
#[tokio::test]
async fn fr083_fr074_the_rotated_secret_is_delivered_only_once() {
	let fx = Fixture::new();
	let (id, rat, _) = secret_client_with(&fx, "client_secret_basic").await;
	let new = fx.rotate(&id).await;
	let detail = format!("{:?}", fx.admin.detail(&id).await);
	assert!(!detail.contains(&new), "{detail}");
	assert!(!detail.contains("client_secret\""));
	let read = fx
		.read(&id, Some(&rat))
		.await
		.unwrap()
		.to_json()
		.to_string();
	assert!(!read.contains(&new), "{read}");
	assert!(!read.contains("\"client_secret\""), "{read}");
}

// FR-084: la rotación se rechaza en clientes `none` y `private_key_jwt`; no se
// genera ningún secreto
#[tokio::test]
async fn fr084_rotation_is_rejected_for_clients_without_a_secret() {
	let fx = Fixture::new();
	let native = ok_json(fx.register_open(&native_body()).await);
	let backend = ok_json(
		fx.register_open(&web_body_with(json!({
			"token_endpoint_auth_method": "private_key_jwt",
			"jwks_uri": "https://panel.ejemplo.co/jwks.json",
		})))
		.await,
	);
	for json in [&native, &backend] {
		let id = json["client_id"].as_str().unwrap();
		let audit = fx.audit().await.len();
		let result = fx
			.admin
			.rotate_secret
			.handle(AdminUseCases::command(Some(ADMIN_AUTH), id))
			.await;
		assert_eq!(result.unwrap_err(), AdminError::ClientHasNoSecret);
		assert!(!fx.client(id).await.unwrap().has_secret());
		assert_eq!(fx.audit().await.len(), audit);
	}
}

// D-12: rotar el secreto de un cliente suspendido o revocado es conflicto y
// el secreto vigente no cambia
#[tokio::test]
async fn d12_rotation_of_a_suspended_or_revoked_client_is_a_conflict() {
	let fx = Fixture::new();
	let (suspended, _, secret_s) = secret_client_with(&fx, "client_secret_basic").await;
	let (revoked, _, secret_r) = secret_client_with(&fx, "client_secret_post").await;
	fx.suspend(&suspended).await;
	fx.revoke(&revoked).await;
	for (id, secret) in [(&suspended, &secret_s), (&revoked, &secret_r)] {
		assert_conflict(
			fx.admin
				.rotate_secret
				.handle(AdminUseCases::command(Some(ADMIN_AUTH), id))
				.await,
		);
		// El secreto vigente de un suspendido sigue siendo el mismo.
		if id == &suspended {
			assert_eq!(
				fx.verify(id, secret).await.unwrap(),
				SecretVerification::Matches
			);
		}
	}
}

// D-11: cliente inexistente o client_id mal formado → no encontrado
#[tokio::test]
async fn d11_rotation_of_an_unknown_client_is_not_found() {
	let fx = Fixture::new();
	for id in [OTHER_CLIENT_ID, "corto", ""] {
		assert_not_found(
			fx.admin
				.rotate_secret
				.handle(AdminUseCases::command(Some(ADMIN_AUTH), id))
				.await,
		);
	}
}

// FR-070: sin autenticar como administrador no se rota y el secreto vigente
// sigue valiendo
#[tokio::test]
async fn fr070_an_unauthenticated_rotation_runs_nothing() {
	let fx = Fixture::new();
	let (id, _, secret) = secret_client_with(&fx, "client_secret_basic").await;
	let (begins, audit) = (fx.begins(), fx.audit().await.len());
	for (header, forbidden) in [(None, false), (Some(USER_AUTH), true)] {
		let result = fx
			.admin
			.rotate_secret
			.handle(AdminUseCases::command(header, &id))
			.await;
		if forbidden {
			assert_forbidden(result);
		} else {
			assert_unauthenticated(result);
		}
	}
	assert_eq!(fx.begins(), begins);
	assert_eq!(fx.audit().await.len(), audit);
	assert_eq!(
		fx.verify(&id, &secret).await.unwrap(),
		SecretVerification::Matches
	);
}

// FR-083, SPEC sección 13: si falla el almacenamiento el secreto no cambia, ni
// hay auditoría o evento, y el valor generado no llega a valer
#[tokio::test]
async fn fr083_a_storage_failure_keeps_the_old_secret() {
	let fx = Fixture::new();
	let (id, _, secret) = secret_client_with(&fx, "client_secret_basic").await;
	let (audit, published) = (fx.audit().await.len(), fx.publisher.published().len());
	fx.store.fail_next_commit();
	assert_unavailable(
		fx.admin
			.rotate_secret
			.handle(AdminUseCases::command(Some(ADMIN_AUTH), &id))
			.await,
	);
	assert_eq!(
		fx.verify(&id, &secret).await.unwrap(),
		SecretVerification::Matches
	);
	assert_eq!(fx.audit().await.len(), audit);
	assert_eq!(fx.publisher.published().len(), published);
}

// FR-083, BR-007: tras la rotación del administrador, un PUT que presente el
// secreto anterior se rechaza (FR-060) y el nuevo se acepta
#[tokio::test]
async fn fr083_fr060_after_rotation_the_client_must_present_the_new_secret_on_update() {
	let fx = Fixture::new();
	let (id, rat, old) = secret_client_with(&fx, "client_secret_basic").await;
	let new = fx.rotate(&id).await;
	let with_old = put_body(
		&id,
		json!({ "client_secret": old, "token_endpoint_auth_method": "client_secret_basic" }),
	);
	assert_invalid_client_metadata(fx.put(&id, Some(&rat), &with_old).await);
	let with_new = put_body(
		&id,
		json!({ "client_secret": new, "token_endpoint_auth_method": "client_secret_basic" }),
	);
	assert!(fx.put(&id, Some(&rat), &with_new).await.is_ok());
}
