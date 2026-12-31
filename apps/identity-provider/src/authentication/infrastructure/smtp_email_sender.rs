//! SMTP adapter of the `EmailSender` port: it decides the subject and the body
//! in Spanish and delivers through the shared transport. It never logs codes or
//! addresses (NFR-007).

use async_trait::async_trait;

use crate::authentication::application::ports::{
	CodePurpose, EmailContent, EmailMessage, EmailSendError, EmailSender, SecurityNotice,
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
		EmailContent::OneTimeCode { purpose, code } => {
			let (subject, reason) = match purpose {
				CodePurpose::SecondFactor => {
					("Tu código para iniciar sesión en Yimall", "iniciar sesión")
				}
				CodePurpose::Enrollment => (
					"Tu código para activar la verificación en dos pasos",
					"activar la verificación en dos pasos por correo",
				),
				CodePurpose::Recovery => (
					"Tu código para recuperar tu contraseña de Yimall",
					"recuperar tu contraseña",
				),
			};
			let body = format!(
				"Tu código para {reason} es: {}\n\n\
				 Caduca en 10 minutos y solo se puede usar una vez. No lo compartas con \
				 nadie.\n\n\
				 Si no lo pediste, ignora este mensaje.\n",
				code.expose()
			);
			(subject, body)
		}
		EmailContent::SecurityNotice(notice) => {
			let (subject, event) = match notice {
				SecurityNotice::NewBrowser => (
					"Nuevo inicio de sesión en tu cuenta de Yimall",
					"Se inició sesión en tu cuenta desde un navegador que no conocíamos.",
				),
				SecurityNotice::Lockout => (
					"Bloqueamos intentos de acceso a tu cuenta de Yimall",
					"Hubo demasiados intentos fallidos de acceso a tu cuenta y los bloqueamos \
					 durante unos minutos.",
				),
				SecurityNotice::PasswordChanged => (
					"Se cambió la contraseña de tu cuenta de Yimall",
					"La contraseña de tu cuenta se cambió.",
				),
				SecurityNotice::FactorEnrolled => (
					"Se activó un método de verificación en tu cuenta de Yimall",
					"Se activó un nuevo método de verificación en dos pasos en tu cuenta.",
				),
			};
			let body = format!(
				"{event}\n\n\
				 Si fuiste tú, no tienes que hacer nada. Si no, recupera tu contraseña desde \
				 la pantalla de inicio de sesión.\n"
			);
			(subject, body)
		}
	}
}

#[cfg(test)]
mod tests {
	use std::collections::HashSet;

	use super::*;
	use crate::authentication::domain::SecretText;

	// FR-030, BR-008: the purpose is told and the code goes only in the body
	#[test]
	fn a_code_email_tells_its_purpose_and_carries_the_code() {
		for (purpose, reason) in [
			(CodePurpose::SecondFactor, "iniciar sesión"),
			(CodePurpose::Enrollment, "verificación en dos pasos"),
			(CodePurpose::Recovery, "recuperar tu contraseña"),
		] {
			let (subject, body) = render(&EmailContent::OneTimeCode {
				purpose,
				code: SecretText::new("493027"),
			});
			assert!(subject.contains(reason), "{subject}");
			assert!(
				body.contains(reason) && body.contains("es: 493027"),
				"{body}"
			);
			assert!(!subject.contains("493027"), "{subject}");
		}
	}

	// BR-016: each notice is recognizable
	#[test]
	fn every_security_notice_has_its_own_subject() {
		let subjects: HashSet<_> = [
			SecurityNotice::NewBrowser,
			SecurityNotice::Lockout,
			SecurityNotice::PasswordChanged,
			SecurityNotice::FactorEnrolled,
		]
		.map(|notice| render(&EmailContent::SecurityNotice(notice)).0)
		.into();
		assert_eq!(subjects.len(), 4);
	}
}
