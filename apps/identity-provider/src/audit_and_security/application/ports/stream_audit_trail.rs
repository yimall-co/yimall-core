//! Puerto de auditoría de streams (FR-068, FR-069). **Provisional**: la
//! auditoría propia completa (tabla, consulta, inmutabilidad) es T-07; aquí
//! solo se emiten los eventos de stream a este puerto.

use async_trait::async_trait;

use crate::audit_and_security::domain::{AdministratorId, ClientId};
use crate::shared_kernel::{DomainError, Timestamp};

/// Qué ocurrió con el stream (FR-068).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StreamAuditKind {
	Created,
	Updated,
	Deleted,
	/// Pasó a `paused` (por el cliente o por la suspensión de su cliente).
	Paused,
	/// Volvió a `enabled`.
	Resumed,
	/// Pasó a `disabled` (por el cliente o el administrador).
	Disabled,
	/// Se pidió un SET de verificación.
	Verified,
	/// Un SET generado se descartó porque el stream del destinatario no
	/// estaba `enabled` (FR-064, FR-070).
	SetDiscardedStreamNotEnabled,
	/// Un SET se descartó al agotar los reintentos de emisión: no se logró
	/// firmarlo en 24 horas (FR-068, BR-025).
	SetDiscardedEmissionExhausted,
	/// Push confirmado por el receptor con 202 (FR-058, FR-068).
	SetPushDelivered,
	/// El cliente reconoció un SET por poll (FR-061, FR-068).
	SetPollAcknowledged,
	/// SET push sin confirmar a las 24 horas: descartado (FR-060).
	SetDiscardedPushWindow,
	/// SET poll sin reconocer a los 7 días: descartado (FR-062).
	SetDiscardedPollWindow,
	/// El cliente informó por poll que no pudo procesar un SET (`setErrs`,
	/// RFC 8936). Solo el `jti`: ni el código ni la descripción libre.
	SetReceiverError,
}

/// Quién lo hizo (FR-069): el cliente, el administrador o el contexto que
/// avisa. Sin secretos ni valores de tokens.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AuditActor {
	Client(ClientId),
	Administrator(AdministratorId),
	/// Contexto que avisa (p. ej. `client-registry`).
	Context(&'static str),
	/// Ningún actor: lo decidió el propio servicio (descartes automáticos de
	/// SETs). FR-069 pide actor solo cuando lo hay.
	System,
}

/// Evento de auditoría de un stream. El objeto afectado es el `client_id` y,
/// en los eventos de un SET, también su `jti` (FR-069).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StreamAuditEvent {
	pub kind: StreamAuditKind,
	pub at: Timestamp,
	pub actor: AuditActor,
	pub client_id: ClientId,
	/// `jti` del SET afectado, si el evento es de un SET.
	pub jti: Option<String>,
}

/// Destino de los eventos de auditoría de stream. Se invoca **después** de
/// confirmar la operación; un error no la deshace (ver doc de T-04).
#[async_trait]
pub trait StreamAuditTrail: Send + Sync {
	async fn record(&self, event: StreamAuditEvent) -> Result<(), DomainError>;
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn the_port_is_object_safe_and_thread_safe() {
		fn assert_send_sync<T: Send + Sync + ?Sized>() {}
		assert_send_sync::<dyn StreamAuditTrail>();
	}
}
