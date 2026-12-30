//! Anti-corruption port over `consent-and-grants` (its BR-014; FR-036, FR-042,
//! FR-131 to FR-135 here): a synchronous decision, a screen the browser visits
//! and the result read by the identifier of the pending request.

use async_trait::async_trait;

use crate::authorization::domain::{
	ClientId, PendingRequestId, RequestedClaims, ScopeSet, Subject,
};
use crate::shared_kernel::DomainError;

/// What is asked (FR-036).
#[derive(Debug, Clone)]
pub struct ConsentQuery {
	pub sub: Subject,
	pub client_id: ClientId,
	/// Already trimmed to the registered scopes.
	pub scopes: ScopeSet,
	pub claims: RequestedClaims,
	/// `prompt` includes `consent`.
	pub prompt_consent: bool,
	pub request_id: PendingRequestId,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Consented {
	pub scopes: ScopeSet,
	pub claims: RequestedClaims,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ConsentDecision {
	/// `concedido`.
	Granted(Consented),
	/// `requerido`.
	Required,
	/// `cliente_no_activo`.
	ClientNotActive,
}

/// What the screen left (its BR-015).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ConsentResult {
	/// `aceptado`.
	Accepted(Consented),
	/// `rechazado`.
	Rejected,
	/// `sin_decisión`.
	Undecided,
	/// `no_encontrado`.
	NotFound,
}

/// Every error is `temporarily_unavailable`: nothing is granted (BR-027).
#[async_trait]
pub trait ConsentService: Send + Sync {
	async fn decide(&self, query: &ConsentQuery) -> Result<ConsentDecision, DomainError>;

	/// What `sub` decided. If another user did, there is no result for `sub`.
	async fn result(
		&self,
		id: &PendingRequestId,
		sub: &Subject,
	) -> Result<ConsentResult, DomainError>;

	/// Where the browser goes to consent (FR-131). The screen sends it back to
	/// `/authorize/consent/{id}`.
	fn screen_location(&self, id: &PendingRequestId) -> String;
}
