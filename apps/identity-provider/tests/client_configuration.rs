//! US-011 (lectura), US-012 (actualización) y US-014 (eliminación) del
//! registro de configuración del cliente (RFC 7592).

mod common;

use std::sync::Barrier;
use std::thread;

use common::*;
use identity_provider::client_registry::application::RegistryConfig;
use identity_provider::client_registry::application::ports::{DomainEvent, SecretHasher};
use identity_provider::client_registry::domain::{ClientEvent, ScopeCatalog, ScopeSet};
use identity_provider::shared_kernel::DomainError;
use serde_json::{Value, json};

/// Cliente de origen abierto con método `client_secret_basic`, como el de
/// los antecedentes de las historias. Devuelve `(client_id, rat, secret)`.
async fn open_client(fx: &Fixture) -> (String, String, String) {
	let body = json!({
		"redirect_uris": ["https://panel.ejemplo.co/callback"],
		"token_endpoint_auth_method": "client_secret_basic",
		"client_name": "Panel de flota",
		"contacts": ["flota@ejemplo.co"],
	});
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

fn update_body(client_id: &str, extra: Value) -> Value {
	merge(
		json!({
			"client_id": client_id,
			"redirect_uris": ["https://panel.ejemplo.co/callback"],
			"token_endpoint_auth_method": "client_secret_basic",
			"client_name": "Panel de flota",
			"contacts": ["flota@ejemplo.co"],
		}),
		extra,
	)
}

// ---- US-011: lectura ---------------------------------------------------------------

// FR-055: un cliente activo lee todos sus metadatos registrados
#[tokio::test]
async fn fr055_an_active_client_reads_all_its_registered_metadata() {
	let fx = Fixture::new();
	let (id, rat, _) = open_client(&fx).await;
	let json = ok_json(fx.read(&id, Some(&rat)).await);
	assert_eq!(json["client_id"], id.as_str());
	assert_eq!(json["client_name"], "Panel de flota");
	assert_eq!(
		json["redirect_uris"],
		json!(["https://panel.ejemplo.co/callback"])
	);
	assert_eq!(json["contacts"], json!(["flota@ejemplo.co"]));
	assert_eq!(json["token_endpoint_auth_method"], "client_secret_basic");
	assert_eq!(
		json["registration_client_uri"],
		format!("{REGISTRATION_ENDPOINT}/{id}")
	);
	assert_eq!(json["client_id_issued_at"], T0);
}

// FR-056, NFR-002: la lectura nunca incluye el client_secret (ni un token nuevo)
#[tokio::test]
async fn fr056_nfr002_a_read_never_includes_the_client_secret() {
	let fx = Fixture::new();
	let (id, rat, secret) = open_client(&fx).await;
	let json = ok_json(fx.read(&id, Some(&rat)).await);
	assert!(json.get("client_secret").is_none());
	assert!(json.get("client_secret_expires_at").is_none());
	assert!(json.get("registration_access_token").is_none());
	assert!(!json.to_string().contains(&secret));
}

// FR-055: la lectura es idempotente y no rota el token
#[tokio::test]
async fn fr055_a_read_does_not_rotate_the_token_nor_audit() {
	let fx = Fixture::new();
	let (id, rat, _) = open_client(&fx).await;
	let events_before = fx.audit().await.len();
	ok_json(fx.read(&id, Some(&rat)).await);
	ok_json(fx.read(&id, Some(&rat)).await);
	assert_eq!(fx.audit().await.len(), events_before);
	assert_eq!(fx.publisher.published().len(), 1, "solo el registro");
}

// FR-067: sin un registration access token válido del propio cliente se responde 401
#[tokio::test]
async fn fr067_without_a_valid_own_token_every_operation_is_unauthenticated() {
	let fx = Fixture::new();
	let (id, _rat, _) = open_client(&fx).await;
	let other = ok_json(fx.register_as(IP_B, None, &web_body()).await);
	let other_rat = other["registration_access_token"].as_str().unwrap();

	let attempts: [Option<&str>; 3] = [None, Some("rat-zzz"), Some(other_rat)];
	for token in attempts {
		assert_unauthenticated(fx.read(&id, token).await);
		assert_unauthenticated(fx.put(&id, token, &update_body(&id, json!({}))).await);
		assert_unauthenticated(fx.remove(&id, token).await);
	}
	// Nada cambió.
	assert_eq!(fx.client(&id).await.unwrap().status().as_str(), "active");
}

// FR-067: un client_id mal formado o inexistente no revela su existencia (401)
#[tokio::test]
async fn fr067_a_malformed_or_unknown_client_id_is_unauthenticated() {
	let fx = Fixture::new();
	let (_id, rat, _) = open_client(&fx).await;
	for client_id in [
		"",
		"corto",
		"no-alfanumerico-con-guiones-0000000000",
		OTHER_CLIENT_ID,
	] {
		assert_unauthenticated(fx.read(client_id, Some(&rat)).await);
		assert_unauthenticated(fx.put(client_id, Some(&rat), &web_body()).await);
		assert_unauthenticated(fx.remove(client_id, Some(&rat)).await);
	}
}

// FR-067: el token no autoriza si el cliente no existe, aunque sea válido para otro
#[tokio::test]
async fn fr067_an_unknown_client_and_a_wrong_token_look_the_same() {
	let fx = Fixture::new();
	let (id, _rat, _) = open_client(&fx).await;
	let unknown = fx.read(OTHER_CLIENT_ID, Some("rat-zzz")).await.unwrap_err();
	let wrong = fx.read(&id, Some("rat-zzz")).await.unwrap_err();
	assert!(matches!(unknown, DomainError::Unauthenticated { .. }));
	assert!(matches!(wrong, DomainError::Unauthenticated { .. }));
}

// FR-068: un cliente revocado recibe 401 en su endpoint de configuración
#[tokio::test]
async fn fr068_a_revoked_client_is_unauthenticated() {
	let fx = Fixture::new();
	let (id, rat, _) = open_client(&fx).await;
	fx.revoke(&id).await;
	assert_unauthenticated(fx.read(&id, Some(&rat)).await);
	assert_unauthenticated(fx.put(&id, Some(&rat), &update_body(&id, json!({}))).await);
	assert_unauthenticated(fx.remove(&id, Some(&rat)).await);
}

// FR-069, BR-011: un cliente suspendido recibe 403
#[tokio::test]
async fn fr069_br011_a_suspended_client_is_forbidden() {
	let fx = Fixture::new();
	let (id, rat, _) = open_client(&fx).await;
	fx.suspend(&id).await;
	assert_forbidden(fx.read(&id, Some(&rat)).await);
	assert_forbidden(fx.put(&id, Some(&rat), &update_body(&id, json!({}))).await);
	assert_forbidden(fx.remove(&id, Some(&rat)).await);
	assert_eq!(fx.client(&id).await.unwrap().status().as_str(), "suspended");
}

// FR-069, FR-067: un cliente suspendido con un token equivocado recibe 401, no 403
#[tokio::test]
async fn fr069_a_suspended_client_with_a_wrong_token_does_not_reveal_its_state() {
	let fx = Fixture::new();
	let (id, _rat, _) = open_client(&fx).await;
	fx.suspend(&id).await;
	assert_unauthenticated(fx.read(&id, Some("rat-zzz")).await);
}

// ---- US-012: actualización ---------------------------------------------------------------

// FR-057: la actualización reemplaza todos los metadatos por los enviados
#[tokio::test]
async fn fr057_an_update_replaces_all_the_metadata() {
	let fx = Fixture::new();
	let (id, rat, _) = open_client(&fx).await;
	let body = json!({
		"client_id": id,
		"redirect_uris": ["https://panel.ejemplo.co/nuevo-callback"],
		"token_endpoint_auth_method": "client_secret_basic",
		"client_name": "Panel de flota v2",
	});
	let json = ok_json(fx.put(&id, Some(&rat), &body).await);
	assert_eq!(json["client_name"], "Panel de flota v2");
	let stored = fx.client(&id).await.unwrap();
	assert_eq!(
		stored
			.metadata()
			.redirect_uris()
			.iter()
			.next()
			.unwrap()
			.as_str(),
		"https://panel.ejemplo.co/nuevo-callback"
	);
	assert!(
		stored.metadata().contacts().is_empty(),
		"contacts se eliminó"
	);
	assert_eq!(
		fx.read(&id, json["registration_access_token"].as_str())
			.await
			.unwrap()
			.to_json()["client_name"],
		"Panel de flota v2"
	);
}

// FR-057: la actualización admite que se omita client_id (RFC 7592 lo exige,
// pero omitirlo no cambia el identificador)
#[tokio::test]
async fn fr057_the_url_client_id_is_authoritative_when_the_body_omits_it() {
	let fx = Fixture::new();
	let (id, rat, _) = open_client(&fx).await;
	let mut body = update_body(&id, json!({ "client_name": "Sin id" }));
	body.as_object_mut().unwrap().remove("client_id");
	let json = ok_json(fx.put(&id, Some(&rat), &body).await);
	assert_eq!(json["client_id"], id.as_str());
}

// FR-061, BR-008: cada actualización exitosa rota el registration access token
#[tokio::test]
async fn fr061_br008_each_update_rotates_the_registration_access_token() {
	let fx = Fixture::new();
	let (id, rat, _) = open_client(&fx).await;
	let json = ok_json(fx.put(&id, Some(&rat), &update_body(&id, json!({}))).await);
	let new_rat = json["registration_access_token"].as_str().unwrap();
	assert_ne!(new_rat, rat);
	assert_unauthenticated(fx.read(&id, Some(&rat)).await);
	assert!(fx.read(&id, Some(new_rat)).await.is_ok());
	// El token anterior tampoco sirve para actualizar de nuevo.
	assert_unauthenticated(fx.put(&id, Some(&rat), &update_body(&id, json!({}))).await);
}

// FR-056: la respuesta de la actualización no incluye el client_secret vigente
#[tokio::test]
async fn fr056_an_update_response_does_not_include_the_current_secret() {
	let fx = Fixture::new();
	let (id, rat, secret) = open_client(&fx).await;
	let json = ok_json(fx.put(&id, Some(&rat), &update_body(&id, json!({}))).await);
	assert!(json.get("client_secret").is_none());
	assert!(json.get("client_secret_expires_at").is_none());
	assert!(!json.to_string().contains(&secret));
	let stored_client = fx.client(&id).await.unwrap();
	assert!(
		fx.hasher
			.hash_client_secret(&secret)
			.map(|h| stored_client.secret_matches(&h))
			.unwrap(),
		"el secreto vigente se conserva"
	);
}

// FR-058: una actualización aplica las mismas validaciones del registro
#[tokio::test]
async fn fr058_an_update_applies_the_registration_validations() {
	let fx = Fixture::new();
	let (id, rat, _) = open_client(&fx).await;
	let cases = [
		(json!({ "grant_types": ["implicit"] }), "metadata"),
		(
			json!({ "redirect_uris": ["https://panel.ejemplo.co/callback#inicio"] }),
			"redirect",
		),
		(json!({ "subject_type": "pairwise" }), "metadata"),
		(
			json!({ "token_endpoint_auth_method": "private_key_jwt" }),
			"metadata",
		),
		(json!({ "application_type": "desktop" }), "metadata"),
		(
			json!({ "id_token_signed_response_alg": "HS256" }),
			"metadata",
		),
	];
	for (extra, kind) in cases {
		let result = fx.put(&id, Some(&rat), &update_body(&id, extra)).await;
		match kind {
			"redirect" => assert_invalid_redirect_uri(result),
			_ => assert_invalid_client_metadata(result),
		}
	}
	// Un rechazo no rota el token ni cambia el cliente.
	assert!(fx.read(&id, Some(&rat)).await.is_ok());
	assert_eq!(
		fx.client(&id).await.unwrap().metadata().client_name(),
		Some("Panel de flota")
	);
}

// FR-058: los fallos de validación del cuerpo en el PUT
#[tokio::test]
async fn fr058_an_update_with_an_invalid_body_is_invalid_client_metadata() {
	let fx = Fixture::new();
	let (id, rat, _) = open_client(&fx).await;
	assert_invalid_client_metadata(
		fx.update
			.handle(
				identity_provider::client_registry::application::UpdateClientConfigurationCommand {
					client_id: &id,
					bearer_token: Some(&rat),
					body: b"no es json",
				},
			)
			.await,
	);
	let with_statement = update_body(&id, json!({ "software_statement": "a.b.c" }));
	assert_invalid_software_statement(fx.put(&id, Some(&rat), &with_statement).await);
}

// FR-058: el PUT con un token inválido responde 401 antes de validar el cuerpo
#[tokio::test]
async fn fr058_authentication_comes_before_body_validation() {
	let fx = Fixture::new();
	let (id, _rat, _) = open_client(&fx).await;
	let invalid = update_body(&id, json!({ "grant_types": ["implicit"] }));
	assert_unauthenticated(fx.put(&id, Some("rat-zzz"), &invalid).await);
}

// FR-092: una actualización con un jwks_uri inaccesible o inválido se
// rechaza y el cliente conserva sus metadatos
#[tokio::test]
async fn fr092_an_update_with_an_unreachable_jwks_uri_keeps_the_client_unchanged() {
	let fx = Fixture::new();
	let (id, rat, _) = open_client(&fx).await;
	let uri = "https://panel.ejemplo.co/jwks-nuevo.json";
	let body = update_body(
		&id,
		json!({ "token_endpoint_auth_method": "private_key_jwt", "jwks_uri": uri }),
	);
	fx.jwks.set_unreachable(uri);
	assert_invalid_client_metadata(fx.put(&id, Some(&rat), &body).await);
	fx.jwks.set_invalid_document(uri);
	assert_invalid_client_metadata(fx.put(&id, Some(&rat), &body).await);
	assert_eq!(fx.jwks.fetch_count(), 2);
	let stored = fx.client(&id).await.unwrap();
	assert_eq!(
		stored.metadata().token_endpoint_auth_method().as_str(),
		"client_secret_basic"
	);
	assert!(stored.has_secret());
	assert!(fx.read(&id, Some(&rat)).await.is_ok(), "el token no rotó");
}

// FR-092: el jwks_uri solo se consulta tras autorizar la actualización
#[tokio::test]
async fn fr092_the_jwks_uri_is_not_fetched_for_an_unauthorized_update() {
	let fx = Fixture::new();
	let (id, rat, _) = open_client(&fx).await;
	let body = update_body(
		&id,
		json!({
			"token_endpoint_auth_method": "private_key_jwt",
			"jwks_uri": "https://panel.ejemplo.co/jwks.json",
		}),
	);
	assert_unauthenticated(fx.put(&id, Some("rat-zzz"), &body).await);
	assert_unauthenticated(fx.put(&id, None, &body).await);
	fx.suspend(&id).await;
	assert_forbidden(fx.put(&id, Some(&rat), &body).await);
	assert_eq!(fx.jwks.fetch_count(), 0);
}

// FR-092: un jwks_uri accesible se consulta una vez y se acepta
#[tokio::test]
async fn fr092_a_reachable_jwks_uri_is_accepted_on_update() {
	let fx = Fixture::new();
	let (id, rat, _) = open_client(&fx).await;
	let body = update_body(
		&id,
		json!({
			"token_endpoint_auth_method": "private_key_jwt",
			"jwks_uri": "https://panel.ejemplo.co/jwks.json",
		}),
	);
	ok_json(fx.put(&id, Some(&rat), &body).await);
	assert_eq!(fx.jwks.fetch_count(), 1);
}

// D-37: un cliente suspendido mientras se consulta el jwks_uri recibe 403 en
// la transacción final, sin cambios ni rotación
#[tokio::test]
async fn d37_a_client_suspended_while_fetching_is_rejected_by_the_final_transaction() {
	let fx = Fixture::new();
	let (id, rat, _) = open_client(&fx).await;
	let body = update_body(
		&id,
		json!({
			"token_endpoint_auth_method": "private_key_jwt",
			"jwks_uri": "https://panel.ejemplo.co/jwks.json",
		}),
	);
	let (admin, client_id) = (fx.admin.clone(), id.clone());
	fx.jwks.set_on_fetch(move || {
		let (admin, client_id) = (admin.clone(), client_id.clone());
		async move { admin.suspend(&client_id).await }
	});
	assert_forbidden(fx.put(&id, Some(&rat), &body).await);
	let stored = fx.client(&id).await.unwrap();
	assert_eq!(
		stored.metadata().token_endpoint_auth_method().as_str(),
		"client_secret_basic"
	);
}

// D-37, FR-060: el secreto rotado mientras se consulta el jwks_uri se vuelve a
// comprobar en la transacción final
#[tokio::test]
async fn d37_fr060_a_secret_rotated_while_fetching_is_rechecked_by_the_final_transaction() {
	let fx = Fixture::new();
	let (id, rat, secret) = open_client(&fx).await;
	let body = update_body(
		&id,
		json!({
			"client_secret": secret,
			"jwks_uri": "https://panel.ejemplo.co/jwks.json",
		}),
	);
	let (admin, client_id) = (fx.admin.clone(), id.clone());
	fx.jwks.set_on_fetch(move || {
		let (admin, client_id) = (admin.clone(), client_id.clone());
		async move {
			admin.rotate(&client_id).await;
		}
	});
	assert_invalid_client_metadata(fx.put(&id, Some(&rat), &body).await);
	assert!(fx.read(&id, Some(&rat)).await.is_ok(), "el token no rotó");
}

// D-37, FR-037, FR-082: un cliente degradado mientras se consulta el jwks_uri
// no conserva scopes de nivel propio: la transacción final vuelve a validar
#[tokio::test]
async fn d37_a_client_demoted_while_fetching_is_revalidated_at_its_new_trust_level() {
	let catalog = ScopeCatalog::new(
		ScopeSet::parse("openid profile email X").unwrap(),
		ScopeSet::parse("openid profile email").unwrap(),
	)
	.unwrap();
	let fx = Fixture::with_config(
		RegistryConfig::new(REGISTRATION_ENDPOINT).with_scope_catalog(catalog.clone()),
	);
	let (id, rat, _) = open_client(&fx).await;
	// El administrador lo promueve a propio.
	fx.promote(&id).await;
	let body = update_body(
		&id,
		json!({
			"scope": "openid X",
			"jwks_uri": "https://panel.ejemplo.co/jwks.json",
		}),
	);
	// Con el nivel propio, `X` se conserva...
	let before = ok_json(fx.put(&id, Some(&rat), &body).await);
	assert_eq!(scope_set(&before), vec!["X", "openid"]);
	let rat = before["registration_access_token"]
		.as_str()
		.unwrap()
		.to_owned();

	// ...pero si lo degradan mientras se consulta el jwks_uri, se recorta.
	let (admin, client_id) = (fx.admin.clone(), id.clone());
	fx.jwks.set_on_fetch(move || {
		let (admin, client_id) = (admin.clone(), client_id.clone());
		async move { admin.demote(&client_id).await }
	});
	let after = ok_json(fx.put(&id, Some(&rat), &body).await);
	assert_eq!(scope_set(&after), vec!["openid"]);
	assert_eq!(
		fx.client(&id).await.unwrap().trust_level().as_str(),
		"third_party"
	);
}

// FR-040, BR-002: un cliente de origen abierto no puede obtener client_credentials por actualización
#[tokio::test]
async fn fr040_br002_an_open_origin_client_cannot_gain_client_credentials() {
	let fx = Fixture::new();
	let (id, rat, _) = open_client(&fx).await;
	let body = update_body(
		&id,
		json!({ "grant_types": ["authorization_code", "client_credentials"] }),
	);
	assert_invalid_client_metadata(fx.put(&id, Some(&rat), &body).await);
}

// FR-040: un cliente de origen con token conserva client_credentials al actualizarse
#[tokio::test]
async fn fr040_a_token_origin_client_keeps_client_credentials_on_update() {
	let fx = Fixture::new();
	fx.issue_token("iat-e1").await;
	let json = ok_json(fx.register_with_token("iat-e1", &m2m_body()).await);
	let (id, rat) = credentials_of(&json);
	let body = merge(
		m2m_body(),
		json!({ "client_id": id, "client_name": "Bot de WhatsApp" }),
	);
	let updated = ok_json(fx.put(&id, Some(&rat), &body).await);
	assert_eq!(updated["grant_types"], json!(["client_credentials"]));
	assert_eq!(updated["response_types"], json!([]));
	assert_eq!(fx.client(&id).await.unwrap().origin().as_str(), "token");
}

fn credentials_of(json: &Value) -> (String, String) {
	(
		json["client_id"].as_str().unwrap().to_owned(),
		json["registration_access_token"]
			.as_str()
			.unwrap()
			.to_owned(),
	)
}

// FR-059: una actualización no puede cambiar el client_id
#[tokio::test]
async fn fr059_an_update_cannot_change_the_client_id() {
	let fx = Fixture::new();
	let (id, rat, _) = open_client(&fx).await;
	assert_invalid_client_metadata(
		fx.put(&id, Some(&rat), &update_body("otro-id", json!({})))
			.await,
	);
	assert_invalid_client_metadata(
		fx.put(&id, Some(&rat), &update_body(OTHER_CLIENT_ID, json!({})))
			.await,
	);
	assert!(fx.read(&id, Some(&rat)).await.is_ok(), "el token no rotó");
}

// FR-060: un client_secret que no coincide con el vigente se rechaza
#[tokio::test]
async fn fr060_a_client_secret_that_does_not_match_is_rejected() {
	let fx = Fixture::new();
	let (id, rat, _) = open_client(&fx).await;
	let body = update_body(&id, json!({ "client_secret": "no-es-el-secreto" }));
	assert_invalid_client_metadata(fx.put(&id, Some(&rat), &body).await);
	assert!(fx.read(&id, Some(&rat)).await.is_ok(), "el token no rotó");
}

// FR-060: un client_secret que coincide con el vigente se acepta
#[tokio::test]
async fn fr060_a_matching_client_secret_is_accepted() {
	let fx = Fixture::new();
	let (id, rat, secret) = open_client(&fx).await;
	let body = update_body(&id, json!({ "client_secret": secret }));
	let json = ok_json(fx.put(&id, Some(&rat), &body).await);
	assert!(json.get("client_secret").is_none());
}

// FR-060: un client_secret en un cliente sin secreto no coincide con nada
#[tokio::test]
async fn fr060_a_client_secret_for_a_client_without_secret_is_rejected() {
	let fx = Fixture::new();
	let json = ok_json(fx.register_open(&native_body()).await);
	let (id, rat) = credentials_of(&json);
	let body = merge(
		native_body(),
		json!({ "client_id": id, "client_secret": "inventado" }),
	);
	assert_invalid_client_metadata(fx.put(&id, Some(&rat), &body).await);
}

// FR-059, FR-013: los campos de solo respuesta enviados en el PUT se ignoran
#[tokio::test]
async fn fr013_response_only_fields_in_an_update_are_ignored() {
	let fx = Fixture::new();
	let (id, rat, _) = open_client(&fx).await;
	let body = update_body(
		&id,
		json!({
			"registration_access_token": rat,
			"registration_client_uri": "https://evil.example/x",
			"client_id_issued_at": 5,
			"client_secret_expires_at": 99,
		}),
	);
	let json = ok_json(fx.put(&id, Some(&rat), &body).await);
	assert_eq!(json["client_id_issued_at"], T0);
	assert_eq!(
		json["registration_client_uri"],
		format!("{REGISTRATION_ENDPOINT}/{id}")
	);
}

// FR-062: pasar a un método con secreto genera un client_secret nuevo
#[tokio::test]
async fn fr062_moving_to_a_secret_method_generates_a_new_secret() {
	for (before, after) in [
		("none", "client_secret_basic"),
		("private_key_jwt", "client_secret_post"),
	] {
		let fx = Fixture::new();
		let initial = if before == "none" {
			native_body()
		} else {
			web_body_with(json!({
				"token_endpoint_auth_method": "private_key_jwt",
				"jwks_uri": "https://panel.ejemplo.co/jwks.json",
			}))
		};
		let (id, rat) = credentials_of(&ok_json(fx.register_open(&initial).await));
		assert!(!fx.client(&id).await.unwrap().has_secret());

		let body = web_body_with(json!({ "client_id": id, "token_endpoint_auth_method": after }));
		let json = ok_json(fx.put(&id, Some(&rat), &body).await);
		let secret = json["client_secret"].as_str().expect("secreto nuevo");
		assert_eq!(json["client_secret_expires_at"], 0);
		let hash = fx.hasher.hash_client_secret(secret).unwrap();
		assert!(
			fx.client(&id).await.unwrap().secret_matches(&hash),
			"{before} -> {after}"
		);
	}
}

// FR-063: pasar a un método sin secreto invalida el client_secret vigente
#[tokio::test]
async fn fr063_moving_to_a_method_without_secret_invalidates_the_current_secret() {
	let cases = [
		merge(native_body(), json!({})),
		web_body_with(json!({
			"token_endpoint_auth_method": "private_key_jwt",
			"jwks_uri": "https://panel.ejemplo.co/jwks.json",
		})),
	];
	for target in cases {
		let fx = Fixture::new();
		let (id, rat, secret) = open_client(&fx).await;
		let body = merge(target, json!({ "client_id": id }));
		let json = ok_json(fx.put(&id, Some(&rat), &body).await);
		assert!(json.get("client_secret").is_none());
		let stored = fx.client(&id).await.unwrap();
		assert!(!stored.has_secret());
		let old = fx.hasher.hash_client_secret(&secret).unwrap();
		assert!(
			!stored.secret_matches(&old),
			"el secreto anterior dejó de valer"
		);
	}
}

// FR-061: dos actualizaciones simultáneas con el mismo token aplican solo una
#[tokio::test(flavor = "multi_thread")]
async fn fr061_two_simultaneous_updates_with_the_same_token_apply_only_one() {
	for _ in 0..20 {
		let fx = Fixture::new();
		let (id, rat, _) = open_client(&fx).await;
		let barrier = Barrier::new(2);
		let handle = tokio::runtime::Handle::current();
		let results = thread::scope(|scope| {
			let handles: Vec<_> = ["Panel A", "Panel B"]
				.into_iter()
				.map(|name| {
					let (fx, barrier, id, rat) = (&fx, &barrier, &id, &rat);
					let handle = &handle;
					scope.spawn(move || {
						handle.block_on(async {
							barrier.wait();
							fx.put(
								id,
								Some(rat),
								&update_body(id, json!({ "client_name": name })),
							)
							.await
						})
					})
				})
				.collect();
			handles
				.into_iter()
				.map(|handle| handle.join().expect("el hilo no debe entrar en pánico"))
				.collect::<Vec<_>>()
		});
		assert_eq!(
			results.iter().filter(|r| r.is_ok()).count(),
			1,
			"{results:?}"
		);
		let rejected = results.into_iter().find_map(Result::err).unwrap();
		assert!(
			matches!(rejected, DomainError::Unauthenticated { .. }),
			"{rejected:?}"
		);
		let updates = fx
			.audit_types()
			.await
			.iter()
			.filter(|t| *t == "client_metadata_updated")
			.count();
		assert_eq!(updates, 1);
	}
}

// FR-057, FR-087: una actualización audita y publica el evento, una sola vez
#[tokio::test]
async fn fr057_fr087_an_update_audits_and_publishes_its_event_after_commit() {
	let fx = Fixture::new();
	let (id, rat, _) = open_client(&fx).await;
	ok_json(fx.put(&id, Some(&rat), &update_body(&id, json!({}))).await);
	let audit = fx.audit().await;
	let updated = audit
		.iter()
		.find(|e| e.event_type == "client_metadata_updated")
		.expect("evento de auditoría");
	assert_eq!(updated.subject_id, id);
	assert_eq!(updated.actor_kind, "client");
	assert_eq!(updated.actor_client_id.as_deref(), Some(id.as_str()));
	let published = fx.publisher.published();
	assert!(
		published
			.iter()
			.any(|e| matches!(e, DomainEvent::Client(ClientEvent::MetadataUpdated { .. })))
	);
}

// SPEC sección 13: si falla el almacenamiento al actualizar, nada cambia y el token no rota
#[tokio::test]
async fn section13_a_storage_failure_on_update_changes_nothing() {
	let fx = Fixture::new();
	let (id, rat, _) = open_client(&fx).await;
	let published_before = fx.publisher.published().len();
	fx.store.fail_next_commit();
	assert_unavailable(
		fx.put(
			&id,
			Some(&rat),
			&update_body(&id, json!({ "client_name": "Nuevo" })),
		)
		.await,
	);
	assert_eq!(
		fx.client(&id).await.unwrap().metadata().client_name(),
		Some("Panel de flota")
	);
	assert!(fx.read(&id, Some(&rat)).await.is_ok(), "el token no rotó");
	assert_eq!(fx.publisher.published().len(), published_before);
	assert!(
		!fx.audit_types()
			.await
			.contains(&"client_metadata_updated".to_owned())
	);
}

// FR-082 / BR-006: la actualización recorta los scopes al nivel de confianza vigente
#[tokio::test]
async fn fr037_an_update_trims_scopes_to_the_clients_trust_level() {
	let fx = Fixture::new();
	let (id, rat, _) = open_client(&fx).await;
	let body = update_body(&id, json!({ "scope": "openid email scope-inexistente" }));
	let json = ok_json(fx.put(&id, Some(&rat), &body).await);
	assert_eq!(scope_set(&json), vec!["email", "openid"]);
}

// ---- US-014: eliminación ----------------------------------------------------------------------

// FR-065, BR-009: eliminarse deja al cliente revocado
#[tokio::test]
async fn fr065_br009_deleting_leaves_the_client_revoked() {
	let fx = Fixture::new();
	let (id, rat, _) = open_client(&fx).await;
	assert!(fx.remove(&id, Some(&rat)).await.is_ok());
	let stored = fx.client(&id).await.expect("se conserva (BR-010)");
	assert_eq!(stored.status().as_str(), "revoked");
	assert!(stored.registration_token_hash().is_none());
}

// FR-066: al revocarse, el registration access token deja de valer
#[tokio::test]
async fn fr066_a_deleted_clients_token_stops_working() {
	let fx = Fixture::new();
	let (id, rat, _) = open_client(&fx).await;
	fx.remove(&id, Some(&rat)).await.unwrap();
	assert_unauthenticated(fx.read(&id, Some(&rat)).await);
}

// FR-065, FR-068: eliminar un cliente ya revocado responde 401
#[tokio::test]
async fn fr065_fr068_deleting_an_already_deleted_client_is_unauthenticated() {
	let fx = Fixture::new();
	let (id, rat, _) = open_client(&fx).await;
	fx.remove(&id, Some(&rat)).await.unwrap();
	assert_unauthenticated(fx.remove(&id, Some(&rat)).await);
}

// FR-065, FR-087, BR-009: la eliminación audita (cliente como actor) y publica
#[tokio::test]
async fn fr065_fr087_a_deletion_is_audited_with_the_client_as_actor() {
	let fx = Fixture::new();
	let (id, rat, _) = open_client(&fx).await;
	fx.remove(&id, Some(&rat)).await.unwrap();
	let audit = fx.audit().await;
	let deleted = audit
		.iter()
		.find(|e| e.event_type == "client_deleted")
		.expect("evento de eliminación");
	assert_eq!(deleted.subject_id, id);
	assert_eq!(deleted.actor_kind, "client");
	assert!(
		fx.publisher
			.published()
			.iter()
			.any(|e| matches!(e, DomainEvent::Client(ClientEvent::Revoked { .. })))
	);
}

// SPEC sección 13: si falla el almacenamiento al eliminar, el cliente sigue activo
#[tokio::test]
async fn section13_a_storage_failure_on_delete_leaves_the_client_active() {
	let fx = Fixture::new();
	let (id, rat, _) = open_client(&fx).await;
	fx.store.fail_next_commit();
	assert_unavailable(fx.remove(&id, Some(&rat)).await);
	assert_eq!(fx.client(&id).await.unwrap().status().as_str(), "active");
	assert!(fx.remove(&id, Some(&rat)).await.is_ok());
}

// BR-010: el cliente eliminado se conserva y su client_id no se reutiliza
#[tokio::test]
async fn br010_a_deleted_clients_id_is_not_reused() {
	let fx = Fixture::new();
	fx.generator
		.force_client_ids(&[FIXED_CLIENT_ID, FIXED_CLIENT_ID]);
	let (id, rat, _) = open_client(&fx).await;
	assert_eq!(id, FIXED_CLIENT_ID);
	fx.remove(&id, Some(&rat)).await.unwrap();
	let new_id = ok_json(fx.register_open(&web_body()).await)["client_id"]
		.as_str()
		.unwrap()
		.to_owned();
	assert_ne!(new_id, FIXED_CLIENT_ID);
	assert_eq!(
		fx.client(FIXED_CLIENT_ID).await.unwrap().status().as_str(),
		"revoked"
	);
}

// FR-065 / FR-067: eliminar con el token de otro cliente no tiene efecto
#[tokio::test]
async fn fr067_deleting_with_another_clients_token_has_no_effect() {
	let fx = Fixture::new();
	let (id, _rat, _) = open_client(&fx).await;
	let other = ok_json(fx.register_as(IP_B, None, &web_body()).await);
	let other_rat = other["registration_access_token"].as_str().unwrap();
	assert_unauthenticated(fx.remove(&id, Some(other_rat)).await);
	assert_eq!(fx.client(&id).await.unwrap().status().as_str(), "active");
	assert_eq!(
		fx.client(other["client_id"].as_str().unwrap())
			.await
			.unwrap()
			.status()
			.as_str(),
		"active"
	);
}
