//! Adaptadores en memoria para pruebas y desarrollo (D-2).
//!
//! `InMemoryStore` guarda todo el estado tras un `Mutex` dentro de un `Arc`
//! (clonarlo comparte el estado) e implementa `UnitOfWork` y
//! `ClientQueries`. Una transacción toma un cerrojo asíncrono
//! (`tokio::sync::Mutex`) al empezar, escribe en un *overlay* y lo aplica de
//! una vez en `commit`; soltarla sin confirmar es el *rollback*. Sin reglas de negocio: las invariantes las protegen los
//! agregados.

mod event_publisher;
mod manual_clock;
mod store;
#[cfg(test)]
mod tests;
mod transaction;

pub use event_publisher::InMemoryEventPublisher;
pub use manual_clock::ManualClock;
pub use store::InMemoryStore;
