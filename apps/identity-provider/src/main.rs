//! Punto de entrada del Identity Provider: lee la configuración y sirve.
//! El cableado vive en `identity_provider::app`.

use std::process::ExitCode;

use identity_provider::app::serve;
use identity_provider::client_registry::infrastructure::config::AppConfig;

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
	let config = match AppConfig::from_env() {
		Ok(config) => config,
		Err(error) => {
			eprintln!("identity-provider: configuración inválida: {error}");
			return ExitCode::FAILURE;
		}
	};
	match serve(config).await {
		Ok(()) => ExitCode::SUCCESS,
		Err(error) => {
			eprintln!("identity-provider: {error}");
			ExitCode::FAILURE
		}
	}
}
