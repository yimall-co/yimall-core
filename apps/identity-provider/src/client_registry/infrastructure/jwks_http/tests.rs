use std::io::{Read, Write};
use std::net::{IpAddr, TcpListener, TcpStream};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use super::address_policy::is_forbidden_address;
use super::*;
use crate::shared_kernel::ArgumentKind;

const JWKS: &str = r#"{"keys":[{"kty":"RSA","n":"sXchDaQebHnPiGvyDOAT4saGEUetSyo9","e":"AQAB"}]}"#;

fn relaxed() -> JwksHttpConfig {
	JwksHttpConfig {
		require_https: false,
		allow_private_addresses: true,
		timeout: Duration::from_secs(2),
		max_bytes: 4096,
	}
}

/// Servidor mínimo de una sola conexión. Devuelve el puerto y un `JoinHandle`
/// que indica si llegó a recibir una conexión dentro de `wait`.
fn serve(
	wait: Duration,
	handler: impl FnOnce(&mut TcpStream) + Send + 'static,
) -> (u16, JoinHandle<bool>) {
	let listener = TcpListener::bind("127.0.0.1:0").unwrap();
	listener.set_nonblocking(true).unwrap();
	let port = listener.local_addr().unwrap().port();
	let handle = thread::spawn(move || {
		let deadline = Instant::now() + wait;
		while Instant::now() < deadline {
			match listener.accept() {
				Ok((mut stream, _)) => {
					stream.set_nonblocking(false).unwrap();
					drain_request(&mut stream);
					handler(&mut stream);
					return true;
				}
				Err(_) => thread::sleep(Duration::from_millis(10)),
			}
		}
		false
	});
	(port, handle)
}

fn drain_request(stream: &mut TcpStream) {
	stream
		.set_read_timeout(Some(Duration::from_secs(2)))
		.unwrap();
	let mut seen = Vec::new();
	let mut chunk = [0u8; 512];
	while !seen.windows(4).any(|window| window == b"\r\n\r\n") {
		match stream.read(&mut chunk) {
			Ok(0) | Err(_) => break,
			Ok(read) => seen.extend_from_slice(&chunk[..read]),
		}
	}
}

fn respond(stream: &mut TcpStream, status: &str, extra_headers: &str, body: &str) {
	let response = format!(
		"HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n{extra_headers}\r\n{body}",
		body.len()
	);
	let _ = stream.write_all(response.as_bytes());
	let _ = stream.flush();
}

fn url(port: u16) -> AbsoluteUrl {
	AbsoluteUrl::parse(&format!("http://127.0.0.1:{port}/jwks.json")).unwrap()
}

fn assert_invalid_client_metadata(result: Result<Jwks, DomainError>) {
	match result {
		Err(error) => assert_eq!(
			error.argument_kind(),
			Some(ArgumentKind::InvalidClientMetadata),
			"{error:?}"
		),
		Ok(jwks) => panic!("se esperaba un error, llegó {jwks:?}"),
	}
}

// ---- Clasificación de direcciones (D-20) ------------------------------------

// D-20: se rechazan las direcciones no públicas y se admiten las públicas
#[test]
fn d20_address_classification_table() {
	let forbidden = [
		"0.0.0.0",
		"0.1.2.3",
		"10.0.0.1",
		"10.255.255.255",
		"127.0.0.1",
		"127.255.0.9",
		"169.254.169.254",
		"172.16.0.1",
		"172.31.255.255",
		"192.168.1.1",
		"100.64.0.1",
		"100.127.255.255",
		"192.0.0.8",
		"192.0.2.1",
		"198.18.0.1",
		"198.51.100.7",
		"203.0.113.10",
		"224.0.0.1",
		"240.0.0.1",
		"255.255.255.255",
		"::",
		"::1",
		"fe80::1",
		"fc00::1",
		"fd12:3456:789a::1",
		"ff02::1",
		"fec0::1",
		"::ffff:127.0.0.1",
		"::ffff:10.1.2.3",
		"::ffff:169.254.169.254",
		"::127.0.0.1",
		"64:ff9b::7f00:1",
		"2002:7f00:1::1",
		"2001:db8::1",
	];
	for raw in forbidden {
		let ip: IpAddr = raw.parse().unwrap();
		assert!(is_forbidden_address(ip), "{raw} debería rechazarse");
	}
	let allowed = [
		"1.1.1.1",
		"8.8.8.8",
		"93.184.216.34",
		"172.15.255.255",
		"172.32.0.1",
		"100.63.255.255",
		"100.128.0.1",
		"2606:4700:4700::1111",
		"2001:4860:4860::8888",
		"::ffff:8.8.8.8",
	];
	for raw in allowed {
		let ip: IpAddr = raw.parse().unwrap();
		assert!(!is_forbidden_address(ip), "{raw} debería admitirse");
	}
}

// ---- Contra un servidor local ---------------------------------------------------

// FR-092: un JWK Set válido se descarga y se interpreta
#[tokio::test]
async fn fr092_a_valid_jwks_is_fetched() {
	let (port, server) = serve(Duration::from_secs(3), |stream| {
		respond(stream, "200 OK", "Content-Type: application/json\r\n", JWKS);
	});
	let jwks = HttpJwksFetcher::new(relaxed())
		.fetch(&url(port))
		.await
		.unwrap();
	assert_eq!(jwks.key_count(), 1);
	assert!(server.join().unwrap());
}

