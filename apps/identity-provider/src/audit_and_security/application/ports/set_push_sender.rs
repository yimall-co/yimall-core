//! Envío push de un SET al endpoint del receptor (RFC 8935, FR-058).

use async_trait::async_trait;

use crate::audit_and_security::domain::DeliveryEndpoint;

/// Por qué un envío no quedó confirmado. Nunca lleva la URL ni el JWS.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SetPushError {
	/// Respondió algo distinto de 202 (incluidos otros 2xx, redirecciones y
	/// errores): solo 202 confirma (FR-058).
	Rejected,
	/// Sin respuesta en 10 segundos.
	TimedOut,
	/// No se pudo conectar o enviar.
	Unreachable,
	/// El destino no es admisible (no es `https` o resuelve a una dirección
	/// de loopback, privada, de enlace local u otra no pública): protección
	/// SSRF. No se conectó.
	BlockedDestination,
}

/// `POST` del JWS al endpoint con `Content-Type: application/secevent+jwt` y
/// `Accept: application/json`. El adaptador no envía credenciales ni sigue
/// redirecciones.
#[async_trait]
pub trait SetPushSender: Send + Sync {
	async fn push(&self, endpoint: &DeliveryEndpoint, jws: &str) -> Result<(), SetPushError>;
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn the_port_is_object_safe_and_thread_safe() {
		fn assert_send_sync<T: Send + Sync + ?Sized>() {}
		assert_send_sync::<dyn SetPushSender>();
	}
}
