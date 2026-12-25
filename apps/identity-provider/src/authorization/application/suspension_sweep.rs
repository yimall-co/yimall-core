//! Records the revocation that a suspension caused (FR-106, decision D-05).
//! The tokens already count as revoked wherever they are presented, by the
//! mark of the client; this sweep writes that in their records, audits it and
//! publishes it.

use std::sync::Arc;

use super::ports::{ClientDirectory, Clock, TokenQueries, UnitOfWork};
use super::revoke_scope;
use crate::authorization::domain::{AuditContext, ClientId, RevocationCause, RevocationScope};
use crate::shared_kernel::DomainError;

/// What a run did.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct SweepReport {
	/// Tokens, ID tokens included, revoked.
	pub revoked: usize,
	/// Clients that could not be processed: the next run retries them.
	pub failed: usize,
}

pub struct SuspensionSweep {
	tokens: Arc<dyn TokenQueries>,
	clients: Arc<dyn ClientDirectory>,
	uow: Arc<dyn UnitOfWork>,
	clock: Arc<dyn Clock>,
}

impl SuspensionSweep {
	pub fn new(
		tokens: Arc<dyn TokenQueries>,
		clients: Arc<dyn ClientDirectory>,
		uow: Arc<dyn UnitOfWork>,
		clock: Arc<dyn Clock>,
	) -> Self {
		Self {
			tokens,
			clients,
			uow,
			clock,
		}
	}

	/// One transaction per client: a failure leaves that one for the next run
	/// and does not stop the others. Fails only if the candidates cannot be
	/// read.
	pub async fn run(&self) -> Result<SweepReport, DomainError> {
		let mut report = SweepReport::default();
		let candidates = self
			.tokens
			.clients_with_active_tokens(self.clock.now())
			.await?;
		for client_id in candidates {
			match self.sweep(&client_id).await {
				Ok(revoked) => report.revoked += revoked,
				Err(_) => report.failed += 1,
			}
		}
		Ok(report)
	}

	async fn sweep(&self, client_id: &ClientId) -> Result<usize, DomainError> {
		let Some(mark) = self
			.clients
			.find(client_id.as_str())
			.await?
			.and_then(|client| client.tokens_invalid_before)
		else {
			return Ok(0);
		};
		let scope = RevocationScope::ClientUpTo(client_id.clone(), mark);
		let mut tx = self.uow.begin().await?;
		tx.lock_revocation(&scope).await?;
		let revoked = revoke_scope(
			tx.as_mut(),
			&scope,
			RevocationCause::ClientSuspension,
			self.clock.now(),
			&AuditContext::default(),
		)
		.await?;
		tx.commit().await?;
		Ok(revoked)
	}
}
