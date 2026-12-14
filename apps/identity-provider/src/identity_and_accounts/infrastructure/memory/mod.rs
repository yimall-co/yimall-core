//! Adaptadores en memoria para pruebas y desarrollo.
//!
//! `InMemoryStore` guarda el estado tras un `Arc` (clonarlo comparte el
//! estado) e implementa `UnitOfWork`. Una transacción toma un cerrojo
//! asíncrono al empezar; soltarla sin confirmar es el *rollback*.

mod manual_clock;
mod repositories;
mod store;

pub use manual_clock::ManualClock;
pub use store::InMemoryStore;
