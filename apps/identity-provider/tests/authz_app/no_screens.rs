//! FR-065 of `identity-web` (ADR-006): the screens are of the interface. The
//! only HTML of the engine is the error page of `authorization`.

use super::*;

#[tokio::test(flavor = "multi_thread")]
async fn the_engine_serves_no_screen() {
	let app = compose(None, true).await;
	for uri in [
		"/signin/style.css",
		"/signin/logout",
		"/signin/requests/r1",
		"/signin/requests/r1/recovery",
		"/consent/style.css",
		"/consent/requests/r1",
		"/account",
		"/account/style.css",
		"/account/email",
		"/account/email/code",
		"/account/password",
		"/account/deletion",
		"/account/deletion/cancel?token=x",
	] {
		let reply = send(&app.router, Method::GET, uri, &[], String::new()).await;
		assert_eq!(reply.status, StatusCode::NOT_FOUND, "{uri}: {}", reply.text);
		assert!(!reply.text.contains('<'), "{uri}: {}", reply.text);
	}
	let headers = [("content-type", FORM), ("origin", ISSUER)];
	for uri in [
		"/signin/requests/r1/login",
		"/signin/logout/confirm",
		"/consent/requests/r1",
		"/account/profile",
		"/account/deletion/cancel",
	] {
		let reply = send(&app.router, Method::POST, uri, &headers, String::new()).await;
		assert_eq!(reply.status, StatusCode::NOT_FOUND, "{uri}: {}", reply.text);
	}

	let error = send(&app.router, Method::GET, "/authorize", &[], String::new()).await;
	assert_eq!(error.status, StatusCode::BAD_REQUEST);
	assert_eq!(
		error.headers[header::CONTENT_TYPE],
		"text/html; charset=utf-8"
	);
	assert!(error.text.contains("Identificador de correlación"));
}
