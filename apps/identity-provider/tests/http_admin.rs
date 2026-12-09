//! API de administración sobre el router real (US-015 … US-021).

mod common;

use axum::http::StatusCode;
use common::http::HttpFixture;
use common::{ADMIN_AUTH, IP_A, T0, USER_AUTH, m2m_body, web_body};
use serde_json::{Value, json};

// FR-071 / FR-072: emitir un token → 201 {id, initial_access_token, expires_at}
#[tokio::test]
async fn fr071_issuing_a_token_returns_201_with_value_and_expiry() {
	let fx = HttpFixture::new();
	fx.generator
		.force_initial_token_values(&["valor-del-token-0001"]);
	let response = fx.post("/admin/initial-access-tokens").admin().send().await;
	assert_eq!(response.status, StatusCode::CREATED, "{}", response.text());
	response.assert_not_cacheable();
	let json = response.json();
	assert!(json["id"].as_str().is_some_and(|id| !id.is_empty()));
	assert_eq!(json["initial_access_token"], "valor-del-token-0001");
	assert_eq!(json["expires_at"], T0 + 24 * 3600);
}

// FR-090: revocar un token sin usar → 204; ya no sirve; revocarlo otra vez → 409
#[tokio::test]
async fn fr090_revoking_an_unused_token_returns_204() {
	let fx = HttpFixture::new();
	let (id, value) = fx.issue_initial_token().await;
	let response = fx
		.delete(&format!("/admin/initial-access-tokens/{id}"))
		.admin()
		.send()
		.await;
	assert_eq!(response.status, StatusCode::NO_CONTENT);
	assert!(response.body.is_empty());

	let registration = fx.register(IP_A, Some(&value), &m2m_body()).await;
	assert_eq!(registration.status, StatusCode::UNAUTHORIZED);
	let again = fx
		.delete(&format!("/admin/initial-access-tokens/{id}"))
		.admin()
		.send()
		.await;
	assert_eq!(again.status, StatusCode::CONFLICT);
}

// FR-090 / D-14: un token ya usado no se revoca → 409
#[tokio::test]
async fn d14_a_used_token_cannot_be_revoked() {
	let fx = HttpFixture::new();
	let (id, value) = fx.issue_initial_token().await;
	let registration = fx.register(IP_A, Some(&value), &m2m_body()).await;
	assert_eq!(registration.status, StatusCode::CREATED);
	let response = fx
		.delete(&format!("/admin/initial-access-tokens/{id}"))
		.admin()
		.send()
		.await;
	assert_eq!(response.status, StatusCode::CONFLICT);
}

// FR-073 / FR-074: lista y detalle de clientes
#[tokio::test]
async fn fr073_fr074_list_and_detail() {
	let fx = HttpFixture::new();
	let (client_id, _) = fx.registered(IP_A, &web_body()).await;

	let list = fx.get("/admin/clients").admin().send().await;
	assert_eq!(list.status, StatusCode::OK, "{}", list.text());
	list.assert_not_cacheable();
	let list = list.json();
	let clients = list["clients"].as_array().expect("clients");
	assert_eq!(clients.len(), 1);
	assert_eq!(clients[0]["client_id"], client_id.as_str());
	assert_eq!(clients[0]["client_name"], "Panel de flota");
	assert_eq!(clients[0]["status"], "active");
	assert_eq!(clients[0]["trust_level"], "third_party");
	assert_eq!(clients[0]["origin"], "open");
	assert_eq!(clients[0]["registered_at"], T0);

	let detail = fx
		.get(&format!("/admin/clients/{client_id}"))
		.admin()
		.send()
		.await;
	assert_eq!(detail.status, StatusCode::OK);
	let detail = detail.json();
	assert_eq!(detail["client_id"], client_id.as_str());
	assert_eq!(detail["status"], "active");
	assert_eq!(
		detail["metadata"]["redirect_uris"],
		json!(["https://panel.ejemplo.co/callback"])
	);
	assert_eq!(detail["metadata"]["application_type"], "web");
}

// FR-075 … FR-082: acciones de estado y de confianza → 200 con el resumen
#[tokio::test]
async fn fr075_to_fr082_state_and_trust_actions_return_the_summary() {
	let fx = HttpFixture::new();
	let (client_id, _) = fx.registered(IP_A, &web_body()).await;
	let expectations = [
		("suspend", "status", "suspended"),
		("reactivate", "status", "active"),
		("promote", "trust_level", "first_party"),
		("demote", "trust_level", "third_party"),
		("revoke", "status", "revoked"),
	];
	for (action, field, expected) in expectations {
		let summary = fx.admin_action(&client_id, action).await;
		assert_eq!(summary["client_id"], client_id.as_str(), "{action}");
		assert_eq!(summary[field], expected, "{action}");
	}
	// Revocado es terminal → 409.
	let response = fx
		.post(&format!("/admin/clients/{client_id}/reactivate"))
		.admin()
		.send()
		.await;
	assert_eq!(response.status, StatusCode::CONFLICT);
}

