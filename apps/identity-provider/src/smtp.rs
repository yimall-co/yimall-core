//! Transporte SMTP genérico (secciones 6 y 15 de la SPEC de `authentication`).
//!
//! Módulo transversal, como `outbox`: solo sabe conectarse y entregar un texto.
//! Cada *Bounded Context* conserva su puerto `EmailSender` y aporta en su
//! `infrastructure` el adaptador que decide asunto y cuerpo.
//!
//! Seguridad:
//!
//! - los correos llevan códigos de un solo uso, así que una URL sin TLS
//!   garantizado se rechaza salvo que [`SMTP_ALLOW_PLAINTEXT_VAR`] lo permita
//!   (un buzón local de desarrollo);
//! - ningún error ni log cita la URL, la dirección, el contenido ni el texto de
//!   respuesta del servidor, que puede repetir la dirección.

use std::fmt;
use std::time::Duration;

use lettre::message::header::ContentType;
use lettre::message::{Mailbox, Message};
use lettre::transport::smtp;
use lettre::{Address, AsyncSmtpTransport, AsyncTransport, Tokio1Executor};
use thiserror::Error;
use url::Url;

/// `smtps://usuario:clave@host` (TLS desde el inicio),
/// `smtp://usuario:clave@host:587?tls=required` (STARTTLS obligatorio) o, solo
/// en desarrollo, `smtp://host:1025`. Sin ella no se envía correo.
pub const SMTP_URL_VAR: &str = "IDP_SMTP_URL";
/// Remitente: `no-responder@yimall.co` o `Yimall <no-responder@yimall.co>`.
/// Obligatoria con [`SMTP_URL_VAR`].
pub const SMTP_FROM_VAR: &str = "IDP_SMTP_FROM";
/// `true` admite una conexión sin TLS. Solo para desarrollo.
pub const SMTP_ALLOW_PLAINTEXT_VAR: &str = "IDP_SMTP_ALLOW_PLAINTEXT";

/// Máximo para entregar un correo, conexión incluida. Un llamador puede
/// esperar menos.
pub const SEND_TIMEOUT: Duration = Duration::from_secs(10);

/// Una variable está presente pero no sirve; nombra la variable, nunca su
/// valor.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum SmtpConfigError {
	#[error(
		"{SMTP_URL_VAR} no es una URL SMTP válida (smtps://… o smtp://…?tls=required, y usuario \
		 y clave juntos)"
	)]
	Url,
	#[error(
		"{SMTP_URL_VAR} no exige TLS; en desarrollo se admite con {SMTP_ALLOW_PLAINTEXT_VAR}=true"
	)]
	Plaintext,
	#[error("falta {SMTP_FROM_VAR}, obligatoria con {SMTP_URL_VAR}")]
	MissingSender,
	#[error("{SMTP_FROM_VAR} no es una dirección válida")]
	Sender,
	#[error("{SMTP_ALLOW_PLAINTEXT_VAR} debe ser true o false")]
	AllowPlaintext,
}

/// El servidor no aceptó el correo. El motivo ya quedó en el log.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
#[error("no se pudo entregar el correo por SMTP")]
pub struct SmtpSendError;

#[derive(Clone)]
pub struct SmtpMailer {
	transport: AsyncSmtpTransport<Tokio1Executor>,
	from: Mailbox,
}

impl SmtpMailer {
	/// Lee la configuración con `lookup`; `None` si [`SMTP_URL_VAR`] falta o
	/// está vacía. No se conecta: un servidor caído no impide arrancar.
	pub fn from_lookup(
		lookup: impl Fn(&str) -> Option<String>,
	) -> Result<Option<Self>, SmtpConfigError> {
		let read = |name| {
			lookup(name)
				.map(|raw: String| raw.trim().to_owned())
				.filter(|raw| !raw.is_empty())
		};
		let Some(url) = read(SMTP_URL_VAR) else {
			return Ok(None);
		};
		let allow_plaintext = match read(SMTP_ALLOW_PLAINTEXT_VAR).as_deref() {
			None | Some("false") => false,
			Some("true") => true,
			Some(_) => return Err(SmtpConfigError::AllowPlaintext),
		};
		let transport = AsyncSmtpTransport::<Tokio1Executor>::from_url(&url)
			.map_err(|_| SmtpConfigError::Url)?
			.timeout(Some(SEND_TIMEOUT))
			.build();
		let parsed = Url::parse(&url).map_err(|_| SmtpConfigError::Url)?;
		// `lettre` ignora un usuario sin clave: se intentaría enviar sin
		// autenticar.
		if parsed.username().is_empty() != parsed.password().is_none() {
			return Err(SmtpConfigError::Url);
		}
		if !requires_tls(&parsed) && !allow_plaintext {
			return Err(SmtpConfigError::Plaintext);
		}
		let from = read(SMTP_FROM_VAR)
			.ok_or(SmtpConfigError::MissingSender)?
			.parse()
			.map_err(|_| SmtpConfigError::Sender)?;
		Ok(Some(Self { transport, from }))
	}

