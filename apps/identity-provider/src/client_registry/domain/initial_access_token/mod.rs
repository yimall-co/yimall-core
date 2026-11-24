//! Agregado `InitialAccessToken`: autorización de un solo uso, emitida por
//! el administrador, para registrar un cliente con `client_credentials`
//! (BR-003, BR-004).
//!
//! El dominio solo conoce el **hash** del token (NFR-009). Los eventos
//! (`InitialAccessTokenEvent`) los extrae la aplicación con
//! `InitialAccessToken::pull_events` y nunca llevan el valor del token
//! (NFR-003). `InitialAccessTokenRepository` es el puerto de escritura.

mod aggregate;
mod event;
mod id;
mod repository;
#[cfg(test)]
mod restore_tests;

pub use aggregate::{
	INITIAL_ACCESS_TOKEN_TTL_SECS, InitialAccessToken, InitialAccessTokenSnapshot,
};
pub use event::InitialAccessTokenEvent;
pub use id::InitialAccessTokenId;
pub use repository::InitialAccessTokenRepository;
