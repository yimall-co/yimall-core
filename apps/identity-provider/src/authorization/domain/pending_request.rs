//! A validated authorization request waiting for login and consent (FR-032).

use super::{
	Acr, AuthorizationCode, BrowserBindingHash, ClientId, CodeChallenge, CodeHash, InvalidValue,
	MaxAge, Nonce, PendingRequestHash, Prompt, PromptSet, RedirectUri, RequestedClaims,
	ResourceSet, ScopeSet, State, Subject, UserAuthentication,
};
use crate::shared_kernel::Timestamp;

/// Lifetime of a pending request (BR-026).
pub const PENDING_REQUEST_SECS: i64 = 600;

/// The validated parameters of the request (SPEC section 12).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RequestParameters {
	pub client_id: ClientId,
	pub redirect_uri: RedirectUri,
	pub state: Option<State>,
	pub nonce: Option<Nonce>,
	pub code_challenge: CodeChallenge,
	/// Already trimmed to the registered scopes (FR-017).
	pub scopes: ScopeSet,
	pub resources: ResourceSet,
	pub claims: RequestedClaims,
	pub prompt: PromptSet,
	pub max_age: Option<MaxAge>,
	pub acr_values: Vec<Acr>,
	pub login_hint: Option<String>,
	pub id_token_hint_sub: Option<Subject>,
}

/// Result of `authentication` without a user.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NoUserOutcome {
	Cancelled,
	LoginRequired,
	AccountSelectionRequired,
	InteractionRequired,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AuthenticationProgress {
	Waiting,
	Authenticated(UserAuthentication),
	NoUser(NoUserOutcome),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PendingRequestData {
	pub id: PendingRequestHash,
	/// Cookie of the browser that started the request (decision D-01).
	pub browser: BrowserBindingHash,
	pub parameters: RequestParameters,
	pub authentication: AuthenticationProgress,
	pub created_at: Timestamp,
	/// Set once the request produced its answer (decision D-02).
	pub completed_at: Option<Timestamp>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PendingError {
	/// FR-119: show the error page.
	Expired,
	Completed,
	NotAuthenticated,
	/// The authentication does not satisfy the request.
	Unsatisfied(AuthenticationGap),
	/// No requested scope was consented.
	NothingGranted,
}

/// Why an authentication does not satisfy a request.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AuthenticationGap {
	/// `prompt=login` or `max_age` ask for a newer authentication (FR-034).
	Reauthentication,
	/// An essential `acr` was not obtained (FR-041).
	EssentialAcr,
	/// Not the user of `id_token_hint` (FR-039, decision D-08).
	OtherUser,
}

/// Aggregate: it can produce at most one code.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PendingAuthorizationRequest {
	data: PendingRequestData,
}

impl PendingAuthorizationRequest {
	pub fn open(
		id: PendingRequestHash,
		browser: BrowserBindingHash,
		parameters: RequestParameters,
		now: Timestamp,
	) -> Self {
		Self {
			data: PendingRequestData {
				id,
				browser,
				parameters,
				authentication: AuthenticationProgress::Waiting,
				created_at: now,
				completed_at: None,
			},
		}
	}

	/// Rehydration: structural invariants only.
	pub fn restore(data: PendingRequestData) -> Result<Self, InvalidValue> {
		if data.parameters.scopes.is_empty() {
			return Err(InvalidValue("pending request without scopes"));
		}
		Ok(Self { data })
	}

	pub fn data(&self) -> &PendingRequestData {
		&self.data
	}

	/// 10 minutes after it was opened (BR-026).
	pub fn expires_at(&self) -> Timestamp {
		self.data.created_at.plus_secs(PENDING_REQUEST_SECS)
	}

	/// The last instant excluded (FR-119).
	pub fn is_alive_at(&self, now: Timestamp) -> bool {
		now.is_before(self.expires_at())
	}

	fn ensure_open(&self, now: Timestamp) -> Result<(), PendingError> {
		if !self.is_alive_at(now) {
			Err(PendingError::Expired)
		} else if self.data.completed_at.is_some() {
			Err(PendingError::Completed)
		} else {
			Ok(())
		}
	}

	/// The result of `authentication`; a later one replaces it (step-up or
	/// reauthentication) while the request is open.
	pub fn record_authentication(
		&mut self,
		authentication: UserAuthentication,
		now: Timestamp,
	) -> Result<(), PendingError> {
		self.ensure_open(now)?;
		self.data.authentication = AuthenticationProgress::Authenticated(authentication);
		Ok(())
	}

	pub fn record_no_user(
		&mut self,
		outcome: NoUserOutcome,
		now: Timestamp,
	) -> Result<(), PendingError> {
		self.ensure_open(now)?;
		self.data.authentication = AuthenticationProgress::NoUser(outcome);
		Ok(())
	}

	/// Decision D-02: the request is checked again when the browser comes
	/// back. An authentication made after the request was created satisfies
	/// `prompt=login` and any `max_age`.
	pub fn check_authentication(
		&self,
		authentication: &UserAuthentication,
		now: Timestamp,
	) -> Result<(), AuthenticationGap> {
		let parameters = &self.data.parameters;
		if parameters
			.id_token_hint_sub
			.as_ref()
			.is_some_and(|hint| hint != &authentication.sub)
		{
			return Err(AuthenticationGap::OtherUser);
		}
		let fresh = !authentication.auth_time.is_before(self.data.created_at);
		if !fresh {
			let age = authentication
				.auth_time
				.secs_until(now)
				.max(0)
				.unsigned_abs();
			let too_old = parameters
				.max_age
				.is_some_and(|max| max.secs() == 0 || age > max.secs());
			if too_old || parameters.prompt.contains(Prompt::Login) {
				return Err(AuthenticationGap::Reauthentication);
			}
		}
		if !parameters.claims.accepts_acr(authentication.acr) {
			return Err(AuthenticationGap::EssentialAcr);
		}
		Ok(())
	}

	/// Closes the request without a code (an error was sent to the client).
	pub fn complete(&mut self, now: Timestamp) -> Result<(), PendingError> {
		self.ensure_open(now)?;
		self.data.completed_at = Some(now);
		Ok(())
	}

	/// Issues the only code of this request (FR-043, FR-044) with the trimmed
	/// scopes that were also consented (FR-042), and completes it.
	pub fn issue_code(
		&mut self,
		code: CodeHash,
		consented: &ScopeSet,
		now: Timestamp,
	) -> Result<AuthorizationCode, PendingError> {
		self.ensure_open(now)?;
		let AuthenticationProgress::Authenticated(authentication) = &self.data.authentication
		else {
			return Err(PendingError::NotAuthenticated);
		};
		self.check_authentication(authentication, now)
			.map_err(PendingError::Unsatisfied)?;
		let scopes = self.data.parameters.scopes.intersection(consented);
		if scopes.is_empty() {
			return Err(PendingError::NothingGranted);
		}
		let issued =
			AuthorizationCode::issue(code, &self.data.parameters, scopes, authentication, now);
		self.data.completed_at = Some(now);
		Ok(issued)
	}
}
