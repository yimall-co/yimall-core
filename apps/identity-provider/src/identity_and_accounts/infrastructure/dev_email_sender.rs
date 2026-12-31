//! Adaptador de desarrollo del puerto `EmailSender` (decisión 2 del ODD).
//!
//! No envía nada por la red ni escribe en logs: guarda cada correo en un
//! buffer en memoria que las pruebas inspeccionan. Códigos y enlaces nunca se
//! escriben fuera de ese buffer (NFR-008). `SmtpEmailSender` lo
//! sustituye cuando `IDP_SMTP_URL` está definida.

use std::sync::{Arc, Mutex};

use async_trait::async_trait;

use crate::identity_and_accounts::application::ports::{EmailMessage, EmailSendError, EmailSender};

/// Buffer compartido de correos «enviados». Clonarlo comparte el buffer.
#[derive(Debug, Clone, Default)]
pub struct DevEmailSender {
	outbox: Arc<Mutex<Vec<EmailMessage>>>,
}

impl DevEmailSender {
	pub fn new() -> Self {
		Self::default()
	}

	/// Copia de los correos enviados hasta ahora, en orden.
	pub fn sent(&self) -> Vec<EmailMessage> {
		self.outbox
			.lock()
			.map(|outbox| outbox.clone())
			.unwrap_or_default()
	}

	/// Vacía el buffer.
	pub fn clear(&self) {
		if let Ok(mut outbox) = self.outbox.lock() {
			outbox.clear();
		}
	}
}

#[async_trait]
impl EmailSender for DevEmailSender {
	async fn send(&self, message: EmailMessage) -> Result<(), EmailSendError> {
		self.outbox
			.lock()
			.map_err(|_| EmailSendError)?
			.push(message);
		Ok(())
	}
}

#[cfg(test)]
mod tests {
	use super::*;
	use crate::identity_and_accounts::application::ports::EmailContent;
	use crate::identity_and_accounts::domain::{Email, SecretText};

	fn message(code: &str) -> EmailMessage {
		EmailMessage {
			recipient: Email::parse("ana@yimall.co").unwrap(),
			content: EmailContent::VerificationCode {
				code: SecretText::new(code),
			},
		}
	}

	#[tokio::test]
	async fn sent_messages_are_kept_in_order_and_shared_between_clones() {
		let sender = DevEmailSender::new();
		let observer = sender.clone();
		sender.send(message("111111")).await.unwrap();
		sender.send(message("222222")).await.unwrap();
		let sent = observer.sent();
		assert_eq!(sent.len(), 2);
		let EmailContent::VerificationCode { code } = &sent[1].content else {
			panic!("contenido inesperado");
		};
		assert_eq!(code.expose(), "222222");
		observer.clear();
		assert!(sender.sent().is_empty());
	}

	// NFR-008: el `Debug` del mensaje no revela el código
	#[tokio::test]
	async fn debug_of_a_message_does_not_reveal_the_code() {
		let shown = format!("{:?}", message("493027"));
		assert!(!shown.contains("493027"), "{shown}");
	}
}
