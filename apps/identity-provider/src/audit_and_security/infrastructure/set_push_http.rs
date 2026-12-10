//! Envío push de SETs al endpoint del receptor (RFC 8935, FR-058, FR-059).
//!
//! Endurecimiento SSRF y de seguridad (el endpoint lo elige el cliente
//! receptor, no el operador):
//!
//! - solo `https` (`https_only`), sin redirecciones, sin proxy, 10 s por
//!   intento y sin credenciales de ningún tipo (el receptor se autentica por
//!   sí mismo con TLS y el JWS firmado; SSF no define credenciales del
//!   transmisor, ver duda de T-04);
//! - un resolutor propio comprueba **las direcciones con las que se
//!   conectará**: si alguna es de loopback, privada, de enlace local,
//!   multicast, no especificada, compartida (CGNAT), reservada o de
//!   documentación, no se conecta. Como la comprobación y la conexión usan
//!   el mismo resultado de la resolución, un servidor DNS que cambie su
//!   respuesta entre dos consultas (*DNS rebinding*) no puede esquivarla. Un
//!   receptor legítimo con IP privada (red interna) queda fuera de alcance
//!   por diseño;
//! - nada del JWS, de la URL ni de la respuesta sale en `Debug` ni en el
//!   registro de operación.

use std::io;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};
use std::time::Duration;

use async_trait::async_trait;
use ureq::Agent;
use ureq::config::Config;
use ureq::unversioned::resolver::{DefaultResolver, ResolvedSocketAddrs, Resolver};
use ureq::unversioned::transport::{DefaultConnector, NextTimeout};

use crate::audit_and_security::application::ports::{SetPushError, SetPushSender};
use crate::audit_and_security::domain::DeliveryEndpoint;

/// Plazo de cada intento (10 s, como el webhook, FR-076).
const PUSH_TIMEOUT_SECS: u64 = 10;
/// `Content-Type` de un SET (RFC 8935, sección 2).
const SET_CONTENT_TYPE: &str = "application/secevent+jwt";

/// ¿Es una dirección a la que el transmisor puede conectarse? Solo las
/// públicas enrutables.
pub fn is_public_address(address: IpAddr) -> bool {
	match address {
		IpAddr::V4(v4) => is_public_v4(v4),
		IpAddr::V6(v6) => is_public_v6(v6),
	}
}

fn is_public_v4(address: Ipv4Addr) -> bool {
	let [a, b, c, _] = address.octets();
	!(address.is_unspecified()
		|| address.is_loopback()
		|| address.is_private()
		|| address.is_link_local()
		|| address.is_broadcast()
		|| address.is_multicast()
		|| address.is_documentation()
		// 0.0.0.0/8 («esta red»)
		|| a == 0
		// 100.64.0.0/10 (espacio compartido, CGNAT)
		|| (a == 100 && (b & 0b1100_0000) == 64)
		// 192.0.0.0/24 (protocolo IETF)
		|| (a == 192 && b == 0 && c == 0)
		// 198.18.0.0/15 (pruebas de rendimiento)
		|| (a == 198 && (b & 0b1111_1110) == 18)
		// 240.0.0.0/4 (reservado)
		|| a >= 240)
}

fn is_public_v6(address: Ipv6Addr) -> bool {
	// ::ffff:a.b.c.d se juzga como la IPv4 que lleva.
	if let Some(v4) = address.to_ipv4_mapped() {
		return is_public_v4(v4);
	}
	let segments = address.segments();
	// 2002::/16 (6to4) lleva una IPv4 en los bytes 2 a 5.
	if segments[0] == 0x2002 {
		let v4 = Ipv4Addr::new(
			(segments[1] >> 8) as u8,
			segments[1] as u8,
			(segments[2] >> 8) as u8,
			segments[2] as u8,
		);
		return is_public_v4(v4);
	}
	!(address.is_unspecified()
		|| address.is_loopback()
		|| address.is_multicast()
		// fc00::/7 (únicas locales)
		|| (segments[0] & 0xfe00) == 0xfc00
		// fe80::/10 (enlace local)
		|| (segments[0] & 0xffc0) == 0xfe80
		// 2001:db8::/32 (documentación)
		|| (segments[0] == 0x2001 && segments[1] == 0x0db8)
		// 64:ff9b::/96 (NAT64: alcanza IPv4 internas)
		|| (segments[0] == 0x0064 && segments[1] == 0xff9b && segments[2..6] == [0, 0, 0, 0]))
}

