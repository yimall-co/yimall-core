//! Adaptadores en memoria para pruebas y desarrollo.
//!
//! `InMemoryStore` guarda el estado tras un `Mutex` dentro de un `Arc`
//! (clonarlo comparte el estado) e implementa `UnitOfWork` y `KeyQueries`.
//! Una transacción toma un cerrojo asíncrono al empezar, escribe en un
//! *overlay* y lo aplica de una vez en `commit`; soltarla sin confirmar es el
//! *rollback*. Sin reglas de negocio: las invariantes de cada clave las
//! protege el agregado, y las que cruzan claves (`kid` único, una activa y
//! a lo sumo una siguiente por algoritmo) las comprueba este adaptador igual
//! que los índices únicos de PostgreSQL.

mod manual_clock;
mod store;
mod transaction;

pub use manual_clock::ManualClock;
pub use store::InMemoryStore;
