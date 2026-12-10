//! Aporte de `audit-and-security` a `key-management`: los metadatos del
//! transmisor SSF para `/.well-known/ssf-configuration` (US-011, FR-036,
//! decisión 7).
//!
//! Solo se **expone** la implementación del puerto `DiscoveryContributor` de
//! `key-management`; cablearla en `app.rs` es T-07. También vive aquí el
//! firmante de SETs ([`KeyManagementSetSigner`], FR-049), que usa el caso de
//! uso `SignPayload` de `key-management`.

use async_trait::async_trait;
use serde_json::{Map, Value, json};

mod set_signer;

pub use set_signer::KeyManagementSetSigner;

use crate::audit_and_security::application::TransmitterMetadata;
use crate::key_management::application::ports::{
	DiscoveryContext, DiscoveryContributor, DiscoveryDocument,
};

/// Aporta los campos SSF de este contexto. Para el documento de OpenID
/// Connect no aporta nada.
///
/// No anuncia endpoints para añadir ni quitar sujetos (BR-013): los sujetos
/// son implícitos.
pub struct AuditDiscoveryContributor {
	metadata: TransmitterMetadata,
}

impl AuditDiscoveryContributor {
	pub fn new(metadata: TransmitterMetadata) -> Self {
		Self { metadata }
	}
}

#[async_trait]
impl DiscoveryContributor for AuditDiscoveryContributor {
	fn context(&self) -> DiscoveryContext {
		DiscoveryContext::AuditAndSecurity
	}

	async fn contribute(&self, document: DiscoveryDocument) -> Option<Map<String, Value>> {
		match document {
			DiscoveryDocument::OpenIdConfiguration => None,
			DiscoveryDocument::SsfConfiguration => {
				let metadata = &self.metadata;
				let Value::Object(fields) = json!({
					"issuer": metadata.issuer,
					"jwks_uri": metadata.jwks_uri,
					"delivery_methods_supported": TransmitterMetadata::delivery_methods_supported(),
					"configuration_endpoint": metadata.configuration_endpoint,
					"status_endpoint": metadata.status_endpoint,
					"verification_endpoint": metadata.verification_endpoint,
				}) else {
					return None;
				};
				Some(fields)
			}
		}
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	fn contributor() -> AuditDiscoveryContributor {
		AuditDiscoveryContributor::new(TransmitterMetadata::from_issuer(
			"https://idp.yimall.co",
			"https://idp.yimall.co/jwks.json",
		))
	}

	// FR-036: los seis campos del transmisor
	#[tokio::test]
	async fn fr036_contributes_the_transmitter_metadata_to_the_ssf_document() {
		let c = contributor();
		assert_eq!(c.context(), DiscoveryContext::AuditAndSecurity);
		let fields = c
			.contribute(DiscoveryDocument::SsfConfiguration)
			.await
			.expect("aporta");
		assert_eq!(fields["issuer"], "https://idp.yimall.co");
		assert_eq!(fields["jwks_uri"], "https://idp.yimall.co/jwks.json");
		assert_eq!(
			fields["delivery_methods_supported"],
			json!(["urn:ietf:rfc:8935", "urn:ietf:rfc:8936"])
		);
		assert_eq!(
			fields["configuration_endpoint"],
			"https://idp.yimall.co/ssf/stream"
		);
		assert_eq!(
			fields["status_endpoint"],
			"https://idp.yimall.co/ssf/status"
		);
		assert_eq!(
			fields["verification_endpoint"],
			"https://idp.yimall.co/ssf/verify"
		);
		assert_eq!(fields.len(), 6);
	}

	// BR-013: no se anuncian endpoints de sujetos
	#[tokio::test]
	async fn br013_advertises_no_subject_endpoints() {
		let fields = contributor()
			.contribute(DiscoveryDocument::SsfConfiguration)
			.await
			.unwrap();
		assert!(fields.keys().all(|key| !key.contains("subject")
			&& !key.contains("add")
			&& !key.contains("remove")));
	}

	#[tokio::test]
	async fn it_contributes_nothing_to_the_openid_document() {
		assert!(
			contributor()
				.contribute(DiscoveryDocument::OpenIdConfiguration)
				.await
				.is_none()
		);
	}
}
