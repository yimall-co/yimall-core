//! Configuración de `audit-and-security`, leída del entorno.
//!
//! Todo es opcional: sin webhook no hay entregas (decisión 6, FR-018), sin
//! clientes SSF la API de streams deniega todo (decisión 14) y los intervalos
//! tienen valores por omisión. Un valor **presente pero inválido** sí impide
//! arrancar (no se degrada en silencio). Ningún error incluye valores: solo
//! el nombre de la variable.

use std::collections::HashSet;
use std::fmt;
use std::time::Duration;

use thiserror::Error;

use super::background::BackgroundIntervals;
use super::webhook_http::WebhookConfig;
use crate::audit_and_security::domain::{ClientId, TrustedProxies};

/// URL `https` del webhook de alertas.
pub const WEBHOOK_URL_VAR: &str = "IDP_ALERT_WEBHOOK_URL";
/// Secreto HMAC del webhook de alertas.
pub const WEBHOOK_SECRET_VAR: &str = "IDP_ALERT_WEBHOOK_SECRET";
/// Clientes receptores SSF: `client_id=token` separados por comas.
pub const SSF_CLIENTS_VAR: &str = "IDP_SSF_CLIENTS";
/// Segundos entre pasadas de entrega (webhook, firma y envío push de SETs).
pub const DELIVERY_INTERVAL_VAR: &str = "IDP_AUDIT_DELIVERY_INTERVAL_SECS";
/// Segundos entre pasadas que cierran los bloqueos de IP expirados.
pub const BLOCK_EXPIRY_INTERVAL_VAR: &str = "IDP_AUDIT_BLOCK_EXPIRY_INTERVAL_SECS";
/// Segundos entre pasadas de mantenimiento (purga de la copia central a 90
/// días y barrido de SETs poll de 7 días).
pub const MAINTENANCE_INTERVAL_VAR: &str = "IDP_AUDIT_MAINTENANCE_INTERVAL_SECS";
/// Proxies de confianza: direcciones IP o rangos separados por comas (BR-029).
pub const TRUSTED_PROXIES_VAR: &str = "IDP_TRUSTED_PROXIES";

/// Tope razonable de un intervalo: un día.
const MAX_INTERVAL_SECS: u64 = 86_400;

/// Una variable presente que no se puede usar. Nombra la variable, nunca su
/// valor.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum AuditConfigError {
	#[error("IDP_ALERT_WEBHOOK_URL e IDP_ALERT_WEBHOOK_SECRET deben definirse juntas")]
	WebhookIncomplete,
	#[error("la variable IDP_ALERT_WEBHOOK_URL no es una URL https válida")]
	WebhookUrlInvalid,
	#[error("la variable IDP_ALERT_WEBHOOK_SECRET no es válida")]
	WebhookSecretInvalid,
	#[error(
		"la variable IDP_SSF_CLIENTS no es válida (formato client_id=token,client_id=token; sin \
		 tokens vacíos ni repetidos)"
	)]
	SsfClientsInvalid,
	#[error("la variable {0} debe ser un número entero de segundos entre 1 y 86400")]
	IntervalInvalid(&'static str),
	#[error(
		"la variable IDP_TRUSTED_PROXIES debe listar direcciones IP o rangos separados por comas"
	)]
	TrustedProxiesInvalid,
}

/// Configuración leída del entorno. `Debug` no muestra la URL, el secreto ni
/// los tokens.
#[derive(Clone)]
pub struct AuditConfig {
	/// Webhook de alertas; `None` si no se configuró (no se crean entregas).
	pub webhook: Option<WebhookConfig>,
	/// `(token, client_id)` de los clientes receptores SSF.
	pub ssf_clients: Vec<(String, ClientId)>,
	pub intervals: BackgroundIntervals,
	/// Proxies de los que se acepta la IP del cliente; ninguno por omisión.
	pub trusted_proxies: TrustedProxies,
}

impl fmt::Debug for AuditConfig {
	fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
		f.debug_struct("AuditConfig")
			.field("webhook", &self.webhook.as_ref().map(|_| "<redacted>"))
			.field("ssf_clients", &self.ssf_clients.len())
			.field("intervals", &self.intervals)
			.field("trusted_proxies", &self.trusted_proxies)
			.finish()
	}
}

impl AuditConfig {
	/// Lee las variables del proceso.
	pub fn from_env() -> Result<Self, AuditConfigError> {
		Self::from_lookup(|name| std::env::var(name).ok())
	}

