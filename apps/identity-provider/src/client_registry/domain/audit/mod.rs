//! Auditoría del ciclo de vida (FR-087…FR-089, NFR-003, NFR-005).
//!
//! - `AuditEvent` es inmutable y nunca lleva secretos, hashes ni tokens.
//! - Se construye desde los eventos de dominio de `Client` y de
//!   `InitialAccessToken`.
//! - `AuditLog` es el puerto de escritura: solo añade (append-only).

mod event;
mod event_type;
mod log;
mod subject;

pub use event::AuditEvent;
pub use event_type::AuditEventType;
pub use log::AuditLog;
pub use subject::AuditSubject;