/// Resolutor que solo admite destinos cuyas direcciones resueltas son todas
/// públicas (ver el documento del módulo sobre *DNS rebinding*).
#[derive(Debug)]
struct PublicOnlyResolver {
	inner: DefaultResolver,
	/// Solo las pruebas con servidores locales lo activan.
	allow_non_public: bool,
}

impl Resolver for PublicOnlyResolver {
	fn resolve(
		&self,
		uri: &ureq::http::Uri,
		config: &Config,
		timeout: NextTimeout,
	) -> Result<ResolvedSocketAddrs, ureq::Error> {
		let resolved = self.inner.resolve(uri, config, timeout)?;
		if self.allow_non_public || resolved.iter().all(|addr| is_public_address(addr.ip())) {
			Ok(resolved)
		} else {
			// Marca interna: el envío lo traduce a `BlockedDestination`.
			Err(ureq::Error::Io(io::Error::new(
				io::ErrorKind::PermissionDenied,
				"destino no público",
			)))
		}
	}
}

/// Solo 202 confirma (FR-058, RFC 8935 sección 2.3): ni 200 ni 204 ni
/// redirecciones.
fn classify(status: u16) -> Result<(), SetPushError> {
	if status == 202 {
		Ok(())
	} else {
		Err(SetPushError::Rejected)
	}
}

fn classify_error(error: &ureq::Error) -> SetPushError {
	match error {
		ureq::Error::Timeout(_) => SetPushError::TimedOut,
		ureq::Error::RequireHttpsOnly(_) => SetPushError::BlockedDestination,
		ureq::Error::Io(io) if io.kind() == io::ErrorKind::PermissionDenied => {
			SetPushError::BlockedDestination
		}
		_ => SetPushError::Unreachable,
	}
}

/// [`SetPushSender`] sobre `ureq` (bloqueante, en `spawn_blocking`).
#[derive(Debug, Clone)]
pub struct HttpSetPushSender {
	agent: Agent,
}

impl HttpSetPushSender {
	pub fn new() -> Self {
		Self::build(Duration::from_secs(PUSH_TIMEOUT_SECS), true)
	}

	fn build(timeout: Duration, strict: bool) -> Self {
		let config = Config::builder()
			.max_redirects(0)
			.http_status_as_error(false)
			.https_only(strict)
			.proxy(None)
			.timeout_global(Some(timeout))
			.build();
		let resolver = PublicOnlyResolver {
			inner: DefaultResolver::default(),
			allow_non_public: !strict,
		};
		Self {
			agent: Agent::with_parts(config, DefaultConnector::default(), resolver),
		}
	}

	/// Solo pruebas: admite `http` y destinos locales, con plazo propio.
	#[cfg(test)]
	fn permissive(timeout: Duration) -> Self {
		Self::build(timeout, false)
	}

	async fn post(&self, url: &str, jws: &str) -> Result<(), SetPushError> {
		let agent = self.agent.clone();
		let url = url.to_owned();
		let body = jws.to_owned();
		tokio::task::spawn_blocking(move || {
			agent
				.post(&url)
				.header("Content-Type", SET_CONTENT_TYPE)
				.header("Accept", "application/json")
				.send(body.as_bytes())
		})
		.await
		.map_err(|_| SetPushError::Unreachable)?
		.map_err(|error| classify_error(&error))
		.and_then(|response| classify(response.status().as_u16()))
	}
}

impl Default for HttpSetPushSender {
	fn default() -> Self {
		Self::new()
	}
}

#[async_trait]
impl SetPushSender for HttpSetPushSender {
	async fn push(&self, endpoint: &DeliveryEndpoint, jws: &str) -> Result<(), SetPushError> {
		self.post(endpoint.as_str(), jws).await
	}
}

#[cfg(test)]
mod tests {
	use std::io::{Read, Write};
	use std::net::TcpListener;
	use std::sync::mpsc;
	use std::thread;

	use super::*;

	fn ip(raw: &str) -> IpAddr {
		raw.parse().unwrap()
	}

