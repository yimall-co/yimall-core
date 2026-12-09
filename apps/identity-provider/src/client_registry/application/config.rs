//! Configuración inyectada en los casos de uso del registro.

use super::ports::AlgorithmCatalogPort;
use crate::client_registry::domain::{
	AlgorithmPolicy, ClientId, RegistrationRateLimit, ScopeCatalog,
};

/// Configuración de despliegue que necesitan los casos de uso (BR-017):
/// el catálogo de scopes, la política de algoritmos (D-3, D-4, D-5) y el
/// límite de registros por IP (BR-005).
#[derive(Debug, Clone)]
pub struct RegistryConfig {
	/// URL base del endpoint de registro; la `registration_client_uri` de cada
	/// cliente es `{registration_endpoint}/{client_id}` (FR-002).
	pub registration_endpoint: String,
	pub scope_catalog: ScopeCatalog,
	pub algorithm_policy: AlgorithmPolicy,
	pub rate_limit: RegistrationRateLimit,
}

impl RegistryConfig {
	/// Configuración del MVP: catálogo y política por defecto y 5 registros
	/// por hora por IP.
	pub fn new(registration_endpoint: impl Into<String>) -> Self {
		Self {
			registration_endpoint: registration_endpoint.into(),
			scope_catalog: ScopeCatalog::default_mvp(),
			algorithm_policy: AlgorithmPolicy::default_mvp(),
			rate_limit: RegistrationRateLimit::default(),
		}
	}

	pub fn with_scope_catalog(mut self, scope_catalog: ScopeCatalog) -> Self {
		self.scope_catalog = scope_catalog;
		self
	}

	/// La política de algoritmos sale del catálogo de `key-management` por el
	/// puerto ACL (FR-030): es la fuente única de los algoritmos admitidos.
	pub fn with_algorithm_catalog(mut self, catalog: &dyn AlgorithmCatalogPort) -> Self {
		self.algorithm_policy = AlgorithmPolicy::from_catalog(&catalog.catalog());
		self
	}

	pub fn with_algorithm_policy(mut self, algorithm_policy: AlgorithmPolicy) -> Self {
		self.algorithm_policy = algorithm_policy;
		self
	}

	pub fn with_rate_limit(mut self, rate_limit: RegistrationRateLimit) -> Self {
		self.rate_limit = rate_limit;
		self
	}

	/// `registration_client_uri` del cliente (FR-002).
	pub fn registration_client_uri(&self, client_id: &ClientId) -> String {
		format!(
			"{}/{}",
			self.registration_endpoint.trim_end_matches('/'),
			client_id
		)
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	// FR-002: la URI de gestión se compone con el endpoint y el client_id
	#[test]
	fn fr002_the_client_uri_is_the_endpoint_plus_the_client_id() {
		let id = ClientId::parse(&"a".repeat(32)).unwrap();
		for endpoint in [
			"https://idp.yimall.co/register",
			"https://idp.yimall.co/register/",
		] {
			let config = RegistryConfig::new(endpoint);
			assert_eq!(
				config.registration_client_uri(&id),
				format!("https://idp.yimall.co/register/{id}")
			);
		}
	}

	// BR-005: el límite por defecto es 5 por hora
	#[test]
	fn br005_the_default_limit_is_five_per_hour() {
		let config = RegistryConfig::new("https://idp.yimall.co/register");
		assert_eq!(config.rate_limit.max(), 5);
		assert_eq!(config.rate_limit.window_secs(), 3600);
	}
}
