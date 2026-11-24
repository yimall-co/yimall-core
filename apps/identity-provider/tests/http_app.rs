//! `build_app`: cableado real con los adaptadores por defecto (en memoria) y
//! `StaticTokenAdminAuthenticator` (D-19).

mod common;

use axum::body::Body;
use axum::extract::ConnectInfo;
use axum::http::{Request, StatusCode};
use http_body_util::BodyExt;
use identity_provider::app::build_app;
use serde_json::{Value, json};
use tower::ServiceExt;

async fn call(
	app: &axum::Router,
	method: &str,
	path: &str,
	authorization: Option<&str>,
	body: Option<Value>,
) -> (StatusCode, Value) {
	let mut builder = Request::builder().method(method).uri(path);
	if let Some(value) = authorization {
		builder = builder.header("Authorization", value);
	}
	let payload = body.map_or_else(Vec::new, |value| serde_json::to_vec(&value).expect("JSON"));
	let mut request = builder.body(Body::from(payload)).expect("solicitud");
	request.extensions_mut().insert(ConnectInfo(
		"203.0.113.9:5000"
			.parse::<std::net::SocketAddr>()
			.expect("socket"),
	));
	let response = app.clone().oneshot(request).await.expect("respuesta");
	let status = response.status();
	let bytes = response
		.into_body()
		.collect()
		.await
		.expect("cuerpo")
		.to_bytes();
	let json = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
	(status, json)
}

fn config(
	admin_token: Option<&str>,
) -> identity_provider::client_registry::infrastructure::config::AppConfig {
	let mut config = common::http::app_config(64 * 1024);
	config.admin_token = admin_token.map(str::to_owned);
	config
}

// D-19 / FR-070: con token configurado el administrador entra y el resto no
#[tokio::test]
async fn d19_the_configured_admin_token_opens_the_admin_api() {
	let app = build_app(&config(Some("token-admin-de-prueba")));
	let (status, _) = call(&app, "GET", "/admin/clients", None, None).await;
	assert_eq!(status, StatusCode::UNAUTHORIZED);
	let (status, _) = call(&app, "GET", "/admin/clients", Some("Bearer otro"), None).await;
	assert_eq!(status, StatusCode::UNAUTHORIZED);
	let (status, body) = call(
		&app,
		"GET",
		"/admin/clients",
		Some("Bearer token-admin-de-prueba"),
		None,
	)
	.await;
	assert_eq!(status, StatusCode::OK);
	assert_eq!(body["clients"], json!([]));
}

// D-19: sin token configurado se deniega todo, incluso una credencial cualquiera
#[tokio::test]
async fn d19_without_a_configured_token_the_admin_api_denies_everything() {
	let app = build_app(&config(None));
	for authorization in [None, Some("Bearer "), Some("Bearer cualquiera")] {
		let (status, body) = call(
			&app,
			"POST",
			"/admin/initial-access-tokens",
			authorization,
			None,
		)
		.await;
		assert_eq!(status, StatusCode::UNAUTHORIZED, "{authorization:?}");
		assert_eq!(body, json!({"error": "unauthorized"}));
	}
}

// El registro funciona de punta a punta con los adaptadores reales por defecto
#[tokio::test]
async fn the_default_wiring_registers_a_client() {
	let app = build_app(&config(None));
	let (status, body) = call(
		&app,
		"POST",
		"/register",
		None,
		Some(json!({
			"application_type": "native",
			"token_endpoint_auth_method": "none",
			"redirect_uris": ["co.trucker.app:/callback"],
		})),
	)
	.await;
	assert_eq!(status, StatusCode::CREATED, "{body}");
	let client_id = body["client_id"].as_str().expect("client_id");
	assert!((30..=36).contains(&client_id.len()));
	assert!(
		body["registration_client_uri"]
			.as_str()
			.is_some_and(|uri| uri.starts_with("https://idp.trucker.co/register/"))
	);
}
