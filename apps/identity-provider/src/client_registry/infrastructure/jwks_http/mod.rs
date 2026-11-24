//! Adaptador HTTP del puerto `JwksFetcher` (FR-092, D-20).
//!
//! Descarga el JWK Set de un `jwks_uri` que controla el cliente, es decir,
//! una URL no confiable: es una superficie SSRF. Defensas:
//! - solo `https` (relajable para pruebas);
//! - sin redirecciones (un 3xx es un fallo);
//! - el resolver de nombres filtra las IP resueltas **antes de conectar**, de
//!   modo que la IP validada es la misma a la que se conecta (sin TOCTOU ni
//!   *DNS rebinding*): si alguna de las direcciones es privada, loopback,
//!   link-local, CGNAT, ULA, etc., se rechaza el destino entero;
//! - sin proxy del entorno (`HTTP_PROXY` saltaría el filtro);
//! - timeout total y de conexión, y límite del tamaño de la respuesta;
//! - cualquier fallo se informa igual (`invalid_client_metadata`), sin
//!   revelar si el destino existe ni por qué falló.

mod address_policy;
mod resolver;

use std::time::Duration;

use ureq::Agent;
use ureq::config::Config;
use ureq::unversioned::transport::DefaultConnector;

use self::resolver::FilteringResolver;
use crate::client_registry::application::ports::JwksFetcher;
use crate::client_registry::domain::{AbsoluteUrl, Jwks};
use crate::shared_kernel::DomainError;

/// Opciones del adaptador. Los valores por defecto son los estrictos: los
/// relajamientos existen solo para pruebas.
#[derive(Debug, Clone)]
pub struct JwksHttpConfig {
	/// Exigir `https` (por defecto sí).
	pub require_https: bool,
	/// Permitir destinos en direcciones privadas, loopback, etc. (por defecto
	/// no).
	pub allow_private_addresses: bool,
	/// Plazo total de la consulta y de la conexión.
	pub timeout: Duration,
	/// Tamaño máximo del cuerpo de la respuesta, en bytes.
	pub max_bytes: u64,
}

impl Default for JwksHttpConfig {
	fn default() -> Self {
		Self {
			require_https: true,
			allow_private_addresses: false,
			timeout: Duration::from_secs(5),
			max_bytes: 64 * 1024,
		}
	}
}

/// `JwksFetcher` sobre `ureq` (cliente síncrono).
#[derive(Debug)]
pub struct HttpJwksFetcher {
	agent: Agent,
	config: JwksHttpConfig,
}

impl HttpJwksFetcher {
	pub fn new(config: JwksHttpConfig) -> Self {
		let agent_config = Config::builder()
			.https_only(config.require_https)
			.max_redirects(0)
			// Un 4xx/5xx llega como respuesta y lo juzga `fetch`.
			.http_status_as_error(false)
			// Sin proxy del entorno: saltaría el filtro de direcciones.
			.proxy(None)
			.timeout_global(Some(config.timeout))
			.timeout_connect(Some(config.timeout))
			.build();
		let resolver = FilteringResolver::new(config.allow_private_addresses);
		let agent = Agent::with_parts(agent_config, DefaultConnector::default(), resolver);
		Self { agent, config }
	}

	fn download(&self, uri: &AbsoluteUrl) -> Result<String, ureq::Error> {
		let mut response = self
			.agent
			.get(uri.as_str())
			.header("Accept", "application/json")
			.call()?;
		if response.status().as_u16() != 200 {
			return Err(ureq::Error::StatusCode(response.status().as_u16()));
		}
		response
			.body_mut()
			.with_config()
			.limit(self.config.max_bytes)
			.read_to_string()
	}
}

impl JwksFetcher for HttpJwksFetcher {
	fn fetch(&self, uri: &AbsoluteUrl) -> Result<Jwks, DomainError> {
		if self.config.require_https && !uri.is_https() {
			return Err(DomainError::invalid_client_metadata(
				"FR-092: el jwks_uri debe usar https",
			));
		}
		let document = self.download(uri).map_err(|_| {
			DomainError::invalid_client_metadata("FR-092: el jwks_uri no es accesible")
		})?;
		Jwks::parse(&document)
	}
}

#[cfg(test)]
mod tests;
