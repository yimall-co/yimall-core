//! Puerto de lectura de clientes y auditoría.

use super::{AuditEventView, ClientDetail, ClientSummary};
use crate::client_registry::domain::ClientId;
use crate::shared_kernel::DomainError;
use async_trait::async_trait;

/// Consultas de la API de administración. Devuelve DTOs, nunca agregados, y
/// jamás el `client_secret` (NFR-002).
///
/// Lee el estado confirmado: no ve lo escrito por una transacción abierta.
#[async_trait]
pub trait ClientQueries: Send + Sync {
	/// Resumen de todos los clientes (FR-073), también los revocados
	/// (BR-010).
	async fn list_clients(&self) -> Result<Vec<ClientSummary>, DomainError>;

	/// Detalle de un cliente, o `None` si no existe (FR-074).
	async fn get_client(&self, id: &ClientId) -> Result<Option<ClientDetail>, DomainError>;

	/// Todos los eventos de auditoría ordenados por instante, sin filtros ni
	/// paginación (FR-091, D-17).
	async fn list_audit_events(&self) -> Result<Vec<AuditEventView>, DomainError>;
}

#[cfg(test)]
mod tests {
	use super::*;
	use crate::client_registry::domain::client::test_support::secret_client;

	struct Fake;

	#[async_trait]
	impl ClientQueries for Fake {
		async fn list_clients(&self) -> Result<Vec<ClientSummary>, DomainError> {
			Ok(vec![ClientSummary::from_client(&secret_client())])
		}

		async fn get_client(&self, id: &ClientId) -> Result<Option<ClientDetail>, DomainError> {
			let client = secret_client();
			Ok((client.id() == id).then(|| ClientDetail::from_client(&client)))
		}

		async fn list_audit_events(&self) -> Result<Vec<AuditEventView>, DomainError> {
			Ok(Vec::new())
		}
	}

	// FR-073 / FR-074 / FR-091: el puerto de lectura devuelve DTOs, no agregados
	#[tokio::test]
	async fn the_port_returns_dtos_and_is_object_safe_and_thread_safe() {
		fn assert_send_sync<T: Send + Sync + ?Sized>(_: &T) {}
		let queries: &dyn ClientQueries = &Fake;
		assert_send_sync(queries);
		assert_eq!(queries.list_clients().await.unwrap().len(), 1);
		assert!(
			queries
				.get_client(secret_client().id())
				.await
				.unwrap()
				.is_some()
		);
		assert!(queries.list_audit_events().await.unwrap().is_empty());
	}
}
