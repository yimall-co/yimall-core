//! Emisión de SETs desde la API de streams: el de verificación (FR-045).
//!
//! Implementación real de [`SetIssuer`] (T-04 dejó solo el puerto). Genera el
//! SET con el `state` pedido, lo deja **pendiente de firma** en
//! `pending_sets` del stream (misma garantía que las señales: un fallo de
//! firma no lo pierde, BR-025) y, ya confirmado, intenta firmarlo. T-06 lo
//! entrega por push o poll.

use std::sync::Arc;

use async_trait::async_trait;

use super::ports::{Clock, SetIssuer, UnitOfWork};
use super::set_signing::SetSigning;
use crate::audit_and_security::domain::{Jti, PendingSet, SecurityEventToken, SetEnvelope, Stream};
use crate::shared_kernel::DomainError;

pub struct IssueSets {
	issuer: String,
	uow: Arc<dyn UnitOfWork>,
	signing: Arc<SetSigning>,
	clock: Arc<dyn Clock>,
}

impl IssueSets {
	/// `issuer` es el `issuer` del Identity Provider (claim `iss`).
	pub fn new(
		issuer: impl Into<String>,
		uow: Arc<dyn UnitOfWork>,
		signing: Arc<SetSigning>,
		clock: Arc<dyn Clock>,
	) -> Self {
		Self {
			issuer: issuer.into(),
			uow,
			signing,
			clock,
		}
	}
}

#[async_trait]
impl SetIssuer for IssueSets {
	/// Un fallo de almacenamiento (o un `issuer` vacío) es un error: no se
	/// guardó nada y el cliente puede reintentar. Un fallo de **firma** no lo
	/// es: el SET ya está guardado y se firma con reintentos.
	async fn issue_verification(&self, stream: &Stream, state: &str) -> Result<(), DomainError> {
		let now = self.clock.now();
		let token = SecurityEventToken::verification(
			SetEnvelope {
				issuer: &self.issuer,
				jti: Jti::generate()?,
				audience: stream.client_id().clone(),
				issued_at: now,
			},
			state,
		)
		.map_err(|_| DomainError::unavailable("no se pudo preparar el SET de verificación"))?;
		let mut tx = self.uow.begin().await?;
		tx.pending_sets()
			.insert(&PendingSet::issue(&token, now))
			.await?;
		tx.commit().await?;
		// Mejor esfuerzo: si falla, el SET sigue pendiente de firma.
		if self.signing.run_once().await.is_err() {
			eprintln!("audit-and-security: no se pudo firmar ahora el SET de verificación");
		}
		Ok(())
	}
}

#[cfg(test)]
mod tests {
	use async_trait::async_trait;
	use serde_json::Value;

	use super::*;
	use crate::audit_and_security::application::ports::{
		PendingSetStore, SetSignError, SetSigner, StreamAuditTrail,
	};
	use crate::audit_and_security::domain::{
		ClientId, Delivery, DeliveryMethod, RequestedEvents, SetState, VERIFICATION_EVENT_URI,
	};
	use crate::audit_and_security::infrastructure::memory::{
		InMemoryStore, ManualClock, RecordingAuditTrail,
	};
	use crate::shared_kernel::Timestamp;

	struct Signer(bool);

	#[async_trait]
	impl SetSigner for Signer {
		async fn sign(&self, _claims: &[u8]) -> Result<String, SetSignError> {
			if self.0 {
				Ok("h.p.s".to_owned())
			} else {
				Err(SetSignError)
			}
		}
	}

	fn stream() -> Stream {
		Stream::create(
			ClientId::parse("app-fletes").unwrap(),
			Delivery::new(DeliveryMethod::Poll, None).unwrap(),
			RequestedEvents::parse(["session-revoked"]).unwrap(),
			Timestamp::from_epoch_secs(1),
		)
	}

	fn issuer(store: &InMemoryStore, signer_up: bool) -> IssueSets {
		let clock = Arc::new(ManualClock::new(Timestamp::from_epoch_secs(1_800_000_000)));
		let audit: Arc<dyn StreamAuditTrail> = Arc::new(RecordingAuditTrail::new());
		let signing = Arc::new(SetSigning::new(
			Arc::new(store.clone()),
			Arc::new(Signer(signer_up)),
			audit,
			clock.clone(),
		));
		IssueSets::new(
			"https://idp.yimall.co",
			Arc::new(store.clone()),
			signing,
			clock,
		)
	}

	async fn stored(store: &InMemoryStore) -> Vec<PendingSet> {
		PendingSetStore::deliverable_for_client(store, &ClientId::parse("app-fletes").unwrap(), 10)
			.await
			.unwrap()
	}

	// FR-045: el SET de verificación lleva el state, va firmado y queda en
	// pending_sets del stream
	#[tokio::test]
	async fn fr045_verification_is_signed_and_left_pending_for_the_stream() {
		let store = InMemoryStore::new();
		issuer(&store, true)
			.issue_verification(&stream(), "estado-42")
			.await
			.unwrap();
		let sets = stored(&store).await;
		assert_eq!(sets.len(), 1);
		let set = &sets[0];
		assert_eq!(set.state(), SetState::Pending);
		assert_eq!(set.jws(), Some("h.p.s"));
		assert_eq!(set.event_uri(), VERIFICATION_EVENT_URI);
		let claims: Value = serde_json::from_str(set.claims()).unwrap();
		assert_eq!(claims["aud"], "app-fletes");
		assert_eq!(claims["iss"], "https://idp.yimall.co");
		assert_eq!(
			claims["events"][VERIFICATION_EVENT_URI]["state"],
			"estado-42"
		);
	}

	// BR-025: un fallo de firma no pierde el SET ni falla la verificación
	#[tokio::test]
	async fn br025_a_signing_failure_leaves_the_verification_pending_unsigned() {
		let store = InMemoryStore::new();
		issuer(&store, false)
			.issue_verification(&stream(), "s")
			.await
			.unwrap();
		assert!(
			stored(&store).await.is_empty(),
			"sin firmar no es entregable"
		);
		assert_eq!(store.pending_set_count(), 1);
	}

	// Un fallo de almacenamiento sí es un error y no deja nada
	#[tokio::test]
	async fn a_storage_failure_is_an_error_and_stores_nothing() {
		let store = InMemoryStore::new();
		store.fail_next_commit();
		let result = issuer(&store, true)
			.issue_verification(&stream(), "s")
			.await;
		assert!(matches!(result, Err(DomainError::Unavailable { .. })));
		assert_eq!(store.pending_set_count(), 0);
	}
}
