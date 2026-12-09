//! Puerto de escritura del agregado `InitialAccessToken` (vive en el dominio).

use super::{InitialAccessToken, InitialAccessTokenId};
use crate::client_registry::domain::client::TokenHash;
use crate::shared_kernel::DomainError;
use async_trait::async_trait;

/// Persistencia del agregado `InitialAccessToken`. Habla solo con tipos de
/// dominio.
///
/// Igual que `ClientRepository`, las escrituras toman `&mut self` porque la
/// aplicación las invoca dentro de una transacción (`UnitOfWork`, D-1) que
/// serializa el acceso: así el consumo de un token es de un solo ganador
/// aunque haya solicitudes concurrentes (FR-009, FR-010).
///
/// El repositorio guarda el **estado** del token, no sus eventos pendientes.
#[async_trait]
pub trait InitialAccessTokenRepository: Send + Sync {
	/// El token con ese id, o `None` si no existe.
	async fn get(
		&self,
		id: &InitialAccessTokenId,
	) -> Result<Option<InitialAccessToken>, DomainError>;

	/// El token cuyo hash coincide, o `None`. Es el camino de un registro
	/// con token: quien presenta el valor lo hashea con `SecretHasher`.
	async fn find_by_hash(
		&self,
		hash: &TokenHash,
	) -> Result<Option<InitialAccessToken>, DomainError>;

	/// Guarda un token nuevo. `DomainError::Conflict` si el id (o el hash)
	/// ya existe.
	async fn insert(&mut self, token: &InitialAccessToken) -> Result<(), DomainError>;

	/// Reemplaza el estado de un token existente. `DomainError::NotFound`
	/// si no existe; para crear usa `insert`.
	async fn save(&mut self, token: &InitialAccessToken) -> Result<(), DomainError>;
}

#[cfg(test)]
mod tests {
	use std::collections::HashMap;

	use super::*;
	use crate::client_registry::domain::client::TokenHash;
	use crate::client_registry::domain::client::test_support::{token_hash, ts};
	use crate::client_registry::domain::initial_access_token::{
		InitialAccessToken, InitialAccessTokenId,
	};
	use crate::shared_kernel::DomainError;

	/// Doble mínimo que cumple el contrato documentado del puerto.
	#[derive(Default)]
	struct FakeRepository {
		tokens: HashMap<String, InitialAccessToken>,
	}

	#[async_trait]
	impl InitialAccessTokenRepository for FakeRepository {
		async fn get(
			&self,
			id: &InitialAccessTokenId,
		) -> Result<Option<InitialAccessToken>, DomainError> {
			Ok(self.tokens.get(id.as_str()).cloned())
		}

		async fn find_by_hash(
			&self,
			hash: &TokenHash,
		) -> Result<Option<InitialAccessToken>, DomainError> {
			Ok(self
				.tokens
				.values()
				.find(|t| t.token_hash() == hash)
				.cloned())
		}

		async fn insert(&mut self, token: &InitialAccessToken) -> Result<(), DomainError> {
			if self.tokens.contains_key(token.id().as_str()) {
				return Err(DomainError::conflict("id ya existe"));
			}
			self.tokens
				.insert(token.id().as_str().to_owned(), token.clone());
			Ok(())
		}

		async fn save(&mut self, token: &InitialAccessToken) -> Result<(), DomainError> {
			match self.tokens.get_mut(token.id().as_str()) {
				Some(slot) => {
					*slot = token.clone();
					Ok(())
				}
				None => Err(DomainError::not_found("token inexistente")),
			}
		}
	}

	fn token() -> InitialAccessToken {
		InitialAccessToken::issue(
			InitialAccessTokenId::parse("iat-0042").unwrap(),
			token_hash(9),
			ts(1000),
		)
	}

	fn assert_object_safe_and_thread_safe(_: &dyn InitialAccessTokenRepository) {}

	#[tokio::test]
	async fn the_port_is_object_safe_and_usable_behind_a_trait_object() {
		let mut repository = FakeRepository::default();
		assert_object_safe_and_thread_safe(&repository);
		let boxed: &mut dyn InitialAccessTokenRepository = &mut repository;
		let token = token();
		boxed.insert(&token).await.unwrap();
		assert!(boxed.get(token.id()).await.unwrap().is_some());
		assert!(boxed.find_by_hash(&token_hash(9)).await.unwrap().is_some());
		assert!(boxed.find_by_hash(&token_hash(8)).await.unwrap().is_none());
	}

	#[tokio::test]
	async fn insert_conflicts_when_the_id_already_exists() {
		let mut repository = FakeRepository::default();
		repository.insert(&token()).await.unwrap();
		assert!(matches!(
			repository.insert(&token()).await,
			Err(DomainError::Conflict { .. })
		));
	}

	#[tokio::test]
	async fn save_of_an_unknown_token_is_not_found() {
		let mut repository = FakeRepository::default();
		assert!(matches!(
			repository.save(&token()).await,
			Err(DomainError::NotFound { .. })
		));
	}
}