	/// Entrega un correo de texto en un solo intento.
	pub async fn send_text(
		&self,
		recipient: &str,
		subject: &str,
		body: String,
	) -> Result<(), SmtpSendError> {
		let message = self.message(recipient, subject, body).ok_or_else(|| {
			eprintln!("smtp: el correo no se pudo componer");
			SmtpSendError
		})?;
		match tokio::time::timeout(SEND_TIMEOUT, self.transport.send(message)).await {
			Ok(Ok(_)) => Ok(()),
			Ok(Err(error)) => {
				eprintln!("smtp: envío fallido: {}", failure_kind(&error));
				Err(SmtpSendError)
			}
			Err(_) => {
				eprintln!("smtp: envío fallido: tiempo agotado");
				Err(SmtpSendError)
			}
		}
	}

	fn message(&self, recipient: &str, subject: &str, body: String) -> Option<Message> {
		let recipient: Address = recipient.parse().ok()?;
		Message::builder()
			.from(self.from.clone())
			.to(Mailbox::new(None, recipient))
			.subject(subject)
			.header(ContentType::TEXT_PLAIN)
			.body(body)
			.ok()
	}
}

/// La URL puede llevar credenciales: nunca llega a un log.
impl fmt::Debug for SmtpMailer {
	fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
		f.write_str("SmtpMailer(<redacted>)")
	}
}

/// `tls=opportunistic` no cuenta: sigue en claro si el servidor no ofrece TLS.
fn requires_tls(url: &Url) -> bool {
	url.scheme() == "smtps"
		|| url
			.query_pairs()
			.any(|(key, value)| key == "tls" && value == "required")
}

fn failure_kind(error: &smtp::Error) -> String {
	if let Some(code) = error.status() {
		return format!("respuesta {code} del servidor");
	}
	if error.is_timeout() {
		"tiempo agotado"
	} else if error.is_tls() {
		"error de TLS"
	} else {
		"error de conexión o de protocolo"
	}
	.to_owned()
}

#[cfg(test)]
mod tests {
	use super::*;

	fn configure(
		url: &str,
		from: Option<&str>,
		plaintext: Option<&str>,
	) -> Result<Option<SmtpMailer>, SmtpConfigError> {
		SmtpMailer::from_lookup(|name| {
			match name {
				SMTP_URL_VAR => Some(url),
				SMTP_FROM_VAR => from,
				SMTP_ALLOW_PLAINTEXT_VAR => plaintext,
				_ => None,
			}
			.map(str::to_owned)
		})
	}

	const FROM: Option<&str> = Some("Yimall <no-responder@yimall.co>");

	#[test]
	fn urls_that_require_tls_are_accepted() {
		for url in [
			"smtps://mail.yimall.co",
			"smtps://user:cl%40ve@mail.yimall.co:465",
			"smtp://user:clave@mail.yimall.co:587?tls=required",
		] {
			assert!(configure(url, FROM, None).unwrap().is_some(), "{url}");
		}
	}

	// D-03: códigos en claro, solo si se pide
	#[test]
	fn plaintext_needs_an_explicit_permission() {
		for url in [
			"smtp://mailpit:1025",
			"smtp://mail.yimall.co?tls=opportunistic",
		] {
			for denied in [None, Some("false")] {
				let error = configure(url, FROM, denied).unwrap_err();
				assert_eq!(error, SmtpConfigError::Plaintext, "{url}");
			}
			assert!(configure(url, FROM, Some("true")).unwrap().is_some());
		}
	}

	#[test]
	fn invalid_values_are_rejected_without_quoting_them() {
		for (url, from, plaintext, expected) in [
			("no es una url", FROM, None, SmtpConfigError::Url),
			("https://secreto.co", FROM, None, SmtpConfigError::Url),
			("smtps://secreto@mail.co", FROM, None, SmtpConfigError::Url),
			("smtps://:secreto@mail.co", FROM, None, SmtpConfigError::Url),
			(
				"smtps://mail.co",
				None,
				None,
				SmtpConfigError::MissingSender,
			),
			(
				"smtps://mail.co",
				Some("secreto"),
				None,
				SmtpConfigError::Sender,
			),
			(
				"smtps://mail.co",
				FROM,
				Some("secreto"),
				SmtpConfigError::AllowPlaintext,
			),
		] {
			let error = configure(url, from, plaintext).unwrap_err();
			assert_eq!(error, expected, "{url}");
			assert!(!error.to_string().contains("secreto"));
		}
	}

	#[test]
	fn a_blank_url_means_no_smtp() {
		assert!(configure("  ", None, None).unwrap().is_none());
	}

	#[test]
	fn debug_does_not_reveal_the_credentials() {
		let mailer = configure("smtps://user:clave@mail.yimall.co", FROM, None);
		let shown = format!("{mailer:?}");
		assert!(
			!shown.contains("clave") && !shown.contains("user"),
			"{shown}"
		);
	}

	// Un destinatario no puede añadir cabeceras ni otros destinatarios
	#[test]
	fn a_recipient_with_a_line_break_is_not_composed() {
		let mailer = configure("smtps://mail.yimall.co", FROM, None)
			.unwrap()
			.unwrap();
		for bad in ["ana@yimall.co\r\nBcc: x@y.co", "a@yimall.co, b@yimall.co"] {
			assert!(mailer.message(bad, "Asunto", String::new()).is_none());
		}
	}
}
