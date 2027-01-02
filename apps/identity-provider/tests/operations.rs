//! Operación del proceso: salud (OP-003, OP-004), apagado (OP-002) y arranque
//! (OP-001).

use std::io::{Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::process::Command;
use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use axum::Router;
use axum::body::Body;
use axum::http::{Request, StatusCode};
use axum::routing::get;
use axum_server::Handle;
use http_body_util::BodyExt;
use identity_provider::app::{InMemoryProbe, StorageProbe, drain_on, health_router};
use tokio::sync::{Notify, oneshot};
use tower::ServiceExt;

struct Down;

#[async_trait]
impl StorageProbe for Down {
	async fn responds(&self) -> bool {
		false
	}
}

struct Hung;

#[async_trait]
impl StorageProbe for Hung {
	async fn responds(&self) -> bool {
		std::future::pending().await
	}
}

async fn check(probe: impl StorageProbe + 'static, path: &str) -> (StatusCode, String) {
	let response = health_router(Arc::new(probe))
		.oneshot(Request::get(path).body(Body::empty()).unwrap())
		.await
		.unwrap();
	assert_eq!(response.headers()["cache-control"], "no-store");
	assert!(response.headers().contains_key("strict-transport-security"));
	let status = response.status();
	let body = response.into_body().collect().await.unwrap().to_bytes();
	(status, String::from_utf8(body.to_vec()).unwrap())
}

#[tokio::test]
async fn op003_live_does_not_depend_on_the_storage() {
	let ok = (StatusCode::OK, r#"{"status":"ok"}"#.to_owned());
	assert_eq!(check(InMemoryProbe, "/health/live").await, ok);
	assert_eq!(check(Down, "/health/live").await, ok);
}

#[tokio::test]
async fn op004_ready_follows_the_storage() {
	assert_eq!(
		check(InMemoryProbe, "/health/ready").await.0,
		StatusCode::OK
	);
	let unavailable = (
		StatusCode::SERVICE_UNAVAILABLE,
		r#"{"status":"unavailable"}"#.to_owned(),
	);
	assert_eq!(check(Down, "/health/ready").await, unavailable);
	assert_eq!(check(Hung, "/health/ready").await, unavailable);
}

fn ask(address: SocketAddr) -> std::io::Result<String> {
	let mut stream = TcpStream::connect_timeout(&address, Duration::from_secs(2))?;
	stream.write_all(b"GET /slow HTTP/1.1\r\nHost: idp\r\n\r\n")?;
	let mut answer = String::new();
	stream.read_to_string(&mut answer)?;
	Ok(answer)
}

#[tokio::test(flavor = "multi_thread")]
async fn op002_the_requests_in_progress_finish_and_new_ones_are_refused() {
	let started = Arc::new(Notify::new());
	let release = Arc::new(Notify::new());
	let app = Router::new().route(
		"/slow",
		get({
			let (started, release) = (started.clone(), release.clone());
			move || async move {
				started.notify_one();
				release.notified().await;
				"done"
			}
		}),
	);
	let handle = Handle::new();
	let (terminate, terminated) = oneshot::channel::<()>();
	drain_on(
		async move { terminated.await.unwrap() },
		handle.clone(),
		Duration::from_secs(20),
	);
	let server = tokio::spawn(
		axum_server::bind("127.0.0.1:0".parse::<SocketAddr>().unwrap())
			.handle(handle.clone())
			.serve(app.into_make_service()),
	);
	let address = handle.listening().await.unwrap();
	let in_progress = tokio::task::spawn_blocking(move || ask(address));
	started.notified().await;

	terminate.send(()).unwrap();
	let mut refused = false;
	for _ in 0..50 {
		tokio::time::sleep(Duration::from_millis(20)).await;
		let connect = move || TcpStream::connect_timeout(&address, Duration::from_millis(500));
		if tokio::task::spawn_blocking(connect).await.unwrap().is_err() {
			refused = true;
			break;
		}
	}
	assert!(refused, "the server still accepts connections");
	assert!(!server.is_finished(), "it did not wait for the request");

	release.notify_one();
	let answer = in_progress.await.unwrap().unwrap();
	assert!(
		answer.contains("200 OK") && answer.ends_with("done"),
		"{answer}"
	);
	tokio::time::timeout(Duration::from_secs(5), server)
		.await
		.expect("the server ends once the request is answered")
		.unwrap()
		.unwrap();
}

#[test]
fn op001_the_binary_does_not_start_without_a_database() {
	// Otra carpeta de trabajo: que no lea el `.env.local` de desarrollo.
	let output = Command::new(env!("CARGO_BIN_EXE_identity-provider"))
		.current_dir(std::env::temp_dir())
		.env_clear()
		.envs(std::env::vars().filter(|(name, _)| !name.starts_with("IDP_")))
		.env("IDP_TLS_CERT_PATH", "missing.pem")
		.env("IDP_TLS_KEY_PATH", "missing.key")
		.env(
			"IDP_REGISTRATION_ENDPOINT",
			"https://idp.yimall.co/register",
		)
		.output()
		.unwrap();
	assert!(!output.status.success());
	// OP-006: también el motivo de no arrancar.
	let logs = String::from_utf8_lossy(&output.stdout);
	let line: serde_json::Value = serde_json::from_str(logs.trim()).expect("one JSON line");
	assert_eq!(line["level"], "ERROR");
	let message = line["message"].as_str().unwrap();
	assert!(message.contains("falta IDP_DATABASE_URL"), "{message}");
}
