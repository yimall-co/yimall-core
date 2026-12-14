//! Puerto de comprobación de contraseñas filtradas (BR-010 de
//! `authentication`, FR-082).

use async_trait::async_trait;
use thiserror::Error;

use crate::identity_and_accounts::domain::CandidatePassword;

/// La comprobación no pudo dar una respuesta. La aplicación falla cerrado.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
#[error("la comprobación de contraseñas filtradas no está disponible")]
pub struct LeakedCheckUnavailable;

/// Decide si una contraseña aparece en una lista de contraseñas filtradas.
///
/// Hoy lo implementa una lista local estática (decisión 3 del ODD). Un
/// adaptador futuro puede consultar la API de k-anonymity y recurrir a la
/// lista local tras 2 segundos (FR-082) sin cambiar este puerto.
#[async_trait]
pub trait LeakedPasswordCheck: Send + Sync {
	async fn is_leaked(&self, password: &CandidatePassword)
	-> Result<bool, LeakedCheckUnavailable>;
}
