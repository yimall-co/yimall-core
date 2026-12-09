//! NFR-002, NFR-003 y NFR-009 (nada en claro en almacenamiento, auditoría ni
//! `Debug`) y trazabilidad FR-087…FR-089 del registro y la gestión RFC 7592.

mod common;

use common::*;
use identity_provider::client_registry::application::ports::SecretHasher;
use identity_provider::client_registry::application::queries::ClientQueries;
use identity_provider::client_registry::application::{
	DeleteClientRegistrationCommand, GetClientConfigurationQuery, RegisterClientCommand,
	RegistrationRequest, UpdateClientConfigurationCommand,
};
use identity_provider::client_registry::domain::ClientId;
use serde_json::json;

// NFR-002: el client_secret se guarda solo como hash
#[tokio::test]
async fn nfr002_the_client_secret_is_stored_only_as_a_hash() {
	let fx = Fixture::new();
	let json = ok_json(fx.register_open(&web_body()).await);
	let secret = json["client_secret"].as_str().unwrap();
	let stored = fx
		.client(json["client_id"].as_str().unwrap())
		.await
		.unwrap();
	let hash = stored.secret_hash().expect("hay hash del secreto");
	assert_eq!(
		hash.as_bytes(),
		fx.hasher.hash_client_secret(secret).unwrap().as_bytes()
	);
	assert_ne!(hash.as_bytes(), secret.as_bytes());
	assert!(!format!("{stored:?}").contains(secret));
}

// NFR-009: el registration access token se guarda solo como hash
#[tokio::test]
async fn nfr009_the_registration_access_token_is_stored_only_as_a_hash() {
	let fx = Fixture::new();
	let json = ok_json(fx.register_open(&web_body()).await);
	let rat = json["registration_access_token"].as_str().unwrap();
	let stored = fx
		.client(json["client_id"].as_str().unwrap())
		.await
		.unwrap();
	let hash = stored.registration_token_hash().unwrap();
	assert_eq!(
		hash.as_bytes(),
		fx.hasher.hash_token(rat).unwrap().as_bytes()
	);
	assert_ne!(hash.as_bytes(), rat.as_bytes());
	assert!(!format!("{stored:?}").contains(rat));
}

// NFR-009: el initial access token se guarda solo como hash
#[tokio::test]
async fn nfr009_the_initial_access_token_is_stored_only_as_a_hash() {
	let fx = Fixture::new();
	fx.issue_token("iat-secreto-7Q2x").await;
	ok_json(
		fx.register_with_token("iat-secreto-7Q2x", &m2m_body())
			.await,
	);
	let stored = fx.token("iat-secreto-7Q2x").await;
	assert_eq!(
		stored.token_hash().as_bytes(),
		fx.hasher.hash_token("iat-secreto-7Q2x").unwrap().as_bytes()
	);
	assert!(!format!("{stored:?}").contains("iat-secreto-7Q2x"));
}

