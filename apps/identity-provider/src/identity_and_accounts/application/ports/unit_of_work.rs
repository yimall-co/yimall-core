//! Alcance transaccional del contexto.

use async_trait::async_trait;

use crate::identity_and_accounts::domain::{
	AccountAuditRepository, AccountRepository, BackupCodeRepository, EmailChangeRepository,
	RegistrationAttemptRepository, SecondFactorRepository, VerificationRepository,
	VerificationSendRepository,
};
use crate::outbox::OutboxWriter;
use crate::shared_kernel::DomainError;

/// Abre transacciones. Es `Send + Sync` para compartirse entre hilos.
///
/// Una transacción da acceso a los repositorios del contexto: todo lo que
/// escriban se confirma o se descarta junto.
#[async_trait]
pub trait UnitOfWork: Send + Sync {
	async fn begin(&self) -> Result<Box<dyn Transaction + '_>, DomainError>;
}

/// Una transacción abierta. Soltarla sin `commit` descarta todo lo escrito.
#[async_trait]
pub trait Transaction: Send {
	/// Cuentas (US-001, US-003).
	fn accounts(&mut self) -> &mut dyn AccountRepository;
	/// Cambios de correo pendientes de verificar (US-007).
	fn email_changes(&mut self) -> &mut dyn EmailChangeRepository;
	/// Verificaciones del correo del autorregistro (US-002).
	fn verifications(&mut self) -> &mut dyn VerificationRepository;
	/// Contador de envíos de código por correo (BR-004).
	fn verification_sends(&mut self) -> &mut dyn VerificationSendRepository;
	/// Contador de autorregistros por IP (BR-007).
	fn registration_attempts(&mut self) -> &mut dyn RegistrationAttemptRepository;
	/// Segundos factores (US-012).
	fn second_factors(&mut self) -> &mut dyn SecondFactorRepository;
	/// Códigos de respaldo (US-012).
	fn backup_codes(&mut self) -> &mut dyn BackupCodeRepository;
	/// Auditoría local de cuentas (US-022): se confirma con el hecho.
	fn audit(&mut self) -> &mut dyn AccountAuditRepository;
	/// *Outbox* del contexto (ADR-004, FR-107): el evento se confirma con el
	/// hecho y con la auditoría local, o no queda.
	fn outbox(&mut self) -> &mut dyn OutboxWriter;

	/// Confirma todo lo escrito de forma atómica. Si falla (p. ej.
	/// `DomainError::Unavailable`), no se guarda nada.
	async fn commit(self: Box<Self>) -> Result<(), DomainError>;
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn the_ports_are_object_safe_and_thread_safe() {
		fn assert_send_sync<T: Send + Sync + ?Sized>() {}
		assert_send_sync::<dyn UnitOfWork>();
		fn takes_tx(_: Box<dyn Transaction + '_>) {}
		let _ = takes_tx;
	}
}