	/// Igual con una fuente de variables inyectada (pruebas). Una variable
	/// vacía cuenta como ausente.
	pub fn from_lookup(lookup: impl Fn(&str) -> Option<String>) -> Result<Self, AuditConfigError> {
		let get = |name: &str| lookup(name).filter(|value| !value.trim().is_empty());
		let webhook = match (get(WEBHOOK_URL_VAR), get(WEBHOOK_SECRET_VAR)) {
			(None, None) => None,
			(Some(url), Some(secret)) => Some(webhook(&url, &secret)?),
			_ => return Err(AuditConfigError::WebhookIncomplete),
		};
		let ssf_clients = match get(SSF_CLIENTS_VAR) {
			None => Vec::new(),
			Some(raw) => parse_ssf_clients(&raw)?,
		};
		let defaults = BackgroundIntervals::default();
		let delivery = interval(&get, DELIVERY_INTERVAL_VAR, defaults.delivery)?;
		let maintenance = interval(&get, MAINTENANCE_INTERVAL_VAR, defaults.maintenance)?;
		let block_expiry = interval(&get, BLOCK_EXPIRY_INTERVAL_VAR, defaults.block_expiry)?;
		let trusted_proxies = match get(TRUSTED_PROXIES_VAR) {
			None => TrustedProxies::default(),
			Some(list) => {
				TrustedProxies::parse(&list).ok_or(AuditConfigError::TrustedProxiesInvalid)?
			}
		};
		Ok(Self {
			webhook,
			ssf_clients,
			trusted_proxies,
			intervals: BackgroundIntervals {
				delivery,
				maintenance,
				block_expiry,
				..defaults
			},
		})
	}
}

/// La URL debe ser `https` (el secreto firma cada envío y viaja el cuerpo de
/// las alertas), y el secreto no puede ser vacío.
fn webhook(url: &str, secret: &str) -> Result<WebhookConfig, AuditConfigError> {
	let parsed = url::Url::parse(url.trim()).map_err(|_| AuditConfigError::WebhookUrlInvalid)?;
	if parsed.scheme() != "https" || parsed.host_str().is_none() {
		return Err(AuditConfigError::WebhookUrlInvalid);
	}
	WebhookConfig::new(url, secret).map_err(|_| AuditConfigError::WebhookSecretInvalid)
}

/// `client_id=token` separados por comas; se parte en el **primer** `=`. Un
/// `client_id` no puede contener `=` ni comas; un token no puede contener
/// comas. No se admiten tokens repetidos (no identificarían a un único
/// cliente).
fn parse_ssf_clients(raw: &str) -> Result<Vec<(String, ClientId)>, AuditConfigError> {
	let invalid = AuditConfigError::SsfClientsInvalid;
	let mut seen_tokens = HashSet::new();
	let mut seen_clients = HashSet::new();
	let mut clients = Vec::new();
	for entry in raw.split(',').map(str::trim).filter(|e| !e.is_empty()) {
		let (client_id, token) = entry.split_once('=').ok_or(invalid)?;
		let client_id = ClientId::parse(client_id.trim()).map_err(|_| invalid)?;
		let token = token.trim();
		if token.is_empty()
			|| token.chars().any(|c| c.is_whitespace() || c.is_control())
			|| !seen_tokens.insert(token.to_owned())
			|| !seen_clients.insert(client_id.as_str().to_owned())
		{
			return Err(invalid);
		}
		clients.push((token.to_owned(), client_id));
	}
	if clients.is_empty() {
		return Err(invalid);
	}
	Ok(clients)
}

fn interval(
	get: &impl Fn(&str) -> Option<String>,
	name: &'static str,
	default: Duration,
) -> Result<Duration, AuditConfigError> {
	let Some(raw) = get(name) else {
		return Ok(default);
	};
	raw.trim()
		.parse::<u64>()
		.ok()
		.filter(|secs| {
			(1..=MAX_INTERVAL_SECS).contains(secs) && raw.trim().bytes().all(|b| b.is_ascii_digit())
		})
		.map(Duration::from_secs)
		.ok_or(AuditConfigError::IntervalInvalid(name))
}

#[cfg(test)]
mod tests {
	use std::collections::HashMap;

	use super::*;

	fn config(vars: &[(&str, &str)]) -> Result<AuditConfig, AuditConfigError> {
		let map: HashMap<String, String> = vars
			.iter()
			.map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
			.collect();
		AuditConfig::from_lookup(|name| map.get(name).cloned())
	}

	// Decisión 6 / FR-018: sin variables no hay webhook, ni clientes, y los
	// intervalos son los de omisión
	#[test]
	fn an_empty_environment_means_no_webhook_no_clients_and_default_intervals() {
		let config = config(&[]).unwrap();
		assert!(config.webhook.is_none());
		assert!(config.ssf_clients.is_empty());
		assert_eq!(config.intervals, BackgroundIntervals::default());
		// una variable vacía cuenta como ausente
		let blank = self::config(&[(WEBHOOK_URL_VAR, ""), (SSF_CLIENTS_VAR, "  ")]).unwrap();
		assert!(blank.webhook.is_none() && blank.ssf_clients.is_empty());
	}

