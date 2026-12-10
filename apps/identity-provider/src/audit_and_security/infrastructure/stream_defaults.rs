//! Adaptadores por omisión de los puertos de streams y de SETs: auditoría
//! sin efectos, emisor sin emisor configurado y firmante sin
//! `key-management`.

use std::sync::{Arc, OnceLock};

use async_trait::async_trait;

use crate::audit_and_security::application::ports::{
	SetIssuer, SetSignError, SetSigner, StreamAuditEvent, StreamAuditTrail,
};
use crate::audit_and_security::domain::Stream;
use crate::shared_kernel::DomainError;

/// Auditoría de streams que no guarda nada. Ya no es la de por omisión
/// (`AuditAdapters` escribe en la auditoría propia); queda para pruebas que
/// no quieren efectos.
#[derive(Debug, Default, Clone, Copy)]
pub struct NoopStreamAuditTrail;

#[async_trait]
impl StreamAuditTrail for NoopStreamAuditTrail {
	async fn record(&self, _event: StreamAuditEvent) -> Result<(), DomainError> {
		Ok(())
	}
}

/// Emisor de SETs que falla cerrado: sin los metadatos del transmisor (el
/// `issuer` es obligatorio en un SET) la verificación responde 503 en lugar
/// de fingir que entregó un SET.
#[derive(Debug, Default, Clone, Copy)]
pub struct UnavailableSetIssuer;

#[async_trait]
impl SetIssuer for UnavailableSetIssuer {
	async fn issue_verification(&self, _stream: &Stream, _state: &str) -> Result<(), DomainError> {
		Err(DomainError::unavailable(
			"la emisión de SETs no está configurada (falta el issuer)",
		))
	}
}

/// Firmante que falla cerrado: sin `key-management` conectado los SETs
/// quedan pendientes de firma y se reintentan (BR-025), no se pierden.
#[derive(Debug, Default, Clone, Copy)]
pub struct UnavailableSetSigner;

#[async_trait]
impl SetSigner for UnavailableSetSigner {
	async fn sign(&self, _claims: &[u8]) -> Result<String, SetSignError> {
		Err(SetSignError)
	}
}

/// Firmante que se conecta **después** de construir los adaptadores: el
/// arranque necesita registrar el suscriptor del outbox antes de iniciar
/// `key-management`, y la firma solo existe cuando éste ya arrancó. Mientras
/// no se conecte (o si `key-management` está degradado) falla cerrado como
/// [`UnavailableSetSigner`]: los SETs quedan pendientes y se reintentan
/// (BR-025).
#[derive(Default)]
pub struct DeferredSetSigner {
	inner: OnceLock<Arc<dyn SetSigner>>,
}

impl DeferredSetSigner {
	pub fn new() -> Self {
		Self::default()
	}

	/// Conecta el firmante real. Solo la primera conexión tiene efecto;
	/// devuelve `false` si ya estaba conectado.
	pub fn connect(&self, signer: Arc<dyn SetSigner>) -> bool {
		self.inner.set(signer).is_ok()
	}

	pub fn is_connected(&self) -> bool {
		self.inner.get().is_some()
	}
}

#[async_trait]
impl SetSigner for DeferredSetSigner {
	async fn sign(&self, claims: &[u8]) -> Result<String, SetSignError> {
		match self.inner.get() {
			Some(signer) => signer.sign(claims).await,
			None => Err(SetSignError),
		}
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	struct Fixed;

	#[async_trait]
	impl SetSigner for Fixed {
		async fn sign(&self, _claims: &[u8]) -> Result<String, SetSignError> {
			Ok("firmado".to_owned())
		}
	}

	// BR-025: sin conectar falla cerrado; conectado delega; solo una conexión
	#[tokio::test]
	async fn the_deferred_signer_fails_closed_until_connected() {
		let deferred = DeferredSetSigner::new();
		assert!(!deferred.is_connected());
		assert!(deferred.sign(b"x").await.is_err());
		assert!(deferred.connect(Arc::new(Fixed)));
		assert!(deferred.is_connected());
		assert_eq!(deferred.sign(b"x").await.unwrap(), "firmado");
		assert!(!deferred.connect(Arc::new(UnavailableSetSigner)));
		assert_eq!(deferred.sign(b"x").await.unwrap(), "firmado");
	}
}
