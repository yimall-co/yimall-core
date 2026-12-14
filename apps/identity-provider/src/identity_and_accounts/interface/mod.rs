//! Adaptadores primarios de `identity-and-accounts`.
//!
//! - HTTP (axum), en [`http`]: el router con las cabeceras comunes y
//!   `no-store` y las rutas del alta (T-02); el resto llega con las tareas
//!   siguientes.

pub mod http;