// NFR-002, NFR-003, NFR-009: tras una sesión completa (registro, lectura,
// actualización con cambio de método, eliminación, errores) ningún valor en
// claro aparece en el almacenamiento, la auditoría, los eventos publicados,
// las consultas ni los mensajes de error
#[tokio::test]
async fn nfr002_nfr003_nfr009_no_plaintext_value_leaks_anywhere_observable() {
	let fx = Fixture::new();
	fx.issue_token("iat-secreto-7Q2x").await;

	let m2m = ok_json(
		fx.register_with_token("iat-secreto-7Q2x", &m2m_body())
			.await,
	);
	let web = ok_json(fx.register_open(&web_body()).await);
	let web_id = web["client_id"].as_str().unwrap().to_owned();
	let web_rat = web["registration_access_token"]
		.as_str()
		.unwrap()
		.to_owned();
	let web_secret = web["client_secret"].as_str().unwrap().to_owned();

	// Errores que podrían reflejar lo recibido
	let wrong_secret = web_body_with(json!({
		"client_id": web_id,
		"client_secret": "secreto-equivocado-unico",
	}));
	let mut errors = vec![
		fx.put(&web_id, Some(&web_rat), &wrong_secret)
			.await
			.unwrap_err()
			.to_string(),
		fx.read(&web_id, Some("rat-presentado-unico"))
			.await
			.unwrap_err()
			.to_string(),
		fx.register_with_token("iat-presentado-unico", &m2m_body())
			.await
			.unwrap_err()
			.to_string(),
	];
	// Actualización con cambio a un método sin secreto y luego eliminación
	let to_native = merge(native_body(), json!({ "client_id": web_id }));
	let updated = ok_json(fx.put(&web_id, Some(&web_rat), &to_native).await);
	let new_rat = updated["registration_access_token"]
		.as_str()
		.unwrap()
		.to_owned();
	fx.remove(&web_id, Some(&new_rat)).await.unwrap();
	errors.push(
		fx.read(&web_id, Some(&new_rat))
			.await
			.unwrap_err()
			.to_string(),
	);

	let mut observable = String::new();
	observable.push_str(&format!("{:?}", fx.audit().await));
	observable.push_str(&format!("{:?}", fx.publisher.published()));
	observable.push_str(&format!("{:?}", fx.store.list_clients().await.unwrap()));
	for id in [m2m["client_id"].as_str().unwrap(), &web_id] {
		let id = ClientId::parse(id).unwrap();
		observable.push_str(&format!("{:?}", fx.store.get_client(&id).await.unwrap()));
		let stored = fx.client(id.as_str()).await.unwrap();
		observable.push_str(&format!("{stored:?}"));
	}
	observable.push_str(&format!("{:?}", fx.token("iat-secreto-7Q2x").await));
	observable.push_str(&errors.join("\n"));

	for plain in [
		m2m["client_secret"].as_str().unwrap(),
		m2m["registration_access_token"].as_str().unwrap(),
		web_secret.as_str(),
		web_rat.as_str(),
		new_rat.as_str(),
		"iat-secreto-7Q2x",
		"secreto-equivocado-unico",
		"rat-presentado-unico",
		"iat-presentado-unico",
	] {
		assert!(!observable.contains(plain), "se filtró {plain:?}");
	}
}

// NFR-003: la respuesta de registro y la petición parseada no muestran
// secretos en su `Debug`
#[tokio::test]
async fn nfr003_response_and_request_debug_output_is_redacted() {
	let fx = Fixture::new();
	let info = fx.register_open(&web_body()).await.unwrap();
	let json = info.to_json();
	let debug = format!("{info:?}");
	assert!(
		!debug.contains(json["client_secret"].as_str().unwrap()),
		"{debug}"
	);
	assert!(
		!debug.contains(json["registration_access_token"].as_str().unwrap()),
		"{debug}"
	);

	let body = json!({ "client_secret": "secreto-del-cliente-unico", "redirect_uris": [] });
	let request = RegistrationRequest::parse(body.to_string().as_bytes()).unwrap();
	assert!(!format!("{request:?}").contains("secreto-del-cliente-unico"));
}

// NFR-002: las lecturas y consultas no devuelven el secreto
#[tokio::test]
async fn nfr002_reads_and_queries_never_return_the_secret() {
	let fx = Fixture::new();
	let json = ok_json(fx.register_open(&web_body()).await);
	let (id, rat) = credentials_pair(&json);
	let secret = json["client_secret"].as_str().unwrap();
	let read = fx
		.read(&id, Some(&rat))
		.await
		.unwrap()
		.to_json()
		.to_string();
	assert!(!read.contains(secret));
	let detail = fx
		.store
		.get_client(&ClientId::parse(&id).unwrap())
		.await
		.unwrap()
		.unwrap();
	assert!(!format!("{detail:?}").contains(secret));
}

fn credentials_pair(json: &serde_json::Value) -> (String, String) {
	(
		json["client_id"].as_str().unwrap().to_owned(),
		json["registration_access_token"]
			.as_str()
			.unwrap()
			.to_owned(),
	)
}