// FR-092: JSON inválido o sin claves válidas → invalid_client_metadata
#[tokio::test]
async fn fr092_an_invalid_document_is_invalid_client_metadata() {
	for body in ["esto no es json", r#"{"keys":[]}"#, r#"{"nada":1}"#] {
		let (port, server) = serve(Duration::from_secs(3), move |stream| {
			respond(stream, "200 OK", "", body);
		});
		assert_invalid_client_metadata(HttpJwksFetcher::new(relaxed()).fetch(&url(port)).await);
		server.join().unwrap();
	}
}

// FR-092: una respuesta que no es 200 es un fallo de acceso
#[tokio::test]
async fn fr092_a_non_success_status_is_invalid_client_metadata() {
	for status in [
		"404 Not Found",
		"500 Internal Server Error",
		"204 No Content",
	] {
		let (port, server) = serve(Duration::from_secs(3), move |stream| {
			respond(stream, status, "", JWKS);
		});
		assert_invalid_client_metadata(HttpJwksFetcher::new(relaxed()).fetch(&url(port)).await);
		server.join().unwrap();
	}
}

// D-20: una respuesta mayor que el límite se rechaza
#[tokio::test]
async fn d20_a_response_over_the_size_limit_is_rejected() {
	let padding = " ".repeat(5000);
	let body = format!(r#"{{"keys":[{{"kty":"RSA","n":"sXchDaQe","e":"AQAB"}}]{padding}}}"#);
	let (port, server) = serve(Duration::from_secs(3), move |stream| {
		respond(stream, "200 OK", "", &body);
	});
	assert_invalid_client_metadata(HttpJwksFetcher::new(relaxed()).fetch(&url(port)).await);
	server.join().unwrap();

	// El mismo documento cabe si el límite es mayor.
	let padding = " ".repeat(5000);
	let body = format!(r#"{{"keys":[{{"kty":"RSA","n":"sXchDaQe","e":"AQAB"}}]{padding}}}"#);
	let (port, server) = serve(Duration::from_secs(3), move |stream| {
		respond(stream, "200 OK", "", &body);
	});
	let config = JwksHttpConfig {
		max_bytes: 16 * 1024,
		..relaxed()
	};
	assert!(HttpJwksFetcher::new(config).fetch(&url(port)).await.is_ok());
	server.join().unwrap();
}

// D-20: un servidor que no responde a tiempo falla por el timeout
#[tokio::test]
async fn d20_a_slow_server_times_out() {
	let (port, server) = serve(Duration::from_secs(3), |_| {
		thread::sleep(Duration::from_secs(3));
	});
	let config = JwksHttpConfig {
		timeout: Duration::from_millis(300),
		..relaxed()
	};
	let started = Instant::now();
	assert_invalid_client_metadata(HttpJwksFetcher::new(config).fetch(&url(port)).await);
	assert!(
		started.elapsed() < Duration::from_millis(2500),
		"{:?}",
		started.elapsed()
	);
	server.join().unwrap();
}

// D-20: no se siguen redirecciones
#[tokio::test]
async fn d20_redirects_are_not_followed() {
	let (target_port, target) = serve(Duration::from_millis(800), |stream| {
		respond(stream, "200 OK", "", JWKS);
	});
	let (port, server) = serve(Duration::from_secs(3), move |stream| {
		let location = format!("Location: http://127.0.0.1:{target_port}/jwks.json\r\n");
		respond(stream, "302 Found", &location, "");
	});
	assert_invalid_client_metadata(HttpJwksFetcher::new(relaxed()).fetch(&url(port)).await);
	server.join().unwrap();
	assert!(
		!target.join().unwrap(),
		"el destino de la redirección recibió una conexión"
	);
}

// D-20: con las opciones estrictas (por defecto) `http` se rechaza sin conectar
#[tokio::test]
async fn d20_the_strict_default_rejects_plain_http_without_connecting() {
	let (port, server) = serve(Duration::from_millis(600), |stream| {
		respond(stream, "200 OK", "", JWKS);
	});
	assert_invalid_client_metadata(
		HttpJwksFetcher::new(JwksHttpConfig::default())
			.fetch(&url(port))
			.await,
	);
	assert!(!server.join().unwrap(), "no debía conectar");
}

// D-20: con https exigido relajado pero sin direcciones privadas, loopback se rechaza sin conectar
#[tokio::test]
async fn d20_loopback_is_rejected_without_connecting_when_private_addresses_are_not_allowed() {
	let (port, server) = serve(Duration::from_millis(600), |stream| {
		respond(stream, "200 OK", "", JWKS);
	});
	let config = JwksHttpConfig {
		require_https: false,
		..JwksHttpConfig::default()
	};
	assert_invalid_client_metadata(HttpJwksFetcher::new(config.clone()).fetch(&url(port)).await);
	assert!(!server.join().unwrap(), "no debía conectar");

	// También por nombre: `localhost` resuelve a loopback.
	let (port, server) = serve(Duration::from_millis(600), |stream| {
		respond(stream, "200 OK", "", JWKS);
	});
	let by_name = AbsoluteUrl::parse(&format!("http://localhost:{port}/jwks.json")).unwrap();
	assert_invalid_client_metadata(HttpJwksFetcher::new(config).fetch(&by_name).await);
	assert!(!server.join().unwrap(), "no debía conectar");
}

// D-20: los valores por defecto son los estrictos
#[test]
fn d20_the_defaults_are_strict() {
	let config = JwksHttpConfig::default();
	assert!(config.require_https);
	assert!(!config.allow_private_addresses);
	assert!(config.timeout > Duration::ZERO);
	assert!(config.max_bytes > 0);
}
