//! Logs del proceso (IDP-ADR-002, OP-006 a OP-009).

use std::io::Write;
use std::sync::{Arc, Mutex};

use axum::Router;
use axum::body::Body;
use axum::http::{Request, Response, StatusCode};
use axum::routing::get;
use identity_provider::app::{
	InMemoryProbe, LogConfig, LogError, LogFormat, health_router, log_subscriber, with_request_logs,
};
use serde_json::Value;
use tower::ServiceExt;
use tracing::level_filters::LevelFilter;
use tracing_subscriber::fmt::MakeWriter;

#[derive(Clone, Default)]
struct Captured(Arc<Mutex<Vec<u8>>>);

impl Write for Captured {
	fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
		self.0.lock().unwrap().extend_from_slice(bytes);
		Ok(bytes.len())
	}

	fn flush(&mut self) -> std::io::Result<()> {
		Ok(())
	}
}

impl<'w> MakeWriter<'w> for Captured {
	type Writer = Self;

	fn make_writer(&'w self) -> Self {
		self.clone()
	}
}

impl Captured {
	fn text(&self) -> String {
		String::from_utf8(self.0.lock().unwrap().clone()).unwrap()
	}

	fn lines(&self) -> Vec<Value> {
		self.text()
			.lines()
			.map(|line| serde_json::from_str(line).expect("a JSON line"))
			.collect()
	}
}

const JSON: LogConfig = LogConfig {
	format: LogFormat::Json,
	level: LevelFilter::INFO,
};

fn app() -> Router {
	let inner = || async {
		tracing::warn!(target: "identity_provider::test", "algo interno");
		tracing::debug!(target: "identity_provider::test", "detalle");
		tracing::info!(target: "hyper::proto", "cookie: secreta");
		"ok"
	};
	with_request_logs(
		Router::new()
			.route("/account/cancel/{token}", get(inner))
			.route("/broken", get(|| async { StatusCode::SERVICE_UNAVAILABLE }))
			.merge(health_router(Arc::new(InMemoryProbe))),
	)
}

async fn logs_of(config: LogConfig, uri: &str) -> (Response<Body>, Captured) {
	let captured = Captured::default();
	let guard = tracing::subscriber::set_default(log_subscriber(config, captured.clone()));
	let request = Request::get(uri)
		.header("X-Request-Id", "elegido-por-el-cliente")
		.header("Cookie", "sesion=valor-secreto")
		.body(Body::empty())
		.unwrap();
	let response = app().oneshot(request).await.unwrap();
	drop(guard);
	(response, captured)
}

#[tokio::test]
async fn op006_op007_a_request_leaves_json_lines_joined_by_its_id() {
	let (response, logs) = logs_of(JSON, "/account/cancel/abc?code=123456").await;
	let id = response.headers()["x-request-id"]
		.to_str()
		.unwrap()
		.to_owned();
	let lines = logs.lines();
	let [inner, request] = lines.as_slice() else {
		panic!("two lines, got {lines:?}");
	};
	assert_eq!(inner["level"], "WARN");
	assert_eq!(inner["message"], "algo interno");
	assert_eq!(inner["target"], "identity_provider::test");
	assert!(inner["timestamp"].as_str().unwrap().ends_with('Z'));
	assert_eq!(request["level"], "INFO");
	assert_eq!(request["method"], "GET");
	assert_eq!(request["route"], "/account/cancel/{token}");
	assert_eq!(request["status"], 200);
	assert!(request["duration_ms"].is_u64());
	for line in [inner, request] {
		assert_eq!(line["span"]["request_id"], id.as_str());
	}
}

#[tokio::test]
async fn op008_the_id_is_new_in_every_request_whatever_the_client_sends() {
	let (first, _) = logs_of(JSON, "/broken").await;
	let (second, _) = logs_of(JSON, "/broken").await;
	let (first, second) = (
		&first.headers()["x-request-id"],
		&second.headers()["x-request-id"],
	);
	assert_ne!(first, second);
	assert_eq!(first.len(), 32);
}

#[tokio::test]
async fn op009_neither_the_path_nor_headers_reach_the_logs() {
	let config = LogConfig {
		level: LevelFilter::DEBUG,
		..JSON
	};
	for uri in [
		"/account/cancel/abc?code=123456",
		"/no-existe/abc?code=123456",
	] {
		let (_, logs) = logs_of(config, uri).await;
		let text = logs.text();
		assert!(text.contains("petición atendida"), "{text}");
		for secret in ["abc", "123456", "secret", "elegido", "no-existe"] {
			assert!(!text.contains(secret), "{secret}: {text}");
		}
	}
}

#[tokio::test]
async fn op007_a_server_error_stands_out_and_health_checks_stay_quiet() {
	let (_, logs) = logs_of(JSON, "/broken").await;
	assert_eq!(logs.lines()[0]["level"], "WARN");
	assert_eq!(logs.lines()[0]["status"], 503);
	let (_, logs) = logs_of(JSON, "/health/live").await;
	assert_eq!(logs.text(), "");
}

#[test]
fn op006_json_is_the_default_and_invalid_values_are_rejected() {
	let read = |format: &'static str, level: &'static str| {
		LogConfig::from_lookup(move |name| {
			Some(
				if name == "IDP_LOG_FORMAT" {
					format
				} else {
					level
				}
				.to_owned(),
			)
		})
	};
	assert_eq!(LogConfig::from_lookup(|_| None), Ok(JSON));
	assert_eq!(read("", ""), Ok(JSON));
	assert_eq!(
		read("text", "debug"),
		Ok(LogConfig {
			format: LogFormat::Text,
			level: LevelFilter::DEBUG
		})
	);
	assert_eq!(read("xml", ""), Err(LogError::Format));
	assert_eq!(read("", "trace"), Err(LogError::Level));
}
