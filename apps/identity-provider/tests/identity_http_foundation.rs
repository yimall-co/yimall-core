//! Router mínimo de `identity-and-accounts` (T-01): cabeceras de seguridad
//! comunes (FR-108, BR-034), `Cache-Control: no-store` y errores
//! `{error, error_description}` (BR-030). US-004 solo define reglas: no hay
//! rutas de negocio todavía.

use axum::body::Body;
use axum::http::{Method, Request, StatusCode, header};
use http_body_util::BodyExt;
use identity_provider::identity_and_accounts::infrastructure::IdentityAdapters;
use identity_provider::identity_and_accounts::interface::http::build_router;
use serde_json::Value;
use tower::ServiceExt;

async fn call(method: Method, uri: &str) -> (StatusCode, axum::http::HeaderMap, Value) {
	let router = build_router(IdentityAdapters::in_memory().http_state());
	let response = router
		.oneshot(
			Request::builder()
				.method(method)
				.uri(uri)
				.body(Body::empty())
				.unwrap(),
		)
		.await
		.unwrap();
	let (parts, body) = response.into_parts();
	let bytes = body.collect().await.unwrap().to_bytes();
	let json = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
	(parts.status, parts.headers, json)
}

fn header(headers: &axum::http::HeaderMap, name: header::HeaderName) -> &str {
	headers
		.get(name)
		.and_then(|v| v.to_str().ok())
		.unwrap_or("")
}

// FR-108, BR-034: todas las respuestas, también las 404, llevan las cabeceras
#[tokio::test]
async fn every_response_carries_the_common_security_headers_and_no_store() {
	for (method, uri) in [
		(Method::GET, "/"),
		(Method::GET, "/admin/accounts"),
		(Method::POST, "/register"),
	] {
		let (status, headers, _) = call(method, uri).await;
		assert_eq!(status, StatusCode::NOT_FOUND);
		assert_eq!(
			header(&headers, header::STRICT_TRANSPORT_SECURITY),
			"max-age=31536000; includeSubDomains"
		);
		assert_eq!(header(&headers, header::X_CONTENT_TYPE_OPTIONS), "nosniff");
		assert_eq!(header(&headers, header::REFERRER_POLICY), "no-referrer");
		assert_eq!(
			header(&headers, header::CONTENT_SECURITY_POLICY),
			"frame-ancestors 'none'"
		);
		assert_eq!(header(&headers, header::CACHE_CONTROL), "no-store");
	}
}

// BR-030: el cuerpo de error es `{error, error_description}`
#[tokio::test]
async fn unknown_routes_answer_with_the_standard_error_body() {
	let (_, _, body) = call(Method::GET, "/nada").await;
	assert_eq!(body["error"], "not_found");
	assert!(
		body["error_description"]
			.as_str()
			.is_some_and(|d| !d.is_empty())
	);
}
