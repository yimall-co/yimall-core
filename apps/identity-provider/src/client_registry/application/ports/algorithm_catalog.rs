//! Puerto ACL del catálogo de algoritmos (FR-030 de `key-management`).
//!
//! Anti-Corruption Layer: `client-registry` define el puerto con tipos
//! propios (`AlgorithmCatalog` del dominio) y el adaptador traduce lo que
//! responde `key-management`. Esta es la **única** fuente de los algoritmos
//! admitidos: sustituye a la política que `client-registry` tenía en el
//! código.

use crate::client_registry::domain::AlgorithmCatalog;

/// Consulta el catálogo de algoritmos que admite el Identity Provider.
pub trait AlgorithmCatalogPort: Send + Sync {
	fn catalog(&self) -> AlgorithmCatalog;
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn the_port_is_object_safe_and_thread_safe() {
		fn assert_send_sync<T: Send + Sync + ?Sized>() {}
		assert_send_sync::<dyn AlgorithmCatalogPort>();
	}
}
