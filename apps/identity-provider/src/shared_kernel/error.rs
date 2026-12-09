//! Errores de dominio por categoría.
//!
//! Un único adaptador del borde traduce estas categorías a códigos de
//! transporte (HTTP); el dominio nunca conoce esos códigos.

use thiserror::Error;

/// Subtipo de un `DomainError::InvalidArgument`, tomado de los errores
/// de registro de la RFC 7591 (sección 3.2.2).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ArgumentKind {
	InvalidClientMetadata,
	InvalidRedirectUri,
	InvalidSoftwareStatement,
	/// Una clave criptográfica, su `kid` o su algoritmo no son válidos
	/// (contexto `key-management`).
	InvalidKey,
}

/// Categorías de error de dominio.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum DomainError {
	/// Un dato de entrada incumple una regla de validación.
	#[error("invalid argument ({kind:?}): {detail}")]
	InvalidArgument { kind: ArgumentKind, detail: String },
	/// El recurso pedido no existe.
	#[error("not found: {detail}")]
	NotFound { detail: String },
	/// La operación choca con el estado actual del recurso.
	#[error("conflict: {detail}")]
	Conflict { detail: String },
	/// La operación no está permitida para quien la pide.
	#[error("forbidden: {detail}")]
	Forbidden { detail: String },
	/// La credencial presentada falta o no es válida.
	#[error("unauthenticated: {detail}")]
	Unauthenticated { detail: String },
	/// Se superó un límite de uso; reintentar tras `retry_after_secs`.
	#[error("rate limited: retry after {retry_after_secs}s")]
	RateLimited { retry_after_secs: u64 },
	/// Falló un recurso del que depende la operación (p. ej. almacenamiento).
	#[error("unavailable: {detail}")]
	Unavailable { detail: String },
}

impl DomainError {
	pub fn invalid_client_metadata(detail: impl Into<String>) -> Self {
		Self::invalid_argument(ArgumentKind::InvalidClientMetadata, detail)
	}

	pub fn invalid_redirect_uri(detail: impl Into<String>) -> Self {
		Self::invalid_argument(ArgumentKind::InvalidRedirectUri, detail)
	}

	pub fn invalid_software_statement(detail: impl Into<String>) -> Self {
		Self::invalid_argument(ArgumentKind::InvalidSoftwareStatement, detail)
	}

	pub fn invalid_key(detail: impl Into<String>) -> Self {
		Self::invalid_argument(ArgumentKind::InvalidKey, detail)
	}

	pub fn invalid_argument(kind: ArgumentKind, detail: impl Into<String>) -> Self {
		Self::InvalidArgument {
			kind,
			detail: detail.into(),
		}
	}

	pub fn not_found(detail: impl Into<String>) -> Self {
		Self::NotFound {
			detail: detail.into(),
		}
	}

	pub fn conflict(detail: impl Into<String>) -> Self {
		Self::Conflict {
			detail: detail.into(),
		}
	}

	pub fn forbidden(detail: impl Into<String>) -> Self {
		Self::Forbidden {
			detail: detail.into(),
		}
	}

	pub fn unauthenticated(detail: impl Into<String>) -> Self {
		Self::Unauthenticated {
			detail: detail.into(),
		}
	}

	pub fn unavailable(detail: impl Into<String>) -> Self {
		Self::Unavailable {
			detail: detail.into(),
		}
	}

	/// Subtipo cuando el error es `InvalidArgument`; `None` en otro caso.
	pub fn argument_kind(&self) -> Option<ArgumentKind> {
		match self {
			Self::InvalidArgument { kind, .. } => Some(*kind),
			_ => None,
		}
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn invalid_argument_carries_kind_and_detail() {
		let error = DomainError::invalid_client_metadata("grant_types inválido");
		assert_eq!(
			error,
			DomainError::InvalidArgument {
				kind: ArgumentKind::InvalidClientMetadata,
				detail: "grant_types inválido".to_string(),
			}
		);
	}

	#[test]
	fn helpers_build_each_argument_kind() {
		assert_eq!(
			DomainError::invalid_redirect_uri("x").argument_kind(),
			Some(ArgumentKind::InvalidRedirectUri)
		);
		assert_eq!(
			DomainError::invalid_software_statement("x").argument_kind(),
			Some(ArgumentKind::InvalidSoftwareStatement)
		);
		assert_eq!(
			DomainError::invalid_client_metadata("x").argument_kind(),
			Some(ArgumentKind::InvalidClientMetadata)
		);
		assert_eq!(
			DomainError::invalid_key("x").argument_kind(),
			Some(ArgumentKind::InvalidKey)
		);
	}

	#[test]
	fn non_argument_errors_have_no_argument_kind() {
		assert_eq!(DomainError::not_found("x").argument_kind(), None);
		assert_eq!(DomainError::conflict("x").argument_kind(), None);
		assert_eq!(DomainError::forbidden("x").argument_kind(), None);
		assert_eq!(DomainError::unauthenticated("x").argument_kind(), None);
		assert_eq!(DomainError::unavailable("x").argument_kind(), None);
		assert_eq!(
			DomainError::RateLimited {
				retry_after_secs: 3
			}
			.argument_kind(),
			None
		);
	}

	#[test]
	fn categories_are_distinguishable() {
		assert_ne!(DomainError::not_found("x"), DomainError::conflict("x"));
		assert_ne!(
			DomainError::RateLimited {
				retry_after_secs: 1
			},
			DomainError::RateLimited {
				retry_after_secs: 2
			}
		);
	}

	#[test]
	fn display_includes_the_detail() {
		let rendered = DomainError::invalid_redirect_uri("sin esquema").to_string();
		assert!(rendered.contains("sin esquema"), "{rendered}");
		let rendered = DomainError::RateLimited {
			retry_after_secs: 42,
		}
		.to_string();
		assert!(rendered.contains("42"), "{rendered}");
	}
}
