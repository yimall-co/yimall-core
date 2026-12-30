//! `consent-and-grants`: the decision, the result of its screen and where that
//! screen is (FR-036, FR-042, FR-131 to FR-135).

use async_trait::async_trait;

use crate::authorization::application::ports::{
	ConsentDecision, ConsentQuery, ConsentResult, ConsentService, Consented,
};
use crate::authorization::domain::{
	self as authz, PendingRequestId, RequestedClaim, RequestedClaims, Scope, ScopeSet,
};
use crate::consent_and_grants::application::{
	ConsentResults, ConsentStatus, DecideConsent, Decision, DecisionQuery,
};
use crate::consent_and_grants::domain::{
	ClaimName, ClientId, InvalidValue, Permissions, RequestId, Subject,
};
use crate::shared_kernel::DomainError;

/// The screen of `consent-and-grants` (its `interface`).
const SCREEN_PATH: &str = "/consent/requests/";

pub struct ConsentAndGrants {
	decide: DecideConsent,
	results: ConsentResults,
}

impl ConsentAndGrants {
	pub fn new(decide: DecideConsent, results: ConsentResults) -> Self {
		Self { decide, results }
	}
}

fn unreadable<E>(_: E) -> DomainError {
	DomainError::unavailable("consent-and-grants does not understand the request")
}

fn question(query: &ConsentQuery) -> Result<DecisionQuery, InvalidValue> {
	Ok(DecisionQuery {
		sub: Subject::parse(query.sub.as_str())?,
		client_id: ClientId::parse(query.client_id.as_str())?,
		requested: Permissions::from_names(
			query.scopes.iter().map(Scope::as_str),
			query
				.claims
				.userinfo
				.iter()
				.chain(&query.claims.id_token)
				.map(|claim| claim.name.as_str()),
		)?,
		prompt_consent: query.prompt_consent,
	})
}

/// `consent-and-grants` does not tell where a claim was asked: each granted
/// name counts for both places, and the code keeps only what was requested.
fn consented(granted: &Permissions) -> Result<Consented, DomainError> {
	let scopes = granted
		.scopes()
		.iter()
		.map(|scope| Scope::parse(scope.as_str()))
		.collect::<Result<Vec<_>, _>>()
		.map_err(unreadable)?;
	let named = |name: &ClaimName| RequestedClaim {
		name: name.as_str().to_owned(),
		essential: false,
		values: Vec::new(),
	};
	let claims: Vec<RequestedClaim> = granted.claims().iter().map(named).collect();
	Ok(Consented {
		scopes: ScopeSet::new(scopes),
		claims: RequestedClaims {
			userinfo: claims.clone(),
			id_token: claims,
		},
	})
}

#[async_trait]
impl ConsentService for ConsentAndGrants {
	async fn decide(&self, query: &ConsentQuery) -> Result<ConsentDecision, DomainError> {
		let decision = self
			.decide
			.handle(question(query).map_err(unreadable)?)
			.await?;
		Ok(match decision {
			Decision::Granted(granted) => ConsentDecision::Granted(consented(&granted)?),
			Decision::Required => ConsentDecision::Required,
			Decision::ClientNotActive => ConsentDecision::ClientNotActive,
		})
	}

	async fn result(
		&self,
		id: &PendingRequestId,
		sub: &authz::Subject,
	) -> Result<ConsentResult, DomainError> {
		let id = RequestId::parse(id.expose())
			.ok_or_else(|| unreadable("the identifier has another shape"))?;
		let sub = Subject::parse(sub.as_str()).map_err(unreadable)?;
		Ok(match self.results.handle(&id, &sub).await? {
			ConsentStatus::Accepted(accepted) => ConsentResult::Accepted(consented(&accepted)?),
			ConsentStatus::Rejected => ConsentResult::Rejected,
			ConsentStatus::Undecided => ConsentResult::Undecided,
			ConsentStatus::NotFound => ConsentResult::NotFound,
		})
	}

	fn screen_location(&self, id: &PendingRequestId) -> String {
		format!("{SCREEN_PATH}{}", id.expose())
	}
}
