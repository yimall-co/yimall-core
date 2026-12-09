//! Capa «¿IP bloqueada?» para los endpoints protegidos (US-008, FR-025,
//! FR-028, FR-029).
//!
//! Es el borde que `authentication`, `authorization` y `client-registry`
//! aplicarían a sus endpoints de entrada (BR-009); este contexto solo la
//! ofrece: ningún otro contexto se modifica en T-03.

use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;

use axum::Json;
use axum::extract::{ConnectInfo, Request, State};
use axum::http::{HeaderValue, StatusCode, header};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use serde_json::json;

use crate::audit_and_security::application::ports::{BlockStatus, IpBlockQuery};
use crate::audit_and_security::domain::ClientIp;

/// Plazo de la consulta (FR-029).
pub const BLOCK_QUERY_TIMEOUT: Duration = Duration::from_secs(2);

/// Middleware (`axum::middleware::from_fn_with_state`): consulta la IP del
/// socket (decisión 4) y, si está bloqueada, responde 429 con `Retry-After`
/// igual a los segundos que faltan, **sin procesar la petición** (FR-028).
/// Ante un error, un plazo vencido (2 s) o una IP ilegible **falla abierto** y
/// lo registra sin la IP (FR-029).
pub async fn reject_blocked_ip(
	State(query): State<Arc<dyn IpBlockQuery>>,
	request: Request,
	next: Next,
) -> Response {
	let peer = request
		.extensions()
		.get::<ConnectInfo<SocketAddr>>()
		.map(|ConnectInfo(addr)| addr.ip());
	if let Some(peer) = peer
		&& let Some(retry_after_secs) = blocked_for(query.as_ref(), peer).await
	{
		return too_many_requests(retry_after_secs);
	}
	next.run(request).await
}

async fn blocked_for(query: &dyn IpBlockQuery, peer: std::net::IpAddr) -> Option<u64> {
	let Ok(ip) = ClientIp::parse(&peer.to_string()) else {
		eprintln!("audit-and-security: IP de origen ilegible; se atiende sin bloqueo");
		return None;
	};
	match tokio::time::timeout(BLOCK_QUERY_TIMEOUT, query.is_blocked(&ip)).await {
		Ok(Ok(BlockStatus::Blocked { retry_after_secs })) => Some(retry_after_secs.max(1)),
		Ok(Ok(BlockStatus::NotBlocked)) => None,
		Ok(Err(_)) | Err(_) => {
			eprintln!(
				"audit-and-security: falló la consulta «¿IP bloqueada?»; se atiende sin bloqueo"
			);
			None
		}
	}
}

fn too_many_requests(retry_after_secs: u64) -> Response {
	let mut response = (
		StatusCode::TOO_MANY_REQUESTS,
		Json(json!({
			"error": "too_many_requests",
			"error_description": "la IP está bloqueada temporalmente",
		})),
	)
		.into_response();
	if let Ok(value) = HeaderValue::from_str(&retry_after_secs.to_string()) {
		response.headers_mut().insert(header::RETRY_AFTER, value);
	}
	response
}
