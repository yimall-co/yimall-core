//! Puerto para obtener el JWK Set de un `jwks_uri`.

use crate::client_registry::domain::{AbsoluteUrl, Jwks};
use crate::shared_kernel::DomainError;
use async_trait::async_trait;

/// Descarga el conjunto de claves de un cliente (FR-092).
///
/// Si el `jwks_uri` no es accesible o no contiene un conjunto de claves JWK
/// válido, devuelve `DomainError::InvalidArgument` con
/// `ArgumentKind::InvalidClientMetadata` (400 `invalid_client_metadata`).
#[async_trait]
pub trait JwksFetcher: Send + Sync {
	async fn fetch(&self, uri: &AbsoluteUrl) -> Result<Jwks, DomainError>;
}

#[cfg(test)]
mod tests {
	use super::*;

	struct Fake;

	#[async_trait]
	impl JwksFetcher for Fake {
		async fn fetch(&self, uri: &AbsoluteUrl) -> Result<Jwks, DomainError> {
			if uri.as_str().contains("roto") {
				return Err(DomainError::invalid_client_metadata("jwks_uri inaccesible"));
			}
			Jwks::parse(
				r#"{"keys":[{"kty":"RSA","n":"sXchDaQebHnPiGvyDOAT4saGEUetSyo9","e":"AQAB"}]}"#,
			)
		}
	}

	// FR-092: `jwks_uri` inaccesible o sin claves → invalid_client_metadata
	#[tokio::test]
	async fn fr092_the_port_returns_a_jwks_or_invalid_client_metadata() {
		let fetcher: &dyn JwksFetcher = &Fake;
		let ok = AbsoluteUrl::parse("https://bot.ejemplo.co/jwks.json").unwrap();
		assert_eq!(fetcher.fetch(&ok).await.unwrap().key_count(), 1);
		let broken = AbsoluteUrl::parse("https://roto.ejemplo.co/jwks.json").unwrap();
		assert!(fetcher.fetch(&broken).await.is_err());
	}
}