	// Protección SSRF: ninguna dirección no pública pasa
	#[test]
	fn non_public_addresses_are_rejected() {
		for blocked in [
			"127.0.0.1",
			"127.8.8.8",
			"10.0.0.1",
			"172.16.0.1",
			"172.31.255.255",
			"192.168.1.1",
			"169.254.169.254",
			"0.0.0.0",
			"0.1.2.3",
			"100.64.0.1",
			"100.127.255.255",
			"192.0.0.1",
			"198.18.0.1",
			"198.19.255.255",
			"192.0.2.1",
			"224.0.0.1",
			"255.255.255.255",
			"240.0.0.1",
			"::1",
			"::",
			"fc00::1",
			"fd12:3456::1",
			"fe80::1",
			"ff02::1",
			"2001:db8::1",
			"::ffff:127.0.0.1",
			"::ffff:10.0.0.1",
			"::ffff:169.254.169.254",
			"2002:7f00:1::1",
			"2002:0a00:1::1",
			"64:ff9b::7f00:1",
		] {
			assert!(!is_public_address(ip(blocked)), "{blocked}");
		}
	}

	#[test]
	fn public_addresses_pass() {
		for public in [
			"8.8.8.8",
			"1.1.1.1",
			"172.15.255.255",
			"172.32.0.1",
			"100.63.255.255",
			"100.128.0.1",
			"198.17.255.255",
			"198.20.0.1",
			"223.255.255.255",
			"2606:4700:4700::1111",
			"::ffff:8.8.8.8",
			"2002:0808:0808::1",
		] {
			assert!(is_public_address(ip(public)), "{public}");
		}
	}

	// FR-058: solo 202 confirma
	#[test]
	fn only_202_confirms_a_delivery() {
		assert_eq!(classify(202), Ok(()));
		for status in [100, 200, 201, 204, 301, 302, 400, 401, 404, 410, 500, 503] {
			assert_eq!(classify(status), Err(SetPushError::Rejected), "{status}");
		}
	}

	/// Servidor local de una sola conexión: devuelve la solicitud cruda que
	/// recibió y responde con `response`.
	fn serve_once(response: &'static str) -> (String, mpsc::Receiver<String>) {
		let listener = TcpListener::bind("127.0.0.1:0").unwrap();
		let url = format!("http://{}/ssf/receptor?t=1", listener.local_addr().unwrap());
		let (tx, rx) = mpsc::channel();
		thread::spawn(move || {
			let Ok((mut stream, _)) = listener.accept() else {
				return;
			};
			let mut received = Vec::new();
			let mut chunk = [0_u8; 1024];
			loop {
				let n = stream.read(&mut chunk).unwrap_or(0);
				if n == 0 {
					break;
				}
				received.extend_from_slice(&chunk[..n]);
				let text = String::from_utf8_lossy(&received).to_string();
				if let Some(end) = text.find("\r\n\r\n") {
					let length = text[..end]
						.lines()
						.find_map(|line| {
							line.to_ascii_lowercase()
								.strip_prefix("content-length:")
								.and_then(|v| v.trim().parse::<usize>().ok())
						})
						.unwrap_or(0);
					if received.len() >= end + 4 + length {
						break;
					}
				}
			}
			let _ = tx.send(String::from_utf8_lossy(&received).to_string());
			let _ = stream.write_all(response.as_bytes());
		});
		(url, rx)
	}

	fn sender() -> HttpSetPushSender {
		HttpSetPushSender::permissive(Duration::from_secs(5))
	}

	// FR-058: POST con el tipo de RFC 8935, Accept y el JWS como cuerpo, sin
	// credenciales; 202 confirma
	#[tokio::test]
	async fn fr058_posts_the_jws_with_rfc8935_headers_and_202_confirms() {
		let (url, received) = serve_once("HTTP/1.1 202 Accepted\r\nContent-Length: 0\r\n\r\n");
		sender().post(&url, "aaa.bbb.ccc").await.unwrap();
		let request = received.recv().unwrap();
		let lowered = request.to_ascii_lowercase();
		assert!(request.starts_with("POST /ssf/receptor?t=1 HTTP/1.1"));
		assert!(lowered.contains("content-type: application/secevent+jwt\r\n"));
		assert!(lowered.contains("accept: application/json\r\n"));
		assert!(!lowered.contains("authorization:"));
		assert!(!lowered.contains("cookie:"));
		assert!(request.ends_with("\r\n\r\naaa.bbb.ccc"));
	}

