//! Configuración del proceso, leída del entorno (D-19, D-22, D-16).

mod database;

use std::fmt;
use std::net::SocketAddr;
use std::path::PathBuf;

use thiserror::Error;
use url::Url;

pub use database::{ContextDatabases, DatabaseContext};

const DEFAULT_BIND_ADDR: &str = "0.0.0.0:8443";
/// Tamaño máximo de cuerpo por defecto: 64 KiB (D-16).
const DEFAULT_MAX_BODY_BYTES: usize = 64 * 1024;

/// Error de configuración. Nunca incluye valores secretos.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum ConfigError {
	#[error("falta la variable de entorno obligatoria {0}")]
	Missing(&'static str),
	#[error("la variable {variable} no es válida: {reason}")]
	Invalid {
		variable: &'static str,
		reason: &'static str,
	},
}

/// Configuración del Identity Provider.
///
/// `Debug` oculta el token de administración (NFR-003).
#[derive(Clone)]
pub struct AppConfig {
	/// `IDP_BIND_ADDR` (por defecto `0.0.0.0:8443`).
	pub bind_addr: SocketAddr,
	/// `IDP_TLS_CERT_PATH`: certificado en PEM (obligatoria, D-22, NFR-004).
	pub tls_cert_path: PathBuf,
	/// `IDP_TLS_KEY_PATH`: clave privada en PEM (obligatoria, D-22).
	pub tls_key_path: PathBuf,
	/// `IDP_REGISTRATION_ENDPOINT`: URL pública `https` de `/register`
	/// (obligatoria); de ella sale la `registration_client_uri` (FR-002).
	pub registration_endpoint: String,
	/// `IDP_ADMIN_TOKEN` (D-19). Sin él la API de administración deniega todo.
	pub admin_token: Option<String>,
	/// `IDP_MAX_BODY_BYTES` (D-16).
	pub max_body_bytes: usize,
	/// `IDP_DATABASE_URL` (opcional): URL `postgres://…` de la base de datos.
	/// Es secreta (lleva la contraseña). Sin ella el almacenamiento es en
	/// memoria y se pierde al reiniciar: solo para desarrollo (D-2).
	pub database_url: Option<String>,
	/// URL del rol dedicado de cada contexto (ADR-002) y tamaño del pool.
	/// Un contexto sin la suya usa `database_url`.
	pub context_databases: ContextDatabases,
}

impl AppConfig {
	/// Lee la configuración de las variables de entorno del proceso.
	pub fn from_env() -> Result<Self, ConfigError> {
		Self::from_lookup(|name| std::env::var(name).ok())
	}

	/// Igual que `from_env` con una fuente de variables inyectada (pruebas).
	/// Una variable vacía cuenta como ausente.
	pub fn from_lookup(lookup: impl Fn(&str) -> Option<String>) -> Result<Self, ConfigError> {
		let get = |name: &str| lookup(name).filter(|value| !value.is_empty());
		let required = |name: &'static str| get(name).ok_or(ConfigError::Missing(name));

		let bind_addr = get("IDP_BIND_ADDR")
			.as_deref()
			.unwrap_or(DEFAULT_BIND_ADDR)
			.parse()
			.map_err(|_| ConfigError::Invalid {
				variable: "IDP_BIND_ADDR",
				reason: "debe ser una dirección de socket, p. ej. 0.0.0.0:8443",
			})?;
		let max_body_bytes = match get("IDP_MAX_BODY_BYTES") {
			None => DEFAULT_MAX_BODY_BYTES,
			Some(raw) => raw.parse::<usize>().ok().filter(|bytes| *bytes > 0).ok_or(
				ConfigError::Invalid {
					variable: "IDP_MAX_BODY_BYTES",
					reason: "debe ser un entero positivo de bytes",
				},
			)?,
		};
		Ok(Self {
			bind_addr,
			tls_cert_path: PathBuf::from(required("IDP_TLS_CERT_PATH")?),
			tls_key_path: PathBuf::from(required("IDP_TLS_KEY_PATH")?),
			registration_endpoint: validate_endpoint(required("IDP_REGISTRATION_ENDPOINT")?)?,
			admin_token: get("IDP_ADMIN_TOKEN"),
			max_body_bytes,
			database_url: get("IDP_DATABASE_URL")
				.map(|raw| validate_database_url("IDP_DATABASE_URL", raw))
				.transpose()?,
			context_databases: ContextDatabases::from_lookup(&lookup)?,
		})
	}
}

impl AppConfig {
	/// La URL con la que se conecta un contexto: la de su rol o la general.
	pub fn database_url_of(&self, context: DatabaseContext) -> Option<&str> {
		self.context_databases
			.url_of(context)
			.or(self.database_url.as_deref())
	}
}

/// El endpoint público debe ser `https` (NFR-004) y sin consulta ni
/// fragmento: de él se derivan las URIs de gestión de cada cliente.
fn validate_endpoint(raw: String) -> Result<String, ConfigError> {
	let invalid = |reason| ConfigError::Invalid {
		variable: "IDP_REGISTRATION_ENDPOINT",
		reason,
	};
	let url = Url::parse(&raw).map_err(|_| invalid("debe ser una URL absoluta"))?;
	if url.scheme() != "https" || url.host_str().is_none() {
		return Err(invalid("debe ser una URL https con host"));
	}
	if url.query().is_some() || url.fragment().is_some() {
		return Err(invalid("no debe llevar consulta ni fragmento"));
	}
	Ok(raw)
}

/// Solo se admite la forma de URL `postgres://` o `postgresql://`. El error
/// no repite el valor: puede llevar la contraseña (NFR-003).
fn validate_database_url(variable: &'static str, raw: String) -> Result<String, ConfigError> {
	if raw.starts_with("postgres://") || raw.starts_with("postgresql://") {
		Ok(raw)
	} else {
		Err(ConfigError::Invalid {
			variable,
			reason: "debe ser una URL postgres:// o postgresql://",
		})
	}
}

impl fmt::Debug for AppConfig {
	fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
		f.debug_struct("AppConfig")
			.field("bind_addr", &self.bind_addr)
			.field("tls_cert_path", &self.tls_cert_path)
			.field("tls_key_path", &self.tls_key_path)
			.field("registration_endpoint", &self.registration_endpoint)
			.field(
				"admin_token",
				&self.admin_token.as_ref().map(|_| "<redacted>"),
			)
			.field("max_body_bytes", &self.max_body_bytes)
			.field(
				"database_url",
				&self.database_url.as_ref().map(|_| "<redacted>"),
			)
			.finish()
	}
}

#[cfg(test)]
mod tests;