	// Decisión 6: URL https y secreto, ambos o ninguno
	#[test]
	fn the_webhook_needs_an_https_url_and_a_secret_together() {
		let ok = config(&[
			(WEBHOOK_URL_VAR, "https://hooks.example.com/alertas"),
			(WEBHOOK_SECRET_VAR, "secreto-hmac"),
		])
		.unwrap();
		assert!(ok.webhook.is_some());
		assert_eq!(
			config(&[(WEBHOOK_URL_VAR, "https://hooks.example.com/a")]).unwrap_err(),
			AuditConfigError::WebhookIncomplete
		);
		assert_eq!(
			config(&[(WEBHOOK_SECRET_VAR, "x")]).unwrap_err(),
			AuditConfigError::WebhookIncomplete
		);
		for bad in [
			"http://hooks.example.com/a",
			"ftp://hooks.example.com/a",
			"no es una url",
			"https://",
		] {
			assert_eq!(
				config(&[(WEBHOOK_URL_VAR, bad), (WEBHOOK_SECRET_VAR, "x")]).unwrap_err(),
				AuditConfigError::WebhookUrlInvalid,
				"{bad:?}"
			);
		}
	}

	// NFR-005: ni el error ni el Debug revelan la URL, el secreto ni los tokens
	#[test]
	fn neither_errors_nor_debug_reveal_values() {
		let error = config(&[
			(
				WEBHOOK_URL_VAR,
				"http://usuario:clave-url@hooks.example.com/a",
			),
			(WEBHOOK_SECRET_VAR, "secreto-hmac-xyz"),
		])
		.unwrap_err();
		let text = format!("{error} {error:?}");
		assert!(!text.contains("clave-url") && !text.contains("secreto-hmac-xyz"));
		let ok = config(&[
			(WEBHOOK_URL_VAR, "https://hooks.example.com/privado"),
			(WEBHOOK_SECRET_VAR, "secreto-hmac-xyz"),
			(SSF_CLIENTS_VAR, "app-fletes=token-secreto-abc"),
		])
		.unwrap();
		let debug = format!("{ok:?}");
		for secret in ["privado", "secreto-hmac-xyz", "token-secreto-abc"] {
			assert!(!debug.contains(secret), "{secret}");
		}
		let bad = config(&[(SSF_CLIENTS_VAR, "app-fletes=")]).unwrap_err();
		assert!(!format!("{bad}").contains("app-fletes"));
	}

	// Decisión 14: tabla de clientes `client_id=token`
	#[test]
	fn ssf_clients_parse_as_client_equals_token_pairs() {
		let ok = config(&[(SSF_CLIENTS_VAR, " app-fletes=tok-1 , app-pagos=tok=2 ")]).unwrap();
		let pairs: Vec<(&str, &str)> = ok
			.ssf_clients
			.iter()
			.map(|(token, client)| (client.as_str(), token.as_str()))
			.collect();
		assert_eq!(pairs, [("app-fletes", "tok-1"), ("app-pagos", "tok=2")]);
		for bad in [
			"app-fletes",
			"=tok",
			"app-fletes=",
			"app-fletes=a b",
			"app-fletes=t1,app-pagos=t1",
			"app-fletes=t1,app-fletes=t2",
			",",
		] {
			assert_eq!(
				config(&[(SSF_CLIENTS_VAR, bad)]).unwrap_err(),
				AuditConfigError::SsfClientsInvalid,
				"{bad:?}"
			);
		}
	}

	#[test]
	fn intervals_are_positive_whole_seconds_up_to_a_day() {
		let ok = config(&[
			(DELIVERY_INTERVAL_VAR, "2"),
			(BLOCK_EXPIRY_INTERVAL_VAR, "15"),
			(MAINTENANCE_INTERVAL_VAR, "86400"),
		])
		.unwrap();
		assert_eq!(ok.intervals.delivery, Duration::from_secs(2));
		assert_eq!(ok.intervals.block_expiry, Duration::from_secs(15));
		assert_eq!(ok.intervals.maintenance, Duration::from_secs(86_400));
		for (name, bad) in [
			(DELIVERY_INTERVAL_VAR, "0"),
			(DELIVERY_INTERVAL_VAR, "-1"),
			(BLOCK_EXPIRY_INTERVAL_VAR, "1.5"),
			(MAINTENANCE_INTERVAL_VAR, "86401"),
			(MAINTENANCE_INTERVAL_VAR, "+5"),
			(DELIVERY_INTERVAL_VAR, "rápido"),
		] {
			assert_eq!(
				config(&[(name, bad)]).unwrap_err(),
				AuditConfigError::IntervalInvalid(name),
				"{name}={bad}"
			);
		}
	}
}
