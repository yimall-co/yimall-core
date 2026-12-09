//! Estado compartido del router: los casos de uso, en `Arc`.

use std::sync::Arc;

use crate::key_management::application::{
	AdminKeyQueries, DiscoveryComposer, PublishedJwks, RevokeKey, RotateAlgorithm,
};

/// Casos de uso del router público y límite de cuerpo. Clonarlo es barato.
#[derive(Clone)]
pub struct KeyHttpState {
	pub jwks: Arc<PublishedJwks>,
	pub discovery: Arc<DiscoveryComposer>,
	/// Consultas de la API de administración (FR-034, FR-035).
	pub admin_queries: Arc<AdminKeyQueries>,
	/// Rotación manual (FR-015).
	pub rotate: Arc<RotateAlgorithm>,
	/// Revocación por compromiso (FR-017..FR-019).
	pub revoke: Arc<RevokeKey>,
	/// Tamaño máximo del cuerpo de una solicitud, en bytes.
	pub max_body_bytes: usize,
}
