//! Auditoría del ciclo de vida (FR-037, US-013). Los eventos son inmutables,
//! se conservan indefinidamente (BR-010) y nunca llevan material privado.

mod event;
mod event_type;
mod log;

pub use event::AuditEvent;
pub use event_type::AuditEventType;
pub use log::AuditLog;
