//! Metadatos del transmisor SSF (US-011, FR-036, decisión 7).

use crate::audit_and_security::domain::{POLL_URN, PUSH_URN};

/// Camino de gestión del stream.
pub const STREAM_PATH: &str = "/ssf/stream";
/// Camino del estado.
pub const STATUS_PATH: &str = "/ssf/status";
/// Camino de la verificación.
pub const VERIFY_PATH: &str = "/ssf/verify";
/// Camino del poll (lo sirve T-06).
pub const POLL_PATH: &str = "/ssf/poll";

/// Lo que este contexto aporta a `/.well-known/ssf-configuration` y a la
/// configuración de cada stream. `issuer` y `jwks_uri` vienen de la
/// configuración (decisión 7); los endpoints se derivan del `issuer` salvo
/// que se den explícitos.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TransmitterMetadata {
	pub issuer: String,
	pub jwks_uri: String,
	pub configuration_endpoint: String,
	pub status_endpoint: String,
	pub verification_endpoint: String,
	/// Endpoint de poll que se anuncia al cliente con entrega poll.
	pub poll_endpoint: String,
}

impl TransmitterMetadata {
	/// Deriva los endpoints del `issuer` (sin barra final) más
	/// `/ssf/stream`, `/ssf/status`, `/ssf/verify` y `/ssf/poll`.
	pub fn from_issuer(issuer: impl Into<String>, jwks_uri: impl Into<String>) -> Self {
		let issuer = issuer.into();
		let base = issuer.trim_end_matches('/').to_owned();
		Self {
			configuration_endpoint: format!("{base}{STREAM_PATH}"),
			status_endpoint: format!("{base}{STATUS_PATH}"),
			verification_endpoint: format!("{base}{VERIFY_PATH}"),
			poll_endpoint: format!("{base}{POLL_PATH}"),
			issuer,
			jwks_uri: jwks_uri.into(),
		}
	}

	/// Valores de `delivery_methods_supported`: push (RFC 8935) y poll
	/// (RFC 8936).
	pub fn delivery_methods_supported() -> [&'static str; 2] {
		[PUSH_URN, POLL_URN]
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn endpoints_derive_from_the_issuer_without_a_double_slash() {
		for issuer in ["https://idp.yimall.co", "https://idp.yimall.co/"] {
			let metadata = TransmitterMetadata::from_issuer(issuer, "https://idp.yimall.co/jwks");
			assert_eq!(
				metadata.configuration_endpoint,
				"https://idp.yimall.co/ssf/stream"
			);
			assert_eq!(metadata.status_endpoint, "https://idp.yimall.co/ssf/status");
			assert_eq!(
				metadata.verification_endpoint,
				"https://idp.yimall.co/ssf/verify"
			);
			assert_eq!(metadata.poll_endpoint, "https://idp.yimall.co/ssf/poll");
			assert_eq!(metadata.issuer, issuer);
		}
	}

	#[test]
	fn both_delivery_methods_are_supported() {
		assert_eq!(
			TransmitterMetadata::delivery_methods_supported(),
			["urn:ietf:rfc:8935", "urn:ietf:rfc:8936"]
		);
	}
}
