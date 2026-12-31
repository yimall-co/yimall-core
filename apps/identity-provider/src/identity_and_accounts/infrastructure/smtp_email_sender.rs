//! Adaptador SMTP del puerto `EmailSender`: decide asunto y cuerpo en español
//! (NFR-010) y entrega con el transporte común. No registra códigos ni
//! direcciones (NFR-008).

use async_trait::async_trait;

use crate::identity_and_accounts::application::ports::{
	EmailContent, EmailMessage, EmailSendError, EmailSender,
};
use crate::smtp::SmtpMailer;

pub struct SmtpEmailSender {
	mailer: SmtpMailer,
}

impl SmtpEmailSender {
	pub fn new(mailer: SmtpMailer) -> Self {
		Self { mailer }
	}
}

#[async_trait]
impl EmailSender for SmtpEmailSender {
	async fn send(&self, message: EmailMessage) -> Result<(), EmailSendError> {
		let (subject, body) = render(&message.content);
		self.mailer
			.send_text(message.recipient.as_str(), subject, body)
			.await
			.map_err(|_| EmailSendError)
	}
}

fn render(content: &EmailContent) -> (&'static str, String) {
	match content {
		EmailContent::VerificationCode { code } => (
			"Verifica tu correo en Yimall",
			format!(
				"Tu código de verificación es: {}\n\n\
				 Caduca en 10 minutos y solo se puede usar una vez, en el navegador donde \
				 hiciste el registro.\n\n\
				 Si no creaste una cuenta en Yimall, ignora este mensaje.\n",
				code.expose()
			),
		),
		EmailContent::ExistingAccountNotice => (
			"Ya tienes una cuenta en Yimall",
			"Alguien intentó registrar una cuenta en Yimall con este correo, que ya tiene \
			 una. Tu cuenta no ha cambiado.\n\n\
			 Si fuiste tú, inicia sesión con tu contraseña o recupérala desde la pantalla de \
			 inicio de sesión. Si no fuiste tú, ignora este mensaje.\n"
				.to_owned(),
		),
	}
}

#[cfg(test)]
mod tests {
	use super::*;
	use crate::identity_and_accounts::domain::SecretText;

	// FR-003, BR-004
	#[test]
	fn the_verification_email_carries_the_code_only_in_the_body() {
		let (subject, body) = render(&EmailContent::VerificationCode {
			code: SecretText::new("493027"),
		});
		assert_eq!(subject, "Verifica tu correo en Yimall");
		assert!(body.contains("código de verificación es: 493027"), "{body}");
		assert!(body.contains("10 minutos"), "{body}");
	}

	// FR-010, BR-006
	#[test]
	fn the_existing_account_notice_says_nothing_changed() {
		let (subject, body) = render(&EmailContent::ExistingAccountNotice);
		assert_eq!(subject, "Ya tienes una cuenta en Yimall");
		assert!(body.contains("Tu cuenta no ha cambiado"), "{body}");
	}
}
