//! Email-sending port (BR-008, BR-016, BR-017, FR-076).
//!
//! It receives the recipient and **typed** content: the adapter decides the
//! subject and the body in Spanish. No adapter may log codes or links
//! (NFR-007).

use async_trait::async_trait;
use thiserror::Error;

pub use crate::authentication::domain::CodePurpose;
use crate::authentication::domain::{EmailAddress, SecretText};

/// Security notices (BR-016): new browser, lockout, password change and factor
/// enrollment.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SecurityNotice {
	NewBrowser,
	Lockout,
	PasswordChanged,
	FactorEnrolled,
}

/// What email to send. Secrets go in [`SecretText`] (redacted `Debug`).
#[derive(Debug, Clone)]
pub enum EmailContent {
	/// One-time code of 6 digits (BR-008).
	OneTimeCode {
		purpose: CodePurpose,
		code: SecretText,
	},
	/// Informative security notice (BR-016).
	SecurityNotice(SecurityNotice),
}

#[derive(Debug, Clone)]
pub struct EmailMessage {
	pub recipient: EmailAddress,
	pub content: EmailContent,
}

/// The email could not be sent. A code failure offers the other factors
/// (FR-039); a notice failure continues without retry and is audited (FR-076).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
#[error("the email could not be sent")]
pub struct EmailSendError;

#[async_trait]
pub trait EmailSender: Send + Sync {
	async fn send(&self, message: EmailMessage) -> Result<(), EmailSendError>;
}
