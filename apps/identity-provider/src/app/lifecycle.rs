//! Arranque y apagado del proceso (OP-001, OP-002).

use std::future::Future;
use std::io;
use std::net::SocketAddr;
use std::time::Duration;

use axum_server::Handle;
use thiserror::Error;
use url::Url;

use crate::client_registry::infrastructure::config::{AppConfig, DatabaseContext};
use crate::smtp::SMTP_URL_VAR;

/// `true` admite arrancar sin base de datos ni correo, y una base sin TLS. Solo para desarrollo.
pub const DEV_MODE_VAR: &str = "IDP_DEV_MODE";

/// Cuánto se esperan las peticiones en curso (OP-002).
pub const DRAIN_TIMEOUT: Duration = Duration::from_secs(20);
/// Cuánto se esperan después las tareas periódicas (OP-002).
pub(super) const TASKS_TIMEOUT: Duration = Duration::from_secs(5);

/// Falta algo sin lo que el servicio pierde datos o deja usuarios sin correo.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum EnvironmentError {
	#[error("falta {0}; solo es opcional en desarrollo, con {DEV_MODE_VAR}=true")]
	Missing(&'static str),
	#[error(
		"la conexión a la base de datos no exige TLS: añade sslmode=require (o verify-ca, \
		 verify-full) a su URL; en desarrollo se admite con {DEV_MODE_VAR}=true"
	)]
	DatabasePlaintext,
	#[error("{DEV_MODE_VAR} debe ser true o false")]
	DevMode,
}

/// OP-001: olvidar una variable en producción no puede acabar en un servicio
/// que guarda las cuentas en memoria o que no envía los códigos. OP-005: ni en
/// una conexión a la base que viaje en claro.
pub fn check_environment(
	config: &AppConfig,
	lookup: impl Fn(&str) -> Option<String>,
) -> Result<(), EnvironmentError> {
	if dev_mode(&lookup)? {
		return Ok(());
	}
	for context in DatabaseContext::ALL {
		let url = config
			.database_url_of(context)
			.ok_or(EnvironmentError::Missing("IDP_DATABASE_URL"))?;
		if !requires_tls(url) {
			return Err(EnvironmentError::DatabasePlaintext);
		}
	}
	match lookup(SMTP_URL_VAR) {
		Some(url) if !url.trim().is_empty() => Ok(()),
		_ => Err(EnvironmentError::Missing(SMTP_URL_VAR)),
	}
}

/// OP-005, para una sola conexión: la de `grant-first-admin`.
pub fn check_database_url(
	url: &str,
	lookup: impl Fn(&str) -> Option<String>,
) -> Result<(), EnvironmentError> {
	if dev_mode(&lookup)? || requires_tls(url) {
		Ok(())
	} else {
		Err(EnvironmentError::DatabasePlaintext)
	}
}

fn dev_mode(lookup: &impl Fn(&str) -> Option<String>) -> Result<bool, EnvironmentError> {
	match lookup(DEV_MODE_VAR).as_deref().map(str::trim) {
		None | Some("" | "false") => Ok(false),
		Some("true") => Ok(true),
		Some(_) => Err(EnvironmentError::DevMode),
	}
}

/// Sin `sslmode`, el controlador intenta TLS y sigue en claro si no lo hay.
fn requires_tls(url: &str) -> bool {
	let Ok(url) = Url::parse(url) else {
		return false;
	};
	let mut modes = url
		.query_pairs()
		.filter(|(name, _)| matches!(name.as_ref(), "sslmode" | "ssl-mode"))
		.map(|(_, mode)| matches!(mode.as_ref(), "require" | "verify-ca" | "verify-full"))
		.peekable();
	modes.peek().is_some() && modes.all(|secure| secure)
}

/// Registra ya la escucha de la señal de terminación y devuelve la espera.
/// Registrarla al principio evita perder la que llegue durante el arranque:
/// como PID 1 de un contenedor, el proceso ignora `SIGTERM` sin un manejador.
pub(super) fn termination_signal() -> io::Result<impl Future<Output = ()> + Send + 'static> {
	#[cfg(unix)]
	let mut terminate = tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())?;
	#[cfg(unix)]
	let mut interrupt = tokio::signal::unix::signal(tokio::signal::unix::SignalKind::interrupt())?;
	#[cfg(windows)]
	let mut interrupt = tokio::signal::windows::ctrl_c()?;
	Ok(async move {
		#[cfg(unix)]
		tokio::select! {
			_ = terminate.recv() => {}
			_ = interrupt.recv() => {}
		}
		#[cfg(windows)]
		interrupt.recv().await;
	})
}

