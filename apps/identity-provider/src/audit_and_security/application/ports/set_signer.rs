//! ACL hacia `key-management`: firma de los SETs con RS256 (FR-049, BR-014).

use async_trait::async_trait;
use thiserror::Error;

/// La firma no se logró. Siempre se trata como transitoria: el SET queda
/// pendiente de firma y se reintenta (BR-025). No lleva detalle (podría
/// delatar el estado de las claves).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
#[error("la firma del SET no está disponible")]
pub struct SetSignError;

/// Pide a `key-management` firmar los claims de un SET con RS256 y la
/// cabecera `typ` `secevent+jwt`; devuelve el JWS compacto.
#[async_trait]
pub trait SetSigner: Send + Sync {
	async fn sign(&self, claims: &[u8]) -> Result<String, SetSignError>;
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn the_port_is_object_safe_and_thread_safe() {
		fn assert_send_sync<T: Send + Sync + ?Sized>() {}
		assert_send_sync::<dyn SetSigner>();
	}
}
