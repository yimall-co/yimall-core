//! Adaptador SMTP del puerto `EmailSender`: decide asunto y cuerpo en español
//! (NFR-010) y entrega con el transporte común. No registra códigos ni
//! direcciones (NFR-008).

use async_trait::async_trait;

use crate::identity_and_accounts::application::instant::format_long_date;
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
		EmailContent::AccountDeactivatedNotice => (
			"Tu cuenta de Yimall está desactivada",
			"Un administrador desactivó tu cuenta de Yimall. Cerramos tus sesiones y no podrás \
			 iniciar sesión mientras siga desactivada. Conservamos tus datos.\n\n\
			 Si crees que es un error, escribe a soporte.\n"
				.to_owned(),
		),
		EmailContent::AccountReactivatedNotice => (
			"Tu cuenta de Yimall está activa de nuevo",
			"Un administrador reactivó tu cuenta de Yimall. Ya puedes iniciar sesión.\n".to_owned(),
		),
		EmailContent::AccountDeletionNotice { due_at } => (
			"Tu cuenta de Yimall se va a eliminar",
			format!(
				"Un administrador borró tu cuenta de Yimall. Cerramos tus sesiones y ya no puedes \
				 iniciar sesión.\n\n\
				 Eliminaremos tus datos el {}.\n\n\
				 Si crees que es un error, escribe a soporte antes de esa fecha.\n",
				format_long_date(*due_at)
			),
		),
		EmailContent::EmailChangeCode { code } => (
			"Confirma tu nuevo correo en Yimall",
			format!(
				"Tu código para usar este correo en tu cuenta de Yimall es: {}\n\n\
				 Caduca en 10 minutos y solo se puede usar una vez, en «Mi cuenta».\n\n\
				 Si no pediste este cambio, ignora este mensaje.\n",
				code.expose()
			),
		),
		EmailContent::EmailTakenNotice => (
			"Alguien quiso usar tu correo en otra cuenta",
			"Alguien intentó cambiar el correo de su cuenta de Yimall por este, que ya es el \
			 de tu cuenta. Tu cuenta no ha cambiado.\n\n\
			 Si no fuiste tú, ignora este mensaje.\n"
				.to_owned(),
		),
		EmailContent::EmailChangedNotice => (
			"Cambió el correo de tu cuenta de Yimall",
			"Tu cuenta de Yimall ya no usa este correo: desde ahora inicias sesión y recibes \
			 los avisos en el nuevo.\n\n\
			 Si no fuiste tú, escribe a soporte cuanto antes.\n"
				.to_owned(),
		),
		EmailContent::OwnDeletionNotice { due_at, link } => (
			"Borraste tu cuenta de Yimall",
			format!(
				"Tu cuenta de Yimall ya no funciona y cerramos tus sesiones. Eliminaremos tus \
				 datos el {}.\n\n\
				 Si cambias de opinión antes de esa fecha, cancela el borrado aquí:\n{}\n\n\
				 El enlace solo se puede usar una vez.\n",
				format_long_date(*due_at),
				link.expose()
			),
		),
	}
}

#[cfg(test)]
mod tests {
	use super::*;
	use crate::identity_and_accounts::domain::SecretText;
	use crate::shared_kernel::Timestamp;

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

	// FR-077, FR-079, BR-014
	#[test]
	fn the_deletion_notice_has_the_date_and_no_link() {
		let (_, body) = render(&EmailContent::AccountDeletionNotice {
			due_at: Timestamp::from_epoch_secs(1_801_389_600),
		});
		assert!(body.contains("el 31 de enero de 2027 (UTC)"), "{body}");
		assert!(!body.contains("http"), "{body}");
	}

	// FR-010, BR-006
	#[test]
	fn the_existing_account_notice_says_nothing_changed() {
		let (subject, body) = render(&EmailContent::ExistingAccountNotice);
		assert_eq!(subject, "Ya tienes una cuenta en Yimall");
		assert!(body.contains("Tu cuenta no ha cambiado"), "{body}");
	}
}
