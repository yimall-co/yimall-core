//! Arranque de `key-management` desde el composition root, con almacenamiento
//! en memoria: la custodia según `IDP_KEY_MASTER_KEY` (US-001, US-012,
//! FR-033). No necesita base de datos.

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use identity_provider::app::{KeyManagement, KeyManagementAdapters};
use identity_provider::key_management::application::{BootstrapOutcome, DegradedReason};
use identity_provider::key_management::domain::{Algorithm, KeyStatus};
use identity_provider::key_management::infrastructure::config::{
	KeyManagementConfig, MASTER_KEY_VAR,
};

fn config(value: Option<String>) -> KeyManagementConfig {
	KeyManagementConfig::from_lookup(move |name| {
		(name == MASTER_KEY_VAR).then(|| value.clone()).flatten()
	})
}

async fn start(value: Option<String>) -> KeyManagement {
	let config = config(value);
	KeyManagement::start(KeyManagementAdapters::in_memory(&config))
		.await
		.expect("el arranque no falla")
}

// US-001: con la clave maestra válida hay una activa por algoritmo
#[tokio::test(flavor = "multi_thread")]
async fn a_valid_master_key_boots_one_active_key_per_algorithm() {
	let km = start(Some(STANDARD.encode([7_u8; 32]))).await;
	let BootstrapOutcome::Ready { generated } = &km.outcome else {
		panic!("se esperaba Ready: {:?}", km.outcome);
	};
	assert_eq!(generated.len(), 5);
	let keys = km.inventory.keys().await.unwrap();
	assert_eq!(keys.len(), 5);
	for algorithm in Algorithm::ALL {
		let key = km
			.inventory
			.active_key(algorithm)
			.await
			.unwrap()
			.expect("activa");
		assert_eq!(key.status, KeyStatus::Active);
		assert_eq!(key.key_use, algorithm.key_use());
	}
	assert_eq!(km.inventory.audit_events().await.unwrap().len(), 10);
}

// FR-033: sin clave maestra, o inválida, arranca sin generar nada
#[tokio::test(flavor = "multi_thread")]
async fn a_missing_or_invalid_master_key_boots_in_degraded_mode() {
	for (value, reason) in [
		(None, DegradedReason::MasterKeyMissing),
		(Some(String::new()), DegradedReason::MasterKeyMissing),
		(
			Some("no-es-base64-***".to_owned()),
			DegradedReason::MasterKeyInvalid,
		),
		(
			Some(STANDARD.encode([1_u8; 16])),
			DegradedReason::MasterKeyInvalid,
		),
	] {
		let km = start(value).await;
		assert_eq!(km.outcome, BootstrapOutcome::Degraded(reason));
		assert!(km.inventory.keys().await.unwrap().is_empty());
		assert!(km.inventory.audit_events().await.unwrap().is_empty());
		assert!(km.custody_summary().contains("modo degradado"));
	}
}

// FR-032 / NFR-001: el inventario y todo lo que se imprime carecen de material
#[tokio::test(flavor = "multi_thread")]
async fn the_inventory_and_the_debug_output_never_expose_private_material() {
	let raw = STANDARD.encode([7_u8; 32]);
	let cfg = config(Some(raw.clone()));
	assert!(!format!("{cfg:?}").contains(&raw));
	let km = start(Some(raw.clone())).await;
	let keys = km.inventory.keys().await.unwrap();
	for key in &keys {
		let jwk = key.public_jwk.to_json();
		for private in ["d", "p", "q", "dp", "dq", "qi"] {
			assert!(jwk.get(private).is_none(), "{:?} {private}", key.algorithm);
		}
	}
	let rendered = format!("{:?} {:?} {}", km.outcome, keys, km.custody_summary());
	assert!(!rendered.contains(&raw));
}
