//! Dobles de prueba de los puertos de streams: registran lo que reciben.

use std::sync::Mutex;

use async_trait::async_trait;

use crate::audit_and_security::application::ports::{
	SetIssuer, StreamAuditEvent, StreamAuditTrail,
};
use crate::audit_and_security::domain::{ClientId, Stream};
use crate::shared_kernel::DomainError;

/// Auditoría que guarda los eventos en memoria.
#[derive(Debug, Default)]
pub struct RecordingAuditTrail {
	events: Mutex<Vec<StreamAuditEvent>>,
	fail: Mutex<bool>,
}

impl RecordingAuditTrail {
	pub fn new() -> Self {
		Self::default()
	}

	/// Los eventos recibidos, en orden.
	pub fn events(&self) -> Vec<StreamAuditEvent> {
		self.events
			.lock()
			.map(|events| events.clone())
			.unwrap_or_default()
	}

	/// Hace que `record` falle (para probar que no deshace la operación).
	pub fn fail_from_now(&self) {
		if let Ok(mut fail) = self.fail.lock() {
			*fail = true;
		}
	}
}

#[async_trait]
impl StreamAuditTrail for RecordingAuditTrail {
	async fn record(&self, event: StreamAuditEvent) -> Result<(), DomainError> {
		if self.fail.lock().map_or(true, |fail| *fail) {
			return Err(DomainError::unavailable("auditoría caída"));
		}
		self.events
			.lock()
			.map_err(|_| DomainError::unavailable("auditoría inutilizable"))?
			.push(event);
		Ok(())
	}
}

/// Emisor que solo anota las verificaciones pedidas: `(client_id, state)`.
#[derive(Debug, Default)]
pub struct RecordingSetIssuer {
	verifications: Mutex<Vec<(ClientId, String)>>,
	fail: Mutex<bool>,
}

impl RecordingSetIssuer {
	pub fn new() -> Self {
		Self::default()
	}

	pub fn verifications(&self) -> Vec<(ClientId, String)> {
		self.verifications
			.lock()
			.map(|v| v.clone())
			.unwrap_or_default()
	}

	/// Hace que la emisión falle.
	pub fn fail_from_now(&self) {
		if let Ok(mut fail) = self.fail.lock() {
			*fail = true;
		}
	}
}

#[async_trait]
impl SetIssuer for RecordingSetIssuer {
	async fn issue_verification(&self, stream: &Stream, state: &str) -> Result<(), DomainError> {
		if self.fail.lock().map_or(true, |fail| *fail) {
			return Err(DomainError::unavailable("emisión caída"));
		}
		self.verifications
			.lock()
			.map_err(|_| DomainError::unavailable("emisor inutilizable"))?
			.push((stream.client_id().clone(), state.to_owned()));
		Ok(())
	}
}
