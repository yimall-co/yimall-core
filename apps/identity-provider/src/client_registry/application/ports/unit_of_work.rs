//! Alcance transaccional del registro (D-1).

use super::RegistrationAttemptLog;
use crate::client_registry::domain::{AuditLog, ClientRepository, InitialAccessTokenRepository};
use crate::outbox::OutboxWriter;
use crate::shared_kernel::DomainError;
use async_trait::async_trait;

/// Abre transacciones. Es `Send + Sync` para compartirse entre los hilos del
/// servidor.
///
/// D-1: el SPEC exige atomicidad entre crear el cliente y consumir el
/// initial access token (sección 13), y que de dos registros concurrentes
/// con el mismo token solo gane uno (FR-009, FR-010). Por eso una
/// transacción cubre ambos agregados, la auditoría y el registro de
/// intentos; cada agregado sigue protegiendo sus propias invariantes. Es una
/// excepción documentada a "un agregado por transacción".
#[async_trait]
pub trait UnitOfWork: Send + Sync {
	/// Abre una transacción. Las transacciones se serializan: mientras una
	/// está abierta, `begin` espera a que se confirme o se suelte.
	async fn begin(&self) -> Result<Box<dyn Transaction + '_>, DomainError>;
}

/// Una transacción abierta. Soltarla sin llamar a `commit` descarta todo lo
/// escrito (*rollback*).
#[async_trait]
pub trait Transaction: Send {
	fn clients(&mut self) -> &mut dyn ClientRepository;
	fn initial_access_tokens(&mut self) -> &mut dyn InitialAccessTokenRepository;
	fn audit(&mut self) -> &mut dyn AuditLog;
	fn registration_attempts(&mut self) -> &mut dyn RegistrationAttemptLog;
	/// *Outbox* del contexto (FR-102, ADR-004): lo encolado se guarda con el
	/// agregado y la auditoría, o no se guarda.
	fn outbox(&mut self) -> &mut dyn OutboxWriter;

	/// Confirma todo lo escrito de forma atómica. Si falla (p. ej.
	/// `DomainError::Unavailable`), no se guarda nada (SPEC, sección 13).
	async fn commit(self: Box<Self>) -> Result<(), DomainError>;
}

#[cfg(test)]
mod tests {
	use super::*;

	// D-1: ambos puertos son *object safe*; `commit` consume la caja
	#[test]
	fn the_ports_are_object_safe() {
		fn takes_uow(_: &dyn UnitOfWork) {}
		fn takes_tx(_: Box<dyn Transaction + '_>) {}
		let _ = takes_uow;
		let _ = takes_tx;
	}

	#[test]
	fn the_unit_of_work_is_send_and_sync() {
		fn assert_send_sync<T: Send + Sync + ?Sized>() {}
		assert_send_sync::<dyn UnitOfWork>();
	}
}
