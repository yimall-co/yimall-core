//! Puerto `DiscoveryContributor`: cada contexto aporta los campos que le
//! pertenecen a los documentos de descubrimiento (FR-029, FR-041; decisión
//! 10). El gestor de claves compone; no es dueño de esos campos.

use async_trait::async_trait;
use serde_json::{Map, Value};

/// Contexto del Identity Provider que aporta campos.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum DiscoveryContext {
	Authorization,
	ClientRegistry,
	AuditAndSecurity,
}

impl DiscoveryContext {
	pub fn as_str(&self) -> &'static str {
		match self {
			Self::Authorization => "authorization",
			Self::ClientRegistry => "client-registry",
			Self::AuditAndSecurity => "audit-and-security",
		}
	}
}

/// Documento que se compone.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum DiscoveryDocument {
	/// `/.well-known/openid-configuration`.
	OpenIdConfiguration,
	/// `/.well-known/ssf-configuration`.
	SsfConfiguration,
}

/// Aporta los campos de un contexto. `None` significa que no los entrega en
/// este momento (FR-038, FR-041): el compositor usa los últimos que entregó.
#[async_trait]
pub trait DiscoveryContributor: Send + Sync {
	fn context(&self) -> DiscoveryContext;

	async fn contribute(&self, document: DiscoveryDocument) -> Option<Map<String, Value>>;
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn the_port_is_object_safe_and_thread_safe() {
		fn assert_send_sync<T: Send + Sync + ?Sized>() {}
		assert_send_sync::<dyn DiscoveryContributor>();
	}

	#[test]
	fn contexts_have_stable_names() {
		assert_eq!(DiscoveryContext::ClientRegistry.as_str(), "client-registry");
		assert_eq!(DiscoveryContext::Authorization.as_str(), "authorization");
		assert_eq!(
			DiscoveryContext::AuditAndSecurity.as_str(),
			"audit-and-security"
		);
	}
}
