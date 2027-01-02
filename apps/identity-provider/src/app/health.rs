//! Rutas de salud para el orquestador y el proxy (OP-003, OP-004). No llevan
//! datos del servicio: solo dicen si puede atender.

use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use axum::extract::State;
use axum::http::StatusCode;
use axum::routing::get;
use axum::{Json, Router, middleware};
use serde_json::{Value, json};

use crate::audit_and_security::interface::http::security_headers::{
	apply_common_headers, no_store,
};
use crate::client_registry::infrastructure::postgres::PgPool;

/// Plazo de la comprobación (OP-004).
const READINESS_TIMEOUT: Duration = Duration::from_secs(2);

/// Dice si el almacenamiento contesta.
#[async_trait]
pub trait StorageProbe: Send + Sync {
	async fn responds(&self) -> bool;
}

/// La memoria del proceso siempre contesta.
pub struct InMemoryProbe;

#[async_trait]
impl StorageProbe for InMemoryProbe {
	async fn responds(&self) -> bool {
		true
	}
}

#[async_trait]
impl StorageProbe for PgPool {
	async fn responds(&self) -> bool {
		self.ping().await
	}
}

pub fn health_router(probe: Arc<dyn StorageProbe>) -> Router {
	Router::new()
		.route("/health/live", get(live))
		.route("/health/ready", get(ready))
		.with_state(probe)
		.layer(middleware::map_response(no_store))
		.layer(middleware::map_response(apply_common_headers))
}

async fn live() -> Json<Value> {
	Json(json!({ "status": "ok" }))
}

async fn ready(State(probe): State<Arc<dyn StorageProbe>>) -> (StatusCode, Json<Value>) {
	match tokio::time::timeout(READINESS_TIMEOUT, probe.responds()).await {
		Ok(true) => (StatusCode::OK, Json(json!({ "status": "ok" }))),
		Ok(false) | Err(_) => (
			StatusCode::SERVICE_UNAVAILABLE,
			Json(json!({ "status": "unavailable" })),
		),
	}
}
