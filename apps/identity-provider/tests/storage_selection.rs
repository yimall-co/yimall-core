//! T6: selección del almacenamiento en el composition root según
//! `IDP_DATABASE_URL`. No necesita base de datos: solo comprueba la rama en
//! memoria y el fallo del arranque con una base inalcanzable.

mod common;

use std::time::Duration;

use identity_provider::app::Adapters;
use identity_provider::client_registry::infrastructure::config::AppConfig;
use identity_provider::client_registry::infrastructure::postgres::{
	PoolSettings, StorageInitError,
};

fn config(database_url: Option<&str>) -> AppConfig {
	let mut config = common::http::app_config(64 * 1024);
	config.database_url = database_url.map(str::to_owned);
	config
}

// sin IDP_DATABASE_URL: adaptador en memoria, funcional
#[tokio::test]
async fn without_a_database_url_the_storage_is_in_memory() {
	let adapters = Adapters::from_config(&config(None))
		.await
		.expect("en memoria no falla");
	let tx = adapters.unit_of_work.begin().await.expect("transacción");
	drop(tx);
	assert!(adapters.queries.list_clients().await.unwrap().is_empty());
}

// con IDP_DATABASE_URL inalcanzable el arranque falla (no cae a memoria en
// silencio) y el error no filtra la contraseña (NFR-003)
#[tokio::test]
async fn an_unreachable_database_fails_the_startup_without_leaking_the_password() {
	let settings = PoolSettings {
		max_size: 1,
		connection_timeout: Duration::from_millis(300),
	};
	let result = Adapters::from_config_with(
		&config(Some("postgres://idp:clave-secreta@127.0.0.1:1/idp")),
		settings,
	)
	.await;
	let Err(error) = result else {
		panic!("debía fallar el arranque");
	};
	assert!(matches!(error, StorageInitError::Connect(_)));
	assert!(!error.to_string().contains("clave-secreta"));
}

#[tokio::test]
async fn an_invalid_database_url_fails_the_startup() {
	let result = Adapters::from_config(&config(Some("postgres://[no-valida"))).await;
	assert!(matches!(result, Err(StorageInitError::InvalidUrl)));
}
