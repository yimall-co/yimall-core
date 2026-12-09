//! Aporte de `client-registry` al documento de descubrimiento (FR-029).

use async_trait::async_trait;
use serde_json::{Map, Value};

use crate::key_management::application::ports::{
	DiscoveryContext, DiscoveryContributor, DiscoveryDocument,
};

/// Aporta `registration_endpoint` al documento de OpenID Connect. Para el
/// documento de SSF no aporta nada.
pub struct ClientRegistryDiscoveryContributor {
	registration_endpoint: String,
}

impl ClientRegistryDiscoveryContributor {
	pub fn new(registration_endpoint: impl Into<String>) -> Self {
		Self {
			registration_endpoint: registration_endpoint.into(),
		}
	}
}

#[async_trait]
impl DiscoveryContributor for ClientRegistryDiscoveryContributor {
	fn context(&self) -> DiscoveryContext {
		DiscoveryContext::ClientRegistry
	}

	async fn contribute(&self, document: DiscoveryDocument) -> Option<Map<String, Value>> {
		match document {
			DiscoveryDocument::OpenIdConfiguration => Some(Map::from_iter([(
				"registration_endpoint".to_owned(),
				Value::from(self.registration_endpoint.clone()),
			)])),
			DiscoveryDocument::SsfConfiguration => None,
		}
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	// FR-029: client-registry aporta su registration_endpoint
	#[tokio::test]
	async fn fr029_contributes_the_registration_endpoint_to_the_openid_document() {
		let contributor = ClientRegistryDiscoveryContributor::new("https://idp.yimall.co/register");
		assert_eq!(contributor.context(), DiscoveryContext::ClientRegistry);
		let fields = contributor
			.contribute(DiscoveryDocument::OpenIdConfiguration)
			.await
			.expect("aporta");
		assert_eq!(
			fields["registration_endpoint"],
			"https://idp.yimall.co/register"
		);
		assert_eq!(fields.len(), 1);
	}

	// FR-041: no es dueño de campos del documento SSF
	#[tokio::test]
	async fn it_contributes_nothing_to_the_ssf_document() {
		let contributor = ClientRegistryDiscoveryContributor::new("https://idp.yimall.co/register");
		assert!(
			contributor
				.contribute(DiscoveryDocument::SsfConfiguration)
				.await
				.is_none()
		);
	}
}
