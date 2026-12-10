//! Barrido de los SETs poll sin reconocer a los 7 días (FR-062, FR-068,
//! BR-017).
//!
//! Descarta con motivo `poll_window_elapsed` los SETs firmados y pendientes de
//! streams con entrega poll generados hace 7 días o más (a los 7 días exactos
//! ya) y audita cada uno. Descartar es idempotente: si dos ejecutores corren a
//! la vez, el segundo encuentra el SET ya resuelto y no lo audita de nuevo.
//! Quien arranque el proceso (T-07) invoca [`ExpirePollSets::run_once`]
//! periódicamente.

use std::sync::Arc;

use super::ports::{Clock, PendingSetStore, StreamAuditKind, StreamAuditTrail};
use super::stream_audit::emit_set;
use crate::audit_and_security::domain::{SET_POLL_WINDOW_SECS, SetDiscardReason, SetState};
use crate::shared_kernel::DomainError;

/// Tope de SETs por pasada.
const BATCH: u32 = 200;

pub struct ExpirePollSets {
	store: Arc<dyn PendingSetStore>,
	audit: Arc<dyn StreamAuditTrail>,
	clock: Arc<dyn Clock>,
}

impl ExpirePollSets {
	pub fn new(
		store: Arc<dyn PendingSetStore>,
		audit: Arc<dyn StreamAuditTrail>,
		clock: Arc<dyn Clock>,
	) -> Self {
		Self {
			store,
			audit,
			clock,
		}
	}

	/// Descarta los SETs vencidos y devuelve cuántos.
	pub async fn run_once(&self) -> Result<u32, DomainError> {
		let now = self.clock.now();
		let cutoff = now.plus_secs(-SET_POLL_WINDOW_SECS);
		let mut discarded = 0;
		for set in self.store.poll_expired(cutoff, BATCH).await? {
			// Otro ejecutor o un acuse pudo resolverlo después de listarlo.
			let Some(mut current) = self.store.find(set.jti()).await? else {
				continue;
			};
			if current.state() != SetState::Pending
				|| current
					.discard(SetDiscardReason::PollWindowElapsed, now)
					.is_err()
			{
				continue;
			}
			self.store.save(&current).await?;
			discarded += 1;
			emit_set(
				self.audit.as_ref(),
				StreamAuditKind::SetDiscardedPollWindow,
				current.client_id(),
				current.jti().as_str(),
				now,
			)
			.await;
		}
		Ok(discarded)
	}
}
