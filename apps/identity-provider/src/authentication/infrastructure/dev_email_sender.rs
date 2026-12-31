//! Development adapter of the `EmailSender` port.
//!
//! It sends nothing over the network and writes nothing to logs: it keeps
//! every message in an in-memory buffer that tests inspect. Codes and links are
//! never written outside that buffer (NFR-007). `SmtpEmailSender` replaces it
//! when `IDP_SMTP_URL` is set.

use std::sync::{Arc, Mutex};

use async_trait::async_trait;

use crate::authentication::application::ports::{EmailMessage, EmailSendError, EmailSender};

/// Shared buffer of "sent" emails. Cloning it shares the buffer.
#[derive(Debug, Clone, Default)]
pub struct DevEmailSender {
	outbox: Arc<Mutex<Vec<EmailMessage>>>,
}

impl DevEmailSender {
	pub fn new() -> Self {
		Self::default()
	}

	/// Copy of the emails sent so far, in order.
	pub fn sent(&self) -> Vec<EmailMessage> {
		self.outbox
			.lock()
			.map(|outbox| outbox.clone())
			.unwrap_or_default()
	}

	/// Empties the buffer.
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
	use crate::authentication::application::ports::{CodePurpose, EmailContent};
	use crate::authentication::domain::{EmailAddress, SecretText};

	fn message(code: &str) -> EmailMessage {
		EmailMessage {
			recipient: EmailAddress::parse("ana@yimall.co").unwrap(),
			content: EmailContent::OneTimeCode {
				purpose: CodePurpose::SecondFactor,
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
		let EmailContent::OneTimeCode { code, .. } = &sent[1].content else {
			panic!("unexpected content");
		};
		assert_eq!(code.expose(), "222222");
		observer.clear();
		assert!(sender.sent().is_empty());
	}

	// NFR-007: the Debug of a message does not reveal the code
	#[tokio::test]
	async fn debug_of_a_message_does_not_reveal_the_code() {
		let shown = format!("{:?}", message("493027"));
		assert!(!shown.contains("493027"), "{shown}");
	}
}
