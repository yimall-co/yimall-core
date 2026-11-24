//! Lado de lectura (CQRS ligero): puerto `ClientQueries` y los DTOs que
//! devuelve. Nunca expone agregados ni secretos (NFR-002).

mod client_queries;
mod dto;

pub use client_queries::ClientQueries;
pub use dto::{AuditEventView, ClientDetail, ClientMetadataView, ClientSummary, EncryptionView};
