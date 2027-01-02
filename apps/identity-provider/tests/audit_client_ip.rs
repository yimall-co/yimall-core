//! US-024 (FR-088 a FR-090, BR-029): la IP del cliente detrás de un proxy de
//! confianza. Se prueba la capa que envuelve a toda la aplicación.

use std::collections::HashMap;
use std::net::SocketAddr;

use axum::Router;
use axum::body::Body;
use axum::extract::ConnectInfo;
use axum::http::Request;
use axum::routing::get;
use http_body_util::BodyExt;
use identity_provider::app::behind_trusted_proxies;
use identity_provider::audit_and_security::infrastructure::config::{
	AuditConfig, AuditConfigError, TRUSTED_PROXIES_VAR,
};
use tower::ServiceExt;

const PROXY: &str = "10.0.0.2:40000";
const CLIENT: &str = "203.0.113.7";

fn config(proxies: Option<&str>) -> Result<AuditConfig, AuditConfigError> {
	let vars: HashMap<&str, &str> = proxies
		.map(|value| (TRUSTED_PROXIES_VAR, value))
		.into_iter()
		.collect();
	AuditConfig::from_lookup(|name| vars.get(name).map(|value| (*value).to_owned()))
}

/// Responde la IP que ven los contextos, o «sin IP».
async fn seen(proxies: Option<&str>, peer: &str, forwarded: &[&str]) -> String {
	let inner = Router::new().route(
		"/",
		get(|request: axum::extract::Request| async move {
			request
				.extensions()
				.get::<ConnectInfo<SocketAddr>>()
				.map_or_else(
					|| "sin IP".to_owned(),
					|ConnectInfo(addr)| addr.ip().to_string(),
				)
		}),
	);
	let app = behind_trusted_proxies(inner, config(proxies).unwrap().trusted_proxies);
	let mut builder = Request::builder().uri("/");
	for value in forwarded {
		builder = builder.header("X-Forwarded-For", *value);
	}
	let mut request = builder.body(Body::empty()).unwrap();
	request
		.extensions_mut()
		.insert(ConnectInfo(peer.parse::<SocketAddr>().unwrap()));
	let response = app.oneshot(request).await.unwrap();
	let bytes = response.into_body().collect().await.unwrap().to_bytes();
	String::from_utf8(bytes.to_vec()).unwrap()
}

// FR-088
#[tokio::test]
async fn a_trusted_proxy_names_the_client() {
	assert_eq!(seen(Some("10.0.0.2"), PROXY, &[CLIENT]).await, CLIENT);
	assert_eq!(seen(Some("10.0.0.0/8"), PROXY, &[CLIENT]).await, CLIENT);
	assert_eq!(
		seen(
			Some("192.0.2.1, fd00::/8"),
			"[fd00::5]:40000",
			&["2001:db8::1"]
		)
		.await,
		"2001:db8::1"
	);
	// Un socket dual presenta las IPv4 como IPv6.
	assert_eq!(
		seen(Some("10.0.0.2"), "[::ffff:10.0.0.2]:40000", &[CLIENT]).await,
		CLIENT
	);
}

// FR-089
#[tokio::test]
async fn the_header_of_anyone_else_is_ignored() {
	for proxies in [None, Some("10.0.0.2"), Some("10.0.0.0/24")] {
		assert_eq!(
			seen(proxies, "198.51.100.9:5000", &[CLIENT]).await,
			"198.51.100.9",
			"{proxies:?}"
		);
	}
	assert_eq!(seen(None, PROXY, &[CLIENT]).await, "10.0.0.2");
}

// FR-090: nunca la del proxy, ni una que un cliente pudiera haber añadido
#[tokio::test]
async fn a_trusted_proxy_without_one_valid_address_leaves_no_address() {
	let cases: [&[&str]; 6] = [
		&[],
		&[""],
		&["no-es-una-ip"],
		&["203.0.113.7, 198.51.100.4"],
		&["203.0.113.7", "198.51.100.4"],
		&["203.0.113.7:5000"],
	];
	for forwarded in cases {
		assert_eq!(
			seen(Some("10.0.0.2"), PROXY, forwarded).await,
			"sin IP",
			"{forwarded:?}"
		);
	}
}

// BR-029: sin la variable no hay ninguno; un valor inválido impide arrancar
#[test]
fn an_invalid_list_of_proxies_is_refused() {
	for bad in [
		"proxy",
		"10.0.0.0/33",
		"10.0.0.2/",
		"fd00::/129",
		"::ffff:10.0.0.2",
		",",
		"10.0.0.2,x",
	] {
		assert_eq!(
			config(Some(bad)).unwrap_err(),
			AuditConfigError::TrustedProxiesInvalid,
			"{bad}"
		);
	}
	assert!(config(Some(" ")).is_ok());
}
