//! SMTP delivery of the emails of `identity-and-accounts` and `authentication`
//! against a real socket: a tiny SMTP server that records what it receives.

use std::io::{BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::{Arc, Mutex};
use std::thread;

use identity_provider::app::{
	AuditSecurity, Authentication, AuthnInitError, IdentityAccounts, IdentityInitError,
};
use identity_provider::audit_and_security::infrastructure::config::AuditConfig;
use identity_provider::authentication::application::ports as authn;
use identity_provider::authentication::domain as authn_domain;
use identity_provider::client_registry::infrastructure::config::AppConfig;
use identity_provider::identity_and_accounts::application::ports as accounts;
use identity_provider::identity_and_accounts::domain as accounts_domain;
use identity_provider::smtp::{
	SMTP_ALLOW_PLAINTEXT_VAR, SMTP_FROM_VAR, SMTP_URL_VAR, SmtpConfigError, SmtpMailer,
};

const ISSUER: &str = "https://idp.yimall.co";

#[derive(Debug, Clone)]
struct Received {
	from: String,
	to: String,
	data: String,
}

struct FakeSmtp {
	port: u16,
	inbox: Arc<Mutex<Vec<Received>>>,
}

impl FakeSmtp {
	/// `rcpt_reply` is the answer to `RCPT TO` (a `5xx` refuses the message).
	fn start(rcpt_reply: &'static str) -> Self {
		let listener = TcpListener::bind("127.0.0.1:0").unwrap();
		let port = listener.local_addr().unwrap().port();
		let inbox = Arc::new(Mutex::new(Vec::new()));
		let shared = Arc::clone(&inbox);
		thread::spawn(move || {
			for stream in listener.incoming().flatten() {
				serve(stream, rcpt_reply, &shared);
			}
		});
		Self { port, inbox }
	}

	fn received(&self) -> Vec<Received> {
		self.inbox.lock().unwrap().clone()
	}

	fn lookup(&self) -> impl Fn(&str) -> Option<String> + Copy + use<> {
		let port = self.port;
		move |name| match name {
			SMTP_URL_VAR => Some(format!("smtp://127.0.0.1:{port}")),
			SMTP_FROM_VAR => Some("Yimall <no-responder@yimall.localhost>".to_owned()),
			SMTP_ALLOW_PLAINTEXT_VAR => Some("true".to_owned()),
			_ => None,
		}
	}
}

fn serve(stream: TcpStream, rcpt_reply: &str, inbox: &Mutex<Vec<Received>>) {
	let mut reader = BufReader::new(stream.try_clone().unwrap());
	let mut writer = stream;
	let mut reply = |text: &str| writer.write_all(format!("{text}\r\n").as_bytes()).is_ok();
	let (mut from, mut to) = (String::new(), String::new());
	reply("220 fake ESMTP");
	let mut line = String::new();
	while reader.read_line(&mut line).is_ok_and(|read| read > 0) {
		let command = line.trim_end().to_owned();
		line.clear();
		let ok = if command.starts_with("EHLO") {
			reply("250 fake")
		} else if let Some(rest) = command.strip_prefix("MAIL FROM:") {
			from = rest.to_owned();
			reply("250 ok")
		} else if let Some(rest) = command.strip_prefix("RCPT TO:") {
			to = rest.to_owned();
			reply(rcpt_reply)
		} else if command == "DATA" {
			reply("354 go ahead");
			let mut data = String::new();
			while reader.read_line(&mut line).is_ok_and(|read| read > 0) && line != ".\r\n" {
				data.push_str(&line);
				line.clear();
			}
			line.clear();
			inbox.lock().unwrap().push(Received {
				from: from.clone(),
				to: to.clone(),
				data,
			});
			reply("250 queued")
		} else {
			reply("250 ok")
		};
		if !ok || command == "QUIT" {
			return;
		}
	}
}

fn contexts(
	lookup: impl Fn(&str) -> Option<String> + Copy,
) -> Result<(IdentityAccounts, Authentication), Box<dyn std::error::Error>> {
	let config = AppConfig {
		bind_addr: "127.0.0.1:0".parse().unwrap(),
		tls_cert_path: "unused.pem".into(),
		tls_key_path: "unused.key".into(),
		registration_endpoint: format!("{ISSUER}/register"),
		admin_token: None,
		max_body_bytes: 64 * 1024,
		database_url: None,
		context_databases: Default::default(),
	};
	let audit_config = AuditConfig::from_lookup(|_| None).unwrap();
	let audit = AuditSecurity::in_memory(&config, &audit_config, ISSUER);
	let identity = IdentityAccounts::in_memory(&config, &audit, lookup)?;
	let authentication = Authentication::in_memory(&config, &audit, &identity, ISSUER, lookup)?;
	Ok((identity, authentication))
}

fn verification_code() -> accounts::EmailMessage {
	accounts::EmailMessage {
		recipient: accounts_domain::Email::parse("ana@yimall.co").unwrap(),
		content: accounts::EmailContent::VerificationCode {
			code: accounts_domain::SecretText::new("493027"),
		},
	}
}

fn one_time_code() -> authn::EmailMessage {
	authn::EmailMessage {
		recipient: authn_domain::EmailAddress::parse("luis@yimall.co").unwrap(),
		content: authn::EmailContent::OneTimeCode {
			purpose: authn::CodePurpose::SecondFactor,
			code: authn_domain::SecretText::new("118204"),
		},
	}
}

// S1: with the variables set, both contexts deliver over the network
#[tokio::test]
async fn both_contexts_deliver_their_emails_through_the_configured_server() {
	let server = FakeSmtp::start("250 ok");
	let (identity, authentication) = contexts(server.lookup()).unwrap();

	let sender = &identity.adapters.email_sender;
	sender.send(verification_code()).await.unwrap();
	let sender = &authentication.adapters.email_sender;
	sender.send(one_time_code()).await.unwrap();

	let received = server.received();
	assert_eq!(received.len(), 2);
	for (message, to, code) in [
		(&received[0], "<ana@yimall.co>", "493027"),
		(&received[1], "<luis@yimall.co>", "118204"),
	] {
		assert!(message.from.starts_with("<no-responder@yimall.localhost>"));
		assert!(message.to.starts_with(to), "{message:?}");
		assert!(message.data.contains(code), "{message:?}");
		assert!(
			message
				.data
				.contains("Content-Type: text/plain; charset=utf-8"),
			"{message:?}"
		);
	}
}

// S3: a refused recipient is a failure of the port, never a silent success
#[tokio::test]
async fn a_refused_message_is_reported_as_not_sent() {
	let server = FakeSmtp::start("550 <ana@yimall.co> unknown");
	let (identity, authentication) = contexts(server.lookup()).unwrap();
	let sent = identity.adapters.email_sender.send(verification_code());
	assert_eq!(sent.await, Err(accounts::EmailSendError));
	let sent = authentication.adapters.email_sender.send(one_time_code());
	assert_eq!(sent.await, Err(authn::EmailSendError));
	assert!(server.received().is_empty());
}

// S3: an unreachable server too
#[tokio::test]
async fn an_unreachable_server_is_reported_as_not_sent() {
	let port = {
		let listener = TcpListener::bind("127.0.0.1:0").unwrap();
		listener.local_addr().unwrap().port()
	};
	let lookup = move |name: &str| match name {
		SMTP_URL_VAR => Some(format!("smtp://127.0.0.1:{port}")),
		SMTP_FROM_VAR => Some("no-responder@yimall.localhost".to_owned()),
		SMTP_ALLOW_PLAINTEXT_VAR => Some("true".to_owned()),
		_ => None,
	};
	let (identity, _) = contexts(lookup).unwrap();
	let sent = identity.adapters.email_sender.send(verification_code());
	assert_eq!(sent.await, Err(accounts::EmailSendError));
}

// D-04: without the variable the development mailbox stays in place
#[tokio::test]
async fn without_configuration_the_development_mailbox_is_kept() {
	assert!(SmtpMailer::from_lookup(|_| None).unwrap().is_none());
	let (identity, authentication) = contexts(|_| None).unwrap();
	let sender = &identity.adapters.email_sender;
	sender.send(verification_code()).await.unwrap();
	let sender = &authentication.adapters.email_sender;
	sender.send(one_time_code()).await.unwrap();
}

// A present but invalid variable prevents the start of either context
#[tokio::test]
async fn an_invalid_configuration_prevents_the_start() {
	let invalid = |name: &str| (name == SMTP_URL_VAR).then(|| "smtps://mail.yimall.co".to_owned());
	let error = contexts(invalid).err().unwrap();
	assert!(matches!(
		error.downcast_ref::<IdentityInitError>(),
		Some(IdentityInitError::Smtp(SmtpConfigError::MissingSender))
	));

	let error = AuthnInitError::Smtp(SmtpConfigError::MissingSender);
	assert!(error.to_string().contains(SMTP_FROM_VAR));
}

// A relay that trusts an address, as the one of Google Workspace: no
// credentials, and a greeting with the own domain and not with `localhost`.
#[test]
fn the_url_of_a_relay_needs_no_credentials_and_carries_the_name_of_the_greeting() {
	let relay = "smtp://smtp-relay.gmail.com:587/yimall.co?tls=required";
	let mailer = SmtpMailer::from_lookup(|name| match name {
		SMTP_URL_VAR => Some(relay.to_owned()),
		SMTP_FROM_VAR => Some("Yimall <hola@yimall.co>".to_owned()),
		_ => None,
	});
	assert!(mailer.unwrap().is_some(), "without allowing plaintext");

	let listener = TcpListener::bind("127.0.0.1:0").unwrap();
	let port = listener.local_addr().unwrap().port();
	let greeting = thread::spawn(move || {
		let (mut stream, _) = listener.accept().unwrap();
		stream.write_all(b"220 fake ESMTP\r\n").unwrap();
		let mut line = String::new();
		BufReader::new(stream).read_line(&mut line).unwrap();
		line
	});
	let mailer = SmtpMailer::from_lookup(|name| match name {
		SMTP_URL_VAR => Some(format!("smtp://127.0.0.1:{port}/yimall.co")),
		SMTP_FROM_VAR => Some("hola@yimall.co".to_owned()),
		SMTP_ALLOW_PLAINTEXT_VAR => Some("true".to_owned()),
		_ => None,
	})
	.unwrap()
	.unwrap();
	let runtime = tokio::runtime::Runtime::new().unwrap();
	// The server hangs up after the greeting: only what it heard matters.
	let _ = runtime.block_on(mailer.send_text("ana@yimall.co", "Hola", "Hola".to_owned()));
	assert_eq!(greeting.join().unwrap().trim_end(), "EHLO yimall.co");
}