/// Cuando `signal` termina, el servidor de `handle` deja de aceptar conexiones
/// y espera las peticiones en curso hasta `timeout`.
pub fn drain_on(
	signal: impl Future<Output = ()> + Send + 'static,
	handle: Handle<SocketAddr>,
	timeout: Duration,
) {
	tokio::spawn(async move {
		signal.await;
		tracing::info!("señal de terminación recibida; se apaga en orden");
		handle.graceful_shutdown(Some(timeout));
	});
}

#[cfg(test)]
mod tests {
	use super::*;

	fn check(variables: &[(&str, &str)]) -> Result<(), EnvironmentError> {
		let lookup = |name: &str| {
			variables
				.iter()
				.chain(&[
					("IDP_TLS_CERT_PATH", "cert.pem"),
					("IDP_TLS_KEY_PATH", "key.pem"),
					(
						"IDP_REGISTRATION_ENDPOINT",
						"https://idp.yimall.co/register",
					),
				])
				.find(|(variable, _)| *variable == name)
				.map(|(_, value)| (*value).to_owned())
		};
		check_environment(&AppConfig::from_lookup(lookup).unwrap(), lookup)
	}

	const DATABASE: (&str, &str) = ("IDP_DATABASE_URL", "postgres://db/idp?sslmode=require");
	const SMTP: (&str, &str) = (SMTP_URL_VAR, "smtps://mail");

	#[test]
	fn op001_the_database_and_the_mail_server_are_required() {
		assert_eq!(check(&[DATABASE, SMTP]), Ok(()));
		assert_eq!(check(&[DATABASE, SMTP, (DEV_MODE_VAR, "false")]), Ok(()));
		let missing = |variable| Err(EnvironmentError::Missing(variable));
		assert_eq!(check(&[SMTP]), missing("IDP_DATABASE_URL"));
		assert_eq!(check(&[DATABASE]), missing(SMTP_URL_VAR));
		assert_eq!(
			check(&[DATABASE, (SMTP_URL_VAR, " ")]),
			missing(SMTP_URL_VAR)
		);
		// La URL de un contexto no sirve a los demás.
		let only_one = ("IDP_DATABASE_URL_AUTHENTICATION", DATABASE.1);
		assert_eq!(check(&[only_one, SMTP]), missing("IDP_DATABASE_URL"));
	}

	#[test]
	fn op001_a_url_for_every_context_makes_the_general_one_unnecessary() {
		let mut variables: Vec<_> = DatabaseContext::ALL
			.map(|context| (context.url_variable(), DATABASE.1))
			.to_vec();
		variables.push(SMTP);
		assert_eq!(check(&variables), Ok(()));
	}

	#[test]
	fn op005_every_database_connection_must_require_tls() {
		for (query, expected) in [
			("?sslmode=require", Ok(())),
			("?sslmode=verify-ca", Ok(())),
			("?sslmode=verify-full&sslrootcert=/ca.pem", Ok(())),
			("", Err(EnvironmentError::DatabasePlaintext)),
			("?sslmode=prefer", Err(EnvironmentError::DatabasePlaintext)),
			("?sslmode=disable", Err(EnvironmentError::DatabasePlaintext)),
			(
				"?sslmode=require&sslmode=disable",
				Err(EnvironmentError::DatabasePlaintext),
			),
		] {
			let url = format!("postgres://db/idp{query}");
			assert_eq!(
				check(&[("IDP_DATABASE_URL", &url), SMTP]),
				expected,
				"{query}"
			);
			assert_eq!(check_database_url(&url, |_| None), expected, "{query}");
			let one_context = ("IDP_DATABASE_URL_AUTHORIZATION", url.as_str());
			assert_eq!(check(&[DATABASE, one_context, SMTP]), expected, "{query}");
		}
	}

	#[test]
	fn op001_op005_only_an_explicit_development_mode_makes_them_optional() {
		assert_eq!(check(&[(DEV_MODE_VAR, "true")]), Ok(()));
		let plain = ("IDP_DATABASE_URL", "postgres://db/idp");
		assert_eq!(check(&[(DEV_MODE_VAR, "true"), plain]), Ok(()));
		assert_eq!(
			check(&[(DEV_MODE_VAR, "1")]),
			Err(EnvironmentError::DevMode)
		);
	}
}
