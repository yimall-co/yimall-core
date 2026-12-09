//! Envío HTTP firmado de las alertas al webhook del operador (US-007,
//! FR-018 a FR-021, FR-076).

use std::fmt;
use std::time::Duration;

use async_trait::async_trait;
use hmac::{Hmac, KeyInit, Mac};
use sha2::Sha256;
use ureq::Agent;
use ureq::config::Config;

use crate::audit_and_security::application::ports::{WebhookSendError, WebhookSender};
use crate::audit_and_security::domain::WEBHOOK_TIMEOUT_SECS;
use crate::shared_kernel::Timestamp;

type HmacSha256 = Hmac<Sha256>;

/// URL y secreto HMAC configurados por el operador (decisión 6). Ninguno
/// aparece en `Debug`.
#[derive(Clone)]
pub struct WebhookConfig {
	url: String,
	secret: Vec<u8>,
}

/// La configuración no es utilizable (sin detalle del valor).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InvalidWebhookConfig;

impl fmt::Display for InvalidWebhookConfig {
	fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
		f.write_str("la URL o el secreto del webhook no son válidos")
	}
}

impl std::error::Error for InvalidWebhookConfig {}

impl WebhookConfig {
	/// La URL debe ser `http` o `https` y el secreto no puede ser vacío.
	pub fn new(url: &str, secret: &str) -> Result<Self, InvalidWebhookConfig> {
		let parsed = url::Url::parse(url.trim()).map_err(|_| InvalidWebhookConfig)?;
		if !matches!(parsed.scheme(), "http" | "https") || parsed.host_str().is_none() {
			return Err(InvalidWebhookConfig);
		}
		if secret.is_empty() {
			return Err(InvalidWebhookConfig);
		}
		Ok(Self {
			url: parsed.to_string(),
			secret: secret.as_bytes().to_vec(),
		})
	}
}

impl fmt::Debug for WebhookConfig {
	fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
		f.debug_struct("WebhookConfig")
			.field("url", &"<redacted>")
			.field("secret", &"<redacted>")
			.finish()
	}
}

/// `X-Yimall-Signature`: HMAC-SHA256 en hexadecimal de `<timestamp>.<cuerpo>`
/// (FR-019).
pub fn sign(secret: &[u8], timestamp: Timestamp, body: &str) -> String {
	// HMAC acepta claves de cualquier longitud: `new_from_slice` no falla.
	let mut mac = HmacSha256::new_from_slice(secret).expect("HMAC acepta cualquier longitud");
	mac.update(timestamp.epoch_secs().to_string().as_bytes());
	mac.update(b".");
	mac.update(body.as_bytes());
	let tag = mac.finalize().into_bytes();
	let mut hex = String::with_capacity(tag.len() * 2);
	for byte in tag {
		hex.push_str(&format!("{byte:02x}"));
	}
	hex
}

/// [`WebhookSender`] sobre `ureq` (bloqueante, en `spawn_blocking`). Sin
/// redirecciones; solo un 2xx confirma (BR-021); 10 s por intento (FR-076).
#[derive(Debug, Clone)]
pub struct HttpWebhookSender {
	agent: Agent,
	config: WebhookConfig,
}

impl HttpWebhookSender {
	pub fn new(config: WebhookConfig) -> Self {
		Self::with_timeout(config, Duration::from_secs(WEBHOOK_TIMEOUT_SECS))
	}

	/// Plazo propio (pruebas).
	pub fn with_timeout(config: WebhookConfig, timeout: Duration) -> Self {
		let agent_config = Config::builder()
			.max_redirects(0)
			.http_status_as_error(false)
			.proxy(None)
			.timeout_global(Some(timeout))
			.build();
		Self {
			agent: Agent::new_with_config(agent_config),
			config,
		}
	}
}

#[async_trait]
impl WebhookSender for HttpWebhookSender {
	async fn send(&self, body: &str, timestamp: Timestamp) -> Result<(), WebhookSendError> {
		let agent = self.agent.clone();
		let url = self.config.url.clone();
		let signature = sign(&self.config.secret, timestamp, body);
		let stamp = timestamp.epoch_secs().to_string();
		let body = body.to_owned();
		tokio::task::spawn_blocking(move || {
			agent
				.post(&url)
				.header("Content-Type", "application/json")
				.header("X-Yimall-Timestamp", &stamp)
				.header("X-Yimall-Signature", &signature)
				.send(body.as_bytes())
		})
		.await
		.map_err(|_| WebhookSendError::Unreachable)?
		.map_err(|error| match error {
			ureq::Error::Timeout(_) => WebhookSendError::TimedOut,
			_ => WebhookSendError::Unreachable,
		})
		.and_then(|response| {
			if response.status().is_success() {
				Ok(())
			} else {
				Err(WebhookSendError::Rejected)
			}
		})
	}
}
