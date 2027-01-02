//! Punto de entrada del Identity Provider: lee la configuración y sirve, o
//! define al primer administrador (`grant-first-admin <correo>`, FR-065).
//! El cableado vive en `identity_provider::app`.

use std::process::ExitCode;

use identity_provider::app::{LogConfig, check_database_url, grant_first_admin, init_logs, serve};
use identity_provider::client_registry::infrastructure::config::{
	AppConfig, ContextDatabases, DatabaseContext,
};

const USAGE: &str = "uso: identity-provider [grant-first-admin <correo>]";

#[tokio::main]
async fn main() -> ExitCode {
	// Desarrollo local: `.env.local` aporta variables que aún no estén en el
	// entorno (las del proceso mandan). Si no existe, se ignora sin ruido.
	if let Err(error) = dotenvy::from_filename(".env.local")
		&& !error.not_found()
	{
		eprintln!("identity-provider: no se pudo leer .env.local: {error}");
		return ExitCode::FAILURE;
	}
	let logs = LogConfig::from_lookup(|name| std::env::var(name).ok()).and_then(init_logs);
	if let Err(error) = logs {
		eprintln!("identity-provider: {error}");
		return ExitCode::FAILURE;
	}
	let arguments: Vec<String> = std::env::args().skip(1).collect();
	match arguments.as_slice() {
		[] => {}
		[command, email] if command == "grant-first-admin" => return first_admin(email).await,
		_ => {
			eprintln!("{USAGE}");
			return ExitCode::from(2);
		}
	}
	let config = match AppConfig::from_env() {
		Ok(config) => config,
		Err(error) => {
			tracing::error!("configuración inválida: {error}");
			return ExitCode::FAILURE;
		}
	};
	match serve(config).await {
		Ok(()) => ExitCode::SUCCESS,
		Err(error) => {
			tracing::error!("el servicio terminó: {error}");
			ExitCode::FAILURE
		}
	}
}

/// No necesita el resto de la configuración (TLS, emisor): solo la base.
async fn first_admin(email: &str) -> ExitCode {
	let lookup = |name: &str| std::env::var(name).ok();
	let databases = match ContextDatabases::from_lookup(lookup) {
		Ok(databases) => databases,
		Err(error) => {
			eprintln!("identity-provider: configuración inválida: {error}");
			return ExitCode::FAILURE;
		}
	};
	let database_url = databases
		.url_of(DatabaseContext::IdentityAndAccounts)
		.map(str::to_owned)
		.or_else(|| lookup("IDP_DATABASE_URL").filter(|url| !url.trim().is_empty()));
	if let Some(Err(error)) = database_url
		.as_deref()
		.map(|url| check_database_url(url, lookup))
	{
		eprintln!("identity-provider: {error}");
		return ExitCode::FAILURE;
	}
	match grant_first_admin(database_url.as_deref(), email).await {
		Ok(sub) => {
			println!("identity-provider: la cuenta {sub} es el primer administrador");
			ExitCode::SUCCESS
		}
		Err(error) => {
			eprintln!("identity-provider: {error}");
			ExitCode::FAILURE
		}
	}
}