	#[tokio::test]
	async fn other_statuses_do_not_confirm() {
		for response in [
			"HTTP/1.1 200 OK\r\nContent-Length: 0\r\n\r\n",
			"HTTP/1.1 204 No Content\r\n\r\n",
			"HTTP/1.1 400 Bad Request\r\nContent-Length: 0\r\n\r\n",
			"HTTP/1.1 500 Internal Server Error\r\nContent-Length: 0\r\n\r\n",
		] {
			let (url, _received) = serve_once(response);
			assert_eq!(
				sender().post(&url, "a.b.c").await,
				Err(SetPushError::Rejected),
				"{response}"
			);
		}
	}

	// Sin redirecciones: una 302 no se sigue (ni se confirma)
	#[tokio::test]
	async fn redirects_are_not_followed() {
		let (target, followed) = serve_once("HTTP/1.1 202 Accepted\r\nContent-Length: 0\r\n\r\n");
		let response: &'static str = Box::leak(
			format!("HTTP/1.1 302 Found\r\nLocation: {target}\r\nContent-Length: 0\r\n\r\n")
				.into_boxed_str(),
		);
		let (url, _received) = serve_once(response);
		assert_eq!(
			sender().post(&url, "a.b.c").await,
			Err(SetPushError::Rejected)
		);
		assert!(followed.recv_timeout(Duration::from_millis(300)).is_err());
	}

	#[tokio::test]
	async fn a_closed_port_is_unreachable() {
		let port = {
			let listener = TcpListener::bind("127.0.0.1:0").unwrap();
			listener.local_addr().unwrap().port()
		};
		assert_eq!(
			sender()
				.post(&format!("http://127.0.0.1:{port}/x"), "a.b.c")
				.await,
			Err(SetPushError::Unreachable)
		);
	}

	#[tokio::test]
	async fn a_silent_receiver_times_out() {
		let listener = TcpListener::bind("127.0.0.1:0").unwrap();
		let url = format!("http://{}/x", listener.local_addr().unwrap());
		let _held = thread::spawn(move || {
			let accepted = listener.accept();
			thread::sleep(Duration::from_secs(2));
			drop(accepted);
		});
		let slow = HttpSetPushSender::permissive(Duration::from_millis(300));
		assert_eq!(slow.post(&url, "a.b.c").await, Err(SetPushError::TimedOut));
	}

	// SSRF: el adaptador real no se conecta a destinos locales ni privados ni
	// a `http`, aunque el endpoint sea https válido
	#[tokio::test]
	async fn the_production_sender_refuses_local_destinations_without_connecting() {
		let listener = TcpListener::bind("127.0.0.1:0").unwrap();
		let port = listener.local_addr().unwrap().port();
		listener.set_nonblocking(true).unwrap();
		let sender = HttpSetPushSender::new();
		for url in [
			format!("https://127.0.0.1:{port}/x"),
			format!("https://localhost:{port}/x"),
			format!("https://[::1]:{port}/x"),
			"https://10.0.0.5/x".to_owned(),
			"https://169.254.169.254/latest/meta-data".to_owned(),
			format!("http://127.0.0.1:{port}/x"),
		] {
			let endpoint_result = sender.post(&url, "a.b.c").await;
			assert_eq!(
				endpoint_result,
				Err(SetPushError::BlockedDestination),
				"{url}"
			);
		}
		assert!(listener.accept().is_err(), "no debe haber conexiones");
	}

	#[tokio::test]
	async fn the_trait_entry_point_uses_the_validated_endpoint() {
		let endpoint = DeliveryEndpoint::parse("https://127.0.0.1:9/x").unwrap();
		assert_eq!(
			HttpSetPushSender::new().push(&endpoint, "a.b.c").await,
			Err(SetPushError::BlockedDestination)
		);
	}

	#[test]
	fn debug_reveals_nothing_about_deliveries() {
		let text = format!("{:?}", HttpSetPushSender::new());
		assert!(!text.contains("://"));
		assert!(!text.contains("secevent"));
	}
}
