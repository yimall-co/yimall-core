//! The two synchronous questions of `authorization` (BR-014): the decision
//! before issuing a code and the result the screen left.

use std::sync::Arc;

use super::ports::{ClientDirectory, Clock, ConsentRecordQueries, GrantQueries, PendingRequests};
use crate::consent_and_grants::domain::{
	ClientId, ConsentOutcome, GrantKey, Permissions, RequestId, Subject,
};
use crate::shared_kernel::DomainError;

/// FR-001. `requested` comes already trimmed to the registered scopes.
#[derive(Debug, Clone)]
pub struct DecisionQuery {
	pub sub: Subject,
	pub client_id: ClientId,
	pub requested: Permissions,
	pub prompt_consent: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Decision {
	/// `concedido`.
	Granted(Permissions),
	/// `requerido`.
	Required,
	/// `cliente_no_activo`.
	ClientNotActive,
}

/// Read-only (FR-008). An error is `temporarily_unavailable` (FR-046).
pub struct DecideConsent {
	clients: Arc<dyn ClientDirectory>,
	grants: Arc<dyn GrantQueries>,
}

impl DecideConsent {
	pub fn new(clients: Arc<dyn ClientDirectory>, grants: Arc<dyn GrantQueries>) -> Self {
		Self { clients, grants }
	}

	pub async fn handle(&self, query: DecisionQuery) -> Result<Decision, DomainError> {
		let client = self.clients.find(&query.client_id).await?;
		let Some(client) = client.filter(|client| client.active) else {
			return Ok(Decision::ClientNotActive);
		};
		// BR-002: also `offline_access`, and also with `prompt=consent`.
		if client.first_party {
			return Ok(Decision::Granted(query.requested));
		}
		let asked = query.requested.asked_by_third_party(query.prompt_consent);
		if query.prompt_consent {
			return Ok(Decision::Required);
		}
		// Decision C-06: only `offline_access` was requested, so nothing was
		// asked and nothing is granted.
		if asked.scopes().is_empty() {
			return Ok(Decision::Granted(Permissions::default()));
		}
		let key = GrantKey::new(query.sub, query.client_id);
		let covered = self
			.grants
			.find(&key)
			.await?
			.is_some_and(|grant| grant.permissions().covers(&asked));
		Ok(if covered {
			Decision::Granted(asked)
		} else {
			Decision::Required
		})
	}
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ConsentStatus {
	/// `aceptado`.
	Accepted(Permissions),
	/// `rechazado`.
	Rejected,
	/// `sin_decisión`.
	Undecided,
	/// `no_encontrado`.
	NotFound,
}

/// FR-021, FR-053: it can be read any number of times, for the user who
/// decided. For another one there is no result (decision C-20).
pub struct ConsentResults {
	records: Arc<dyn ConsentRecordQueries>,
	pending: Arc<dyn PendingRequests>,
	clock: Arc<dyn Clock>,
}

impl ConsentResults {
	pub fn new(
		records: Arc<dyn ConsentRecordQueries>,
		pending: Arc<dyn PendingRequests>,
		clock: Arc<dyn Clock>,
	) -> Self {
		Self {
			records,
			pending,
			clock,
		}
	}

	pub async fn handle(
		&self,
		id: &RequestId,
		sub: &Subject,
	) -> Result<ConsentStatus, DomainError> {
		if let Some(record) = self.records.find(&id.hash()).await? {
			return Ok(
				if !record.is_alive_at(self.clock.now()) || record.sub() != sub {
					ConsentStatus::NotFound
				} else {
					match record.outcome() {
						ConsentOutcome::Accepted(accepted) => {
							ConsentStatus::Accepted(accepted.clone())
						}
						ConsentOutcome::Rejected => ConsentStatus::Rejected,
					}
				},
			);
		}
		Ok(match self.pending.find(id).await? {
			Some(_) => ConsentStatus::Undecided,
			None => ConsentStatus::NotFound,
		})
	}
}
