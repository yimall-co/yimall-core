//! Puerto de escritura del agregado `Client` (vive en el dominio).

use super::{Client, ClientId};
use crate::shared_kernel::DomainError;

/// Persistencia del agregado `Client`. Habla solo con tipos de dominio.
///
/// Las operaciones de escritura toman `&mut self` porque la capa de
/// aplicación las invoca dentro de una transacción (`UnitOfWork`, D-1) que
/// entrega el repositorio ligado a ese alcance; la lectura toma `&self`.
///
/// El repositorio guarda el **estado** del cliente, no sus eventos
/// pendientes: la aplicación los extrae con `Client::pull_events` y los
/// publica tras confirmar la transacción.
pub trait ClientRepository: Send + Sync {
	/// El cliente con ese `client_id`, o `None` si no existe. Decidir qué
	/// hacer con la ausencia (`NotFound`, `Unauthenticated`…) es de la
	/// aplicación.
	fn get(&self, id: &ClientId) -> Result<Option<Client>, DomainError>;

	/// Guarda un cliente nuevo. `DomainError::Conflict` si el `client_id` ya
	/// existe, también si ese cliente está revocado: un `client_id` nunca se
	/// reutiliza y los revocados se conservan (BR-010).
	fn insert(&mut self, client: &Client) -> Result<(), DomainError>;

	/// Reemplaza el estado de un cliente existente. `DomainError::NotFound`
	/// si no existe; para crear usa `insert`.
	fn save(&mut self, client: &Client) -> Result<(), DomainError>;
}

#[cfg(test)]
mod tests {
	use std::collections::HashMap;

	use super::*;
	use crate::client_registry::domain::client::test_support::{secret_client, ts};
	use crate::client_registry::domain::client::{Actor, Client, ClientId};

	/// Doble mínimo que cumple el contrato documentado del puerto.
	#[derive(Default)]
	struct FakeRepository {
		clients: HashMap<String, Client>,
	}

	impl ClientRepository for FakeRepository {
		fn get(&self, id: &ClientId) -> Result<Option<Client>, DomainError> {
			Ok(self.clients.get(id.as_str()).cloned())
		}

		fn insert(&mut self, client: &Client) -> Result<(), DomainError> {
			if self.clients.contains_key(client.id().as_str()) {
				return Err(DomainError::conflict("client_id ya existe"));
			}
			self.clients
				.insert(client.id().as_str().to_owned(), client.clone());
			Ok(())
		}

		fn save(&mut self, client: &Client) -> Result<(), DomainError> {
			match self.clients.get_mut(client.id().as_str()) {
				Some(slot) => {
					*slot = client.clone();
					Ok(())
				}
				None => Err(DomainError::not_found("cliente inexistente")),
			}
		}
	}

	fn assert_object_safe_and_thread_safe(_: &dyn ClientRepository) {}

	#[test]
	fn the_port_is_object_safe_and_usable_behind_a_trait_object() {
		let mut repository = FakeRepository::default();
		assert_object_safe_and_thread_safe(&repository);
		let boxed: &mut dyn ClientRepository = &mut repository;
		let client = secret_client();
		boxed.insert(&client).unwrap();
		assert!(boxed.get(client.id()).unwrap().is_some());
	}

	// BR-010: un client_id nunca se reutiliza, ni siquiera revocado
	#[test]
	fn br010_insert_conflicts_when_the_client_id_already_exists() {
		let mut repository = FakeRepository::default();
		let mut client = secret_client();
		repository.insert(&client).unwrap();
		assert!(matches!(
			repository.insert(&client),
			Err(DomainError::Conflict { .. })
		));

		client.revoke(ts(2000), Actor::Administrator).unwrap();
		repository.save(&client).unwrap();
		assert!(matches!(
			repository.insert(&client),
			Err(DomainError::Conflict { .. })
		));
		let stored = repository.get(client.id()).unwrap().expect("se conserva");
		assert!(stored.status().is_terminal());
	}

	#[test]
	fn get_returns_none_for_an_unknown_client() {
		let repository = FakeRepository::default();
		assert!(repository.get(secret_client().id()).unwrap().is_none());
	}

	#[test]
	fn save_of_an_unknown_client_is_not_found() {
		let mut repository = FakeRepository::default();
		assert!(matches!(
			repository.save(&secret_client()),
			Err(DomainError::NotFound { .. })
		));
	}
}
