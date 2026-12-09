//! Eventos de dominio de una clave (FR-037).

use crate::key_management::domain::{Actor, Algorithm, Kid};
use crate::shared_kernel::Timestamp;

/// Qué le pasó a la clave. Cada uno se proyecta a un evento de auditoría.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum KeyEventKind {
	Generated,
	Published,
	Activated,
	Retired,
	Expired,
	Revoked,
	Discarded,
}

/// Hecho inmutable del ciclo de vida de una clave. Sin material privado.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeyEvent {
	pub kind: KeyEventKind,
	pub kid: Kid,
	pub algorithm: Algorithm,
	pub occurred_at: Timestamp,
	pub actor: Actor,
}