// FR-087, FR-089: el registro audita tipo, instante, actor y sujeto
#[tokio::test]
async fn fr087_fr089_a_registration_is_audited_with_type_time_actor_and_subject() {
	let fx = Fixture::new();
	fx.advance(90);
	let json = ok_json(fx.register_open(&web_body()).await);
	let audit = fx.audit().await;
	assert_eq!(audit.len(), 1);
	let event = &audit[0];
	assert_eq!(event.event_type, "client_registered");
	assert_eq!(event.occurred_at.epoch_secs(), T0 + 90);
	assert_eq!(event.actor_kind, "integrator");
	assert_eq!(event.subject_kind, "client");
	assert_eq!(event.subject_id, json["client_id"].as_str().unwrap());
}

// FR-087: los eventos se publican tras el commit y en el orden de los hechos
#[tokio::test]
async fn fr087_events_are_published_after_commit_once_per_operation() {
	let fx = Fixture::new();
	let (id, rat) = fx.registered_client(&web_body()).await;
	assert_eq!(fx.publisher.published().len(), 1);
	let json = ok_json(
		fx.put(
			&id,
			Some(&rat),
			&merge(web_body(), json!({ "client_id": id })),
		)
		.await,
	);
	assert_eq!(fx.publisher.published().len(), 2);
	let new_rat = json["registration_access_token"].as_str().unwrap();
	fx.remove(&id, Some(new_rat)).await.unwrap();
	assert_eq!(fx.publisher.published().len(), 3);
	assert_eq!(
		fx.audit_types().await,
		vec![
			"client_registered",
			"client_metadata_updated",
			"client_deleted"
		]
	);
}

// D-13: una operación rechazada no genera evento de auditoría ni evento publicado
#[tokio::test]
async fn d13_rejected_operations_leave_no_audit_nor_published_events() {
	let fx = Fixture::new();
	let invalid = web_body_with(json!({ "subject_type": "pairwise" }));
	assert_invalid_client_metadata(fx.register_open(&invalid).await);
	assert_unauthenticated(fx.read(OTHER_CLIENT_ID, Some("rat-zzz")).await);
	assert!(fx.audit().await.is_empty());
	assert!(fx.publisher.published().is_empty());
}

// NFR-007: dos secretos reales distintos y bien formados
#[tokio::test]
async fn nfr007_real_generated_values_are_distinct_per_client() {
	let fx = Fixture::with_real_generator();
	let first = ok_json(fx.register_open(&web_body()).await);
	let second = ok_json(fx.register_open(&web_body()).await);
	for field in ["client_id", "client_secret", "registration_access_token"] {
		assert_ne!(first[field], second[field], "{field}");
	}
	assert!(first["client_secret"].as_str().unwrap().len() >= 32);
}

// NFR-003: el `Debug` de los comandos de registro y de gestión no muestra los
// tokens Bearer ni el cuerpo (que puede llevar un `client_secret`)
#[test]
fn nfr003_command_debug_output_hides_bearer_tokens_and_bodies() {
	let body = br#"{"client_secret":"secreto-en-el-cuerpo-unico"}"#;
	let register = RegisterClientCommand {
		body,
		bearer_token: Some("iat-en-debug-unico"),
		client_ip: ip(IP_A),
	};
	let update = UpdateClientConfigurationCommand {
		client_id: FIXED_CLIENT_ID,
		bearer_token: Some("rat-en-debug-unico"),
		body,
	};
	let get = GetClientConfigurationQuery {
		client_id: FIXED_CLIENT_ID,
		bearer_token: Some("rat-en-debug-unico"),
	};
	let delete = DeleteClientRegistrationCommand {
		client_id: FIXED_CLIENT_ID,
		bearer_token: Some("rat-en-debug-unico"),
	};
	let rendered = format!("{register:?} {update:?} {get:?} {delete:?}");
	for plain in [
		"iat-en-debug-unico",
		"rat-en-debug-unico",
		"secreto-en-el-cuerpo-unico",
	] {
		assert!(!rendered.contains(plain), "se filtró {plain:?}: {rendered}");
	}
	assert!(rendered.contains(FIXED_CLIENT_ID), "{rendered}");
}
