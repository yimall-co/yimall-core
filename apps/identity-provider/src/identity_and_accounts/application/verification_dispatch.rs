//! Envío de correos tras confirmar la transacción (FR-003, FR-010, FR-081).
//!
//! El correo sale **después** de confirmar: una cuenta nunca se pierde por un
//! fallo de envío. Si un código no sale, se devuelve su reserva del contador
//! (el contador cuenta solo los envíos realizados, BR-004) y la operación de
//! negocio sigue. Cada resultado se audita (FR-073, BR-032): `registration_code_sent`
//! o `registration_code_failed`, este último junto con la devolución de la
//! reserva en una sola transacción. Si la propia auditoría falla, solo queda
//! una línea sin datos personales: el correo ya salió o ya falló.

use std::sync::Arc;

use super::audit_trail::{record, record_best_effort};
use super::ports::{Clock, EmailContent, EmailMessage, EmailSender, UnitOfWork};
use crate::identity_and_accounts::domain::{
	AccountAuditEvent, AccountId, AuditActor, AuditKind, Email, RequestContext, SecretText,
	SendReservation, VerificationCode,
};
use crate::shared_kernel::Timestamp;

#[derive(Clone)]
pub(super) struct VerificationDispatcher {
	unit_of_work: Arc<dyn UnitOfWork>,
	email_sender: Arc<dyn EmailSender>,
	clock: Arc<dyn Clock>,
}

impl VerificationDispatcher {
	pub(super) fn new(
		unit_of_work: Arc<dyn UnitOfWork>,
		email_sender: Arc<dyn EmailSender>,
		clock: Arc<dyn Clock>,
	) -> Self {
		Self {
			unit_of_work,
			email_sender,
			clock,
		}
	}

	fn event(
		&self,
		kind: AuditKind,
		account_id: &AccountId,
		context: &RequestContext,
		at: Timestamp,
	) -> AccountAuditEvent {
		// Lo origina la persona que se registra o pide el reenvío.
		AccountAuditEvent::of_account(
			kind,
			account_id.clone(),
			AuditActor::Account(account_id.clone()),
			context,
			at,
		)
	}

	/// Envía el código. Con `reservation`, la devuelve si el envío falla.
	pub(super) async fn send_code(
		&self,
		account_id: &AccountId,
		recipient: &Email,
		code: &VerificationCode,
		reservation: SendReservation,
		context: &RequestContext,
	) {
		let message = EmailMessage {
			recipient: recipient.clone(),
			content: EmailContent::VerificationCode {
				code: SecretText::new(code.expose()),
			},
		};
		if self.email_sender.send(message).await.is_ok() {
			let at = self.clock.now();
			record_best_effort(
				&self.unit_of_work,
				self.event(AuditKind::RegistrationCodeSent, account_id, context, at),
			)
			.await;
			return;
		}
		tracing::warn!("no se pudo enviar un código de verificación");
		let failed = self.event(
			AuditKind::RegistrationCodeFailed,
			account_id,
			context,
			self.clock.now(),
		);
		self.release_and_audit(reservation, failed).await;
	}

	/// Avisa al dueño de una cuenta existente (FR-010).
	///
	/// Si el aviso no sale se audita como `registration_code_failed` (el
	/// literal de la decisión 13 cubre el fallo de cualquier correo del alta;
	/// BR-032).
	pub(super) async fn send_existing_account_notice(
		&self,
		account_id: &AccountId,
		recipient: &Email,
		context: &RequestContext,
	) {
		let message = EmailMessage {
			recipient: recipient.clone(),
			content: EmailContent::ExistingAccountNotice,
		};
		if self.email_sender.send(message).await.is_err() {
			tracing::warn!("no se pudo enviar un aviso de cuenta existente");
			record_best_effort(
				&self.unit_of_work,
				self.event(
					AuditKind::RegistrationCodeFailed,
					account_id,
					context,
					self.clock.now(),
				),
			)
			.await;
		}
	}

	/// Mejor esfuerzo: devuelve la reserva y audita el fallo en una sola
	/// transacción. Si no se puede, el contador queda por encima de lo real
	/// (falla hacia el lado seguro) y el fallo se intenta auditar aparte.
	async fn release_and_audit(&self, reservation: SendReservation, failed: AccountAuditEvent) {
		let Ok(mut tx) = self.unit_of_work.begin().await else {
			return;
		};
		let written = match tx.verification_sends().release(reservation).await {
			Ok(()) => record(tx.as_mut(), failed.clone()).await,
			Err(error) => Err(error),
		};
		if written.is_ok() && tx.commit().await.is_ok() {
			return;
		}
		record_best_effort(&self.unit_of_work, failed).await;
	}
}
