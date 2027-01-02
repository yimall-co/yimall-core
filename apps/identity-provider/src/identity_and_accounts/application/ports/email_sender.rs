//! Puerto de envío de correo (decisión 2 del ODD, FR-081, BR-032).
//!
//! Recibe el destino y un contenido **tipado**: el adaptador decide el
//! asunto y el cuerpo en español. Ningún adaptador debe registrar códigos ni
//! enlaces (NFR-008).

use async_trait::async_trait;
use thiserror::Error;

use crate::identity_and_accounts::domain::{Email, SecretText};
use crate::shared_kernel::Timestamp;

/// Qué correo enviar. Los secretos van en [`SecretText`] (`Debug` redactado).
#[derive(Debug, Clone)]
pub enum EmailContent {
	/// Código de verificación de 6 dígitos (BR-004).
	VerificationCode { code: SecretText },
	/// Aviso al dueño de una cuenta existente cuando alguien intenta
	/// registrar su correo (FR-010, BR-006).
	ExistingAccountNotice,
	/// Un administrador desactivó la cuenta (FR-079).
	AccountDeactivatedNotice,
	/// Un administrador reactivó la cuenta (FR-079).
	AccountReactivatedNotice,
	/// Un administrador borró la cuenta: cuándo se eliminan los datos, sin
	/// enlace para cancelarlo (FR-077, FR-079).
	AccountDeletionNotice { due_at: Timestamp },
	/// Código para verificar el correo nuevo de una cuenta (FR-024).
	EmailChangeCode { code: SecretText },
	/// Alguien quiso usar el correo de esta cuenta en la suya (FR-026).
	EmailTakenNotice,
	/// Al correo anterior: la cuenta ya usa otro (FR-086).
	EmailChangedNotice,
	/// La persona borró su cuenta: cuándo se eliminan los datos y el enlace
	/// para cancelarlo (FR-031).
	OwnDeletionNotice { due_at: Timestamp, link: SecretText },
}

#[derive(Debug, Clone)]
pub struct EmailMessage {
	pub recipient: Email,
	pub content: EmailContent,
}

/// El correo no se pudo enviar. La operación de negocio continúa sin
/// reintentar y se audita (FR-081, BR-032).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
#[error("no se pudo enviar el correo")]
pub struct EmailSendError;

#[async_trait]
pub trait EmailSender: Send + Sync {
	async fn send(&self, message: EmailMessage) -> Result<(), EmailSendError>;
}
