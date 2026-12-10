//! Adaptadores en memoria para pruebas y desarrollo.
//!
//! `InMemoryStore` guarda el estado tras un `Mutex` dentro de un `Arc`
//! (clonarlo comparte el estado) e implementa `UnitOfWork` y
//! `CentralEventQueries`. Una transacción toma un cerrojo asíncrono al
//! empezar, escribe en un *overlay* y lo aplica de una vez en `commit`;
//! soltarla sin confirmar es el *rollback*. Sin reglas de negocio.

mod doubles;
mod manual_clock;
mod store;
mod transaction;

pub use doubles::{RecordingAuditTrail, RecordingSetIssuer};
pub use manual_clock::ManualClock;
pub use store::InMemoryStore;
