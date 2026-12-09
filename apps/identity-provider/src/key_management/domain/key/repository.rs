//! Puerto de escritura del agregado `Key` (vive en el dominio).

use async_trait::async_trait;

use super::Key;
use crate::key_management::domain::{Algorithm, Kid};
use crate::shared_kernel::DomainError;

/// Persistencia del agregado `Key`. Habla solo con tipos de dominio.
///
/// Se usa dentro de una transacción (`UnitOfWork`): las lecturas (`get`,
/// `find_*`) son para decidir y mutar, así que el adaptador PostgreSQL las
/// toma con `SELECT … FOR UPDATE` (ADR-002). Las lecturas sin mutación van
/// por `KeyQueries`, sin bloqueo.
///
/// Guarda el **estado** de la clave, no sus eventos pendientes. Los
/// adaptadores hacen cumplir, además de los agregados, las restricciones que
/// cruzan claves (NFR-007): `kid` único, una activa y a lo sumo una
/// siguiente por algoritmo.
#[async_trait]
pub trait KeyRepository: Send + Sync {
	/// La clave con ese `kid`, o `None`.
	async fn get(&self, kid: &Kid) -> Result<Option<Key>, DomainError>;

	/// La clave activa del algoritmo, o `None`.
	async fn find_active(&self, algorithm: Algorithm) -> Result<Option<Key>, DomainError>;

	/// La clave siguiente del algoritmo, o `None`.
	async fn find_next(&self, algorithm: Algorithm) -> Result<Option<Key>, DomainError>;

	/// Guarda una clave nueva. `DomainError::Conflict` si el `kid` ya existe
	/// o si ya hay una clave activa (o siguiente) del mismo algoritmo y esta
	/// lo sería también: otra instancia ganó la carrera.
	async fn insert(&mut self, key: &Key) -> Result<(), DomainError>;

	/// Reemplaza el estado de una clave existente. `NotFound` si no existe;
	/// `Conflict` si el cambio rompería una unicidad de la clave activa o
	/// siguiente.
	async fn save(&mut self, key: &Key) -> Result<(), DomainError>;
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn the_port_is_object_safe_and_thread_safe() {
		fn assert_send_sync<T: Send + Sync + ?Sized>() {}
		assert_send_sync::<dyn KeyRepository>();
	}
}
