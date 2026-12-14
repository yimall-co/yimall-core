//! Puerto de envío de correo (decisión 2 del ODD, FR-081, BR-032).
//!
//! Recibe el destino y un contenido **tipado**: el adaptador decide el
//! asunto y el cuerpo en español. Ningún adaptador debe registrar códigos ni
//! enlaces (NFR-008).

use async_trait::async_trait;
use thiserror::Error;

use crate::identity_and_accounts::domain::{Email, SecretText};

/// Qué correo enviar. Los secretos van en [`SecretText`] (`Debug` redactado).
#[derive(Debug, Clone)]
pub enum EmailContent {
	/// Código de verificación de 6 dígitos (BR-004).
	VerificationCode { code: SecretText },
	/// Aviso al dueño de una cuenta existente cuando alguien intenta
	/// registrar su correo (FR-010, BR-006).
	ExistingAccountNotice,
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
