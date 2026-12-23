//! Transactional scope of the context.

use async_trait::async_trait;

use crate::authentication::domain::{
	AuditRepository, EmailCodeRepository, KnownBrowserRepository, LoginAttemptRepository,
	PendingLoginRepository, RecoveryRepository, SessionRepository,
};
use crate::outbox::OutboxWriter;
use crate::shared_kernel::DomainError;

/// Opens transactions. It is `Send + Sync` to be shared between threads.
///
/// A transaction gives access to the repositories of the context: everything
/// they write is committed or discarded together.
#[async_trait]
pub trait UnitOfWork: Send + Sync {
	async fn begin(&self) -> Result<Box<dyn Transaction + '_>, DomainError>;
}

/// An open transaction. Dropping it without `commit` discards everything
/// written.
#[async_trait]
pub trait Transaction: Send {
	/// Sessions (US-006).
	fn sessions(&mut self) -> &mut dyn SessionRepository;
	/// Known browsers (FR-073, FR-074).
	fn known_browsers(&mut self) -> &mut dyn KnownBrowserRepository;
	/// Failed-attempt counters and blocks (US-010).
	fn login_attempts(&mut self) -> &mut dyn LoginAttemptRepository;
	/// Logins waiting for their second factor or enrollment (US-004, US-005).
	fn pending_logins(&mut self) -> &mut dyn PendingLoginRepository;
	/// Password recoveries in progress (US-009).
	fn recoveries(&mut self) -> &mut dyn RecoveryRepository;
	/// Email one-time codes and the log of their sends (BR-008).
	fn email_codes(&mut self) -> &mut dyn EmailCodeRepository;
	/// Local audit trail (US-013): it commits with the fact.
	fn audit(&mut self) -> &mut dyn AuditRepository;
	/// Outbox of the context (ADR-004, FR-106): the event commits with the
	/// fact and with the local audit, or not at all.
	fn outbox(&mut self) -> &mut dyn OutboxWriter;

	/// Commits everything written atomically. If it fails (for instance
	/// `DomainError::Unavailable`), nothing is saved.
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