// FR-083 / NFR-002: rotar el secreto lo entrega una sola vez
#[tokio::test]
async fn nfr002_rotating_the_secret_delivers_it_once() {
	let fx = HttpFixture::new();
	let (client_id, _) = fx.registered(IP_A, &web_body()).await;
	let response = fx
		.post(&format!("/admin/clients/{client_id}/rotate-secret"))
		.admin()
		.send()
		.await;
	assert_eq!(response.status, StatusCode::OK, "{}", response.text());
	response.assert_not_cacheable();
	let json = response.json();
	assert_eq!(json["client_id"], client_id.as_str());
	assert_eq!(json["client_secret_expires_at"], 0);
	let secret = json["client_secret"]
		.as_str()
		.expect("client_secret")
		.to_owned();
	assert!(!secret.is_empty());

	// Ninguna lectura posterior lo contiene.
	let reads = [
		fx.get("/admin/clients").admin().send().await,
		fx.get(&format!("/admin/clients/{client_id}"))
			.admin()
			.send()
			.await,
		fx.get("/admin/audit-events").admin().send().await,
	];
	for read in reads {
		assert_eq!(read.status, StatusCode::OK);
		assert!(!read.text().contains(&secret), "{}", read.text());
	}
	// Un cliente sin secreto no rota → 409.
	let (public_id, _) = fx.registered(IP_A, &common::native_body()).await;
	let response = fx
		.post(&format!("/admin/clients/{public_id}/rotate-secret"))
		.admin()
		.send()
		.await;
	assert_eq!(response.status, StatusCode::CONFLICT);
}

// FR-089 / FR-091: eventos de auditoría
#[tokio::test]
async fn fr091_the_audit_events_are_listed() {
	let fx = HttpFixture::new();
	let (client_id, _) = fx.registered(IP_A, &web_body()).await;
	fx.admin_action(&client_id, "suspend").await;
	let response = fx.get("/admin/audit-events").admin().send().await;
	assert_eq!(response.status, StatusCode::OK);
	response.assert_not_cacheable();
	let json = response.json();
	let events = json["audit_events"].as_array().expect("audit_events");
	let types: Vec<&str> = events
		.iter()
		.map(|event| event["event_type"].as_str().expect("tipo"))
		.collect();
	assert_eq!(types, ["client_registered", "client_suspended"]);
	assert_eq!(events[1]["actor_kind"], "administrator");
	assert_eq!(events[1]["subject_kind"], "client");
	assert_eq!(events[1]["subject_id"], client_id.as_str());
	assert_eq!(events[1]["occurred_at"], T0);
}

/// Todas las rutas de administración con su método.
fn admin_routes(client_id: &str) -> Vec<(&'static str, String)> {
	vec![
		("POST", "/admin/initial-access-tokens".to_owned()),
		(
			"DELETE",
			"/admin/initial-access-tokens/iat-test-0".to_owned(),
		),
		("GET", "/admin/clients".to_owned()),
		("GET", format!("/admin/clients/{client_id}")),
		("POST", format!("/admin/clients/{client_id}/suspend")),
		("POST", format!("/admin/clients/{client_id}/reactivate")),
		("POST", format!("/admin/clients/{client_id}/revoke")),
		("POST", format!("/admin/clients/{client_id}/promote")),
		("POST", format!("/admin/clients/{client_id}/demote")),
		("POST", format!("/admin/clients/{client_id}/rotate-secret")),
		("GET", "/admin/audit-events".to_owned()),
	]
}

// FR-070: sin autenticar (o sin ser administrador) no hay efectos
#[tokio::test]
async fn fr070_unauthenticated_admin_calls_have_no_effects() {
	let fx = HttpFixture::new();
	let (client_id, _) = fx.registered(IP_A, &web_body()).await;
	let snapshot = async |fx: &HttpFixture| -> Value {
		json!({
			"clients": fx.store_client_count().await,
			"audit": fx.store_audit_len().await,
			"published": fx.publisher.published().len(),
		})
	};
	let before = snapshot(&fx).await;
	let detail_before = fx.admin_detail(&client_id).await;

	for (method, path) in admin_routes(&client_id) {
		for (header, expected) in [
			(None, StatusCode::UNAUTHORIZED),
			(Some("Bearer falso"), StatusCode::UNAUTHORIZED),
			(Some(USER_AUTH), StatusCode::FORBIDDEN),
		] {
			let mut request = fx.request(method, &path);
			if let Some(value) = header {
				request = request.header("Authorization", value);
			}
			let response = request.send().await;
			assert_eq!(response.status, expected, "{method} {path} {header:?}");
		}
	}
	assert_eq!(snapshot(&fx).await, before);
	assert_eq!(fx.admin_detail(&client_id).await, detail_before);
}

// FR-070: con el administrador autenticado todas las rutas responden con éxito
#[tokio::test]
async fn fr070_every_admin_route_works_with_the_administrator() {
	let fx = HttpFixture::new();
	let (client_id, _) = fx.registered(IP_A, &web_body()).await;
	let (token_id, _) = fx.issue_initial_token().await;
	for (method, path) in admin_routes(&client_id) {
		let path = path.replace("iat-test-0", &token_id);
		// `revoke` del cliente deja los pasos siguientes en 409: se prueba al final.
		if path.ends_with("/revoke") {
			continue;
		}
		let response = fx
			.request(method, &path)
			.header("Authorization", ADMIN_AUTH)
			.send()
			.await;
		assert!(
			response.status.is_success(),
			"{method} {path}: {response:?}"
		);
	}
}
