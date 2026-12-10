//! Estado compartido del router: los casos de uso, en `Arc`.

use std::sync::Arc;

use crate::audit_and_security::application::{
	DisableStream, ListIpBlocks, ManageClientStream, PollSets, QueryAlerts, QueryAuditEvents,
	QueryCentralEvents, QueryStream, TransmitterMetadata, UnblockIp,
};

/// Casos de uso del router y límite de cuerpo. Clonarlo es barato.
#[derive(Clone)]
pub struct AuditHttpState {
	/// Consulta unificada de la copia central (US-002).
	pub query_events: Arc<QueryCentralEvents>,
	/// Consulta de alertas (US-006).
	pub query_alerts: Arc<QueryAlerts>,
	/// Consulta de la auditoría propia, que se audita a sí misma (US-022).
	pub query_audit: Arc<QueryAuditEvents>,
	/// Listado de bloqueos de IP (US-009).
	pub list_ip_blocks: Arc<ListIpBlocks>,
	/// Desbloqueo de una IP (US-009).
	pub unblock_ip: Arc<UnblockIp>,
	/// Gestión del stream por el cliente receptor (US-012).
	pub manage_stream: Arc<ManageClientStream>,
	/// Poll de SETs por el cliente receptor (US-020).
	pub poll_sets: Arc<PollSets>,
	/// Consulta del stream de un cliente por el administrador (US-013).
	pub query_stream: Arc<QueryStream>,
	/// Deshabilitación de un stream por el administrador (US-013).
	pub disable_stream: Arc<DisableStream>,
	/// Metadatos del transmisor, si están configurados: aportan `iss` y el
	/// endpoint de poll a la configuración del stream.
	pub transmitter: Option<Arc<TransmitterMetadata>>,
	/// Tamaño máximo del cuerpo de una solicitud, en bytes.
	pub max_body_bytes: usize,
}
