//! Estado compartido del router: los casos de uso, en `Arc`.

use std::sync::Arc;

use crate::audit_and_security::application::{
	ListIpBlocks, QueryAlerts, QueryCentralEvents, UnblockIp,
};

/// Casos de uso del router y límite de cuerpo. Clonarlo es barato.
#[derive(Clone)]
pub struct AuditHttpState {
	/// Consulta unificada de la copia central (US-002).
	pub query_events: Arc<QueryCentralEvents>,
	/// Consulta de alertas (US-006).
	pub query_alerts: Arc<QueryAlerts>,
	/// Listado de bloqueos de IP (US-009).
	pub list_ip_blocks: Arc<ListIpBlocks>,
	/// Desbloqueo de una IP (US-009).
	pub unblock_ip: Arc<UnblockIp>,
	/// Tamaño máximo del cuerpo de una solicitud, en bytes.
	pub max_body_bytes: usize,
}
