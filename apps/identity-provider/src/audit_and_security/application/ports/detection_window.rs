//! Puerto de consulta de ventanas sobre la copia central, para las
//! detecciones de umbral (FR-009 a FR-011).

use async_trait::async_trait;

use crate::audit_and_security::domain::{
	ClientIp, DetectionWindow, EventType, OriginContext, Subject,
};
use crate::shared_kernel::DomainError;

/// Qué eventos cuentan como «inicio de sesión fallido»: los del contexto
/// `origin` cuyo tipo literal está en `types`. Lo fija la configuración
/// ([`DetectionRules`](crate::audit_and_security::application::DetectionRules)),
/// no este contexto.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EventSelector {
	pub origin: OriginContext,
	pub types: Vec<EventType>,
}

/// Conteos de una ventana: `failures` fallos y `distinct` elementos distintos
/// (cuentas para una IP; IP para una cuenta).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct WindowCount {
	pub failures: u64,
	pub distinct: u64,
}

/// Lectura de la copia central **dentro de la transacción de la ingesta**,
/// de modo que ve el evento recién guardado. Solo cuentan los fallos con
/// `sub` **y** `ip` conocidos (FR-010); los de la ventana cuentan con sus
/// extremos incluidos y por el instante en que ocurrieron (`occurred_at`).
#[async_trait]
pub trait DetectionWindowReader: Send {
	/// Fallos desde `ip` y cuentas (`sub`) distintas contra las que fueron.
	async fn failures_from_ip(
		&mut self,
		selector: &EventSelector,
		ip: &ClientIp,
		window: &DetectionWindow,
	) -> Result<WindowCount, DomainError>;

	/// Fallos contra `sub` e IP distintas desde las que fueron.
	async fn failures_against_account(
		&mut self,
		selector: &EventSelector,
		sub: &Subject,
		window: &DetectionWindow,
	) -> Result<WindowCount, DomainError>;
}
