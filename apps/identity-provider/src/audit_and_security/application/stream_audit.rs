//! Auxiliares de auditoría de streams compartidos por los casos de uso.

use super::ports::{AuditActor, StreamAuditEvent, StreamAuditKind, StreamAuditTrail};
use crate::audit_and_security::domain::{ClientId, StreamStatus};
use crate::shared_kernel::Timestamp;

/// Evento que corresponde a pasar a `status`.
pub(super) fn kind_for_status(status: StreamStatus) -> StreamAuditKind {
	match status {
		StreamStatus::Enabled => StreamAuditKind::Resumed,
		StreamStatus::Paused => StreamAuditKind::Paused,
		StreamStatus::Disabled => StreamAuditKind::Disabled,
	}
}

/// Emite un evento ya confirmada la operación. Un fallo del destino no
/// deshace nada: se registra sin datos (como el sumidero de alertas).
pub(super) async fn emit(
	trail: &dyn StreamAuditTrail,
	kind: StreamAuditKind,
	actor: AuditActor,
	client_id: &ClientId,
	at: Timestamp,
) {
	let event = StreamAuditEvent {
		kind,
		at,
		actor,
		client_id: client_id.clone(),
		jti: None,
	};
	if trail.record(event).await.is_err() {
		eprintln!("audit-and-security: no se pudo registrar un evento de auditoría de stream");
	}
}

/// Emite un evento de auditoría de un SET (lleva su `jti`, FR-069), con el
/// mismo criterio de [`emit`] ante un fallo del destino.
pub(super) async fn emit_set(
	trail: &dyn StreamAuditTrail,
	kind: StreamAuditKind,
	client_id: &ClientId,
	jti: &str,
	at: Timestamp,
) {
	let event = StreamAuditEvent {
		kind,
		at,
		actor: AuditActor::System,
		client_id: client_id.clone(),
		jti: Some(jti.to_owned()),
	};
	if trail.record(event).await.is_err() {
		eprintln!("audit-and-security: no se pudo registrar un evento de auditoría de SET");
	}
}

/// Como [`emit_set`], con un actor (p. ej. el cliente que reconoce un SET por
/// poll, FR-069).
pub(super) async fn emit_set_by(
	trail: &dyn StreamAuditTrail,
	kind: StreamAuditKind,
	actor: AuditActor,
	client_id: &ClientId,
	jti: &str,
	at: Timestamp,
) {
	let event = StreamAuditEvent {
		kind,
		at,
		actor,
		client_id: client_id.clone(),
		jti: Some(jti.to_owned()),
	};
	if trail.record(event).await.is_err() {
		eprintln!("audit-and-security: no se pudo registrar un evento de auditoría de SET");
	}
}
