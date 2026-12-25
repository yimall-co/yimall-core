//! The authorization request (US-001 to US-005).
//!
//! Order matters: first the client and its `redirect_uri`; until both are
//! trusted every failure is the error page (BR-020), afterwards every failure
//! goes back to the client.

use std::sync::Arc;

use serde_json::{Map, Value};

use super::ports::{
	ClientDirectory, Clock, Entropy, InteractionEntry, RegisteredClient, UnitOfWork, random,
};
use super::{
	ClientRedirect, IdTokenHintError, IdTokenHints, RequestObjectError, RequestObjects,
	parse_claims,
};
use crate::authorization::domain::{
	Acr, BrowserBinding, CodeChallenge, MAX_LOGIN_HINT_CHARS, MaxAge, Nonce,
	PendingAuthorizationRequest, PendingRequestId, PromptSet, ProtocolError, RedirectUri,
	RequestParameters, RequestedClaims, ResourceCatalog, ScopeSet, State, Subject,
};
use crate::shared_kernel::DomainError;

/// A longer `state` is not sent back: it would not fit in a redirection.
const MAX_ECHOED_STATE_BYTES: usize = 4096;

/// The parameters a request object may replace (FR-028).
const OBJECT_PARAMETERS: [&str; 15] = [
	"response_type",
	"response_mode",
	"redirect_uri",
	"scope",
	"state",
	"nonce",
	"code_challenge",
	"code_challenge_method",
	"max_age",
	"prompt",
	"claims",
	"resource",
	"login_hint",
	"id_token_hint",
	"acr_values",
];

/// Decoded pairs. A parameter without value counts as omitted (RFC 6749, 3.1),
/// but it still counts as a repetition.
struct Parameters(Vec<(String, String)>);

impl Parameters {
	/// The value of a parameter that appears exactly once.
	fn single(&self, name: &str) -> Option<&str> {
		let mut found = self.0.iter().filter(|(key, _)| key == name);
		match (found.next(), found.next()) {
			(Some((_, value)), None) if !value.is_empty() => Some(value),
			_ => None,
		}
	}

	fn all(&self, name: &str) -> Vec<String> {
		self.0
			.iter()
			.filter(|(key, value)| key == name && !value.is_empty())
			.map(|(_, value)| value.clone())
			.collect()
	}

	fn is_repeated(&self, name: &str) -> bool {
		self.0.iter().filter(|(key, _)| key == name).count() > 1
	}

	/// FR-007. `resource` is the one that may repeat (RFC 8707).
	fn has_repetitions(&self) -> bool {
		let mut names: Vec<&str> = self
			.0
			.iter()
			.map(|(name, _)| name.as_str())
			.filter(|name| *name != "resource")
			.collect();
		names.sort_unstable();
		names.windows(2).any(|pair| pair[0] == pair[1])
	}

	/// The `state` to send back with an error.
	fn echoed_state(&self) -> Option<String> {
		self.single("state")
			.filter(|state| state.len() <= MAX_ECHOED_STATE_BYTES && !unreadable(state))
			.map(str::to_owned)
	}

	/// The parameters of the object instead of those of the query (FR-028).
	/// A value of a type the parameter cannot have makes the object invalid.
	fn supersede(&mut self, object: &Map<String, Value>) -> Result<(), ProtocolError> {
		for name in OBJECT_PARAMETERS {
			let Some(value) = object.get(name) else {
				continue;
			};
			let values = match value {
				Value::String(text) => vec![text.clone()],
				Value::Number(number) if name == "max_age" => vec![number.to_string()],
				Value::Object(_) if name == "claims" => vec![value.to_string()],
				Value::Array(items) if name == "resource" => items
					.iter()
					.map(|item| item.as_str().map(str::to_owned))
					.collect::<Option<_>>()
					.ok_or(ProtocolError::InvalidRequestObject)?,
				_ => return Err(ProtocolError::InvalidRequestObject),
			};
			self.0.retain(|(key, _)| key != name);
			self.0
				.extend(values.into_iter().map(|value| (name.to_owned(), value)));
		}
		Ok(())
	}

	/// Control characters, or bytes that were not UTF-8. `claims` is JSON and
	/// may be laid out with blanks; its strings are checked once parsed.
	fn has_unreadable_text(&self) -> bool {
		self.0.iter().any(|(name, value)| {
			let blanks = name == "claims";
			unreadable(name)
				|| value
					.chars()
					.any(|c| is_unreadable(c) && !(blanks && matches!(c, '\t' | '\n' | '\r')))
		})
	}
}

fn is_unreadable(c: char) -> bool {
	c.is_control() || c == char::REPLACEMENT_CHARACTER
}

fn unreadable(text: &str) -> bool {
	text.chars().any(is_unreadable)
}

/// Where the answer of an accepted or refused request goes.
struct Target<'a> {
	uri: RedirectUri,
	state: Option<String>,
	issuer: &'a str,
}

impl Target<'_> {
	fn error(&self, error: ProtocolError) -> AuthorizeOutcome {
		AuthorizeOutcome::Redirect(ClientRedirect::error(
			&self.uri,
			self.state.as_deref(),
			error,
			self.issuer,
		))
	}
}

/// Why the error page is shown instead of redirecting (BR-020). For the
/// operation log only: the page is generic.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PageRefusal {
	UnreadableRequest,
	MissingClient,
	UnknownClient,
	InactiveClient,
	MissingRedirectUri,
	UnregisteredRedirectUri,
	/// The pending request does not exist, expired, was already answered or
	/// the browser came back without its result (FR-119, decision D-02).
	UnusableRequest,
	/// Not the browser that started the request (decision D-01).
	OtherBrowser,
	/// A logout request that cannot be read (FR-098).
	InvalidLogoutRequest,
	/// Not an ID token of this issuer or of that client (FR-099).
	InvalidIdTokenHint,
	/// The consent result is `sin_decisión` or `no_encontrado` (FR-133, FR-134).
	NoConsentResult,
	/// A dependency did not answer before the URI could be trusted (FR-121).
	Unavailable,
}

impl PageRefusal {
	pub fn as_str(&self) -> &'static str {
		match self {
			Self::UnreadableRequest => "unreadable_request",
			Self::MissingClient => "missing_client_id",
			Self::UnknownClient => "unknown_client",
			Self::InactiveClient => "inactive_client",
			Self::MissingRedirectUri => "missing_redirect_uri",
			Self::UnregisteredRedirectUri => "unregistered_redirect_uri",
			Self::UnusableRequest => "unusable_pending_request",
			Self::OtherBrowser => "other_browser",
			Self::NoConsentResult => "no_consent_result",
			Self::InvalidLogoutRequest => "invalid_logout_request",
			Self::InvalidIdTokenHint => "invalid_id_token_hint",
			Self::Unavailable => "dependency_unavailable",
		}
	}
}

/// A pending request that now waits for login and consent.
#[derive(Debug)]
pub struct StartedAuthorization {
	pub request_id: PendingRequestId,
	/// Value of the cookie that ties the request to this browser (D-01).
	pub browser: BrowserBinding,
	/// Where to send the browser.
	pub location: String,
}

#[derive(Debug)]
pub enum AuthorizeOutcome {
	Refused(PageRefusal),
	Redirect(ClientRedirect),
	Started(StartedAuthorization),
}

pub struct StartAuthorizationPorts {
	pub clients: Arc<dyn ClientDirectory>,
	pub request_objects: RequestObjects,
	pub id_token_hints: IdTokenHints,
	pub resources: Arc<ResourceCatalog>,
	pub uow: Arc<dyn UnitOfWork>,
	pub interaction: Arc<dyn InteractionEntry>,
	pub entropy: Arc<dyn Entropy>,
	pub clock: Arc<dyn Clock>,
	/// Sent as `iss` in every answer to the client (decision D-15).
	pub issuer: String,
}

pub struct StartAuthorization {
	ports: StartAuthorizationPorts,
}

impl StartAuthorization {
	pub fn new(ports: StartAuthorizationPorts) -> Self {
		Self { ports }
	}

	/// `parameters` are the decoded pairs of the query or of the form, in order
	/// (FR-001); `browser` is the binding cookie the request already carries.
	pub async fn handle(
		&self,
		parameters: Vec<(String, String)>,
		browser: Option<BrowserBinding>,
	) -> AuthorizeOutcome {
		match self.run(Parameters(parameters), browser).await {
			Ok(outcome) => outcome,
			Err(refusal) => AuthorizeOutcome::Refused(refusal),
		}
	}

	async fn run(
		&self,
		mut parameters: Parameters,
		browser: Option<BrowserBinding>,
	) -> Result<AuthorizeOutcome, PageRefusal> {
		let client = self.client(&parameters).await?;
		if parameters.is_repeated("redirect_uri") {
			return Err(PageRefusal::UnregisteredRedirectUri);
		}
		let in_query = parameters
			.single("redirect_uri")
			.map(|raw| registered(raw, &client))
			.transpose()?;
		if !client.is_active() {
			return Err(PageRefusal::InactiveClient);
		}
		let request = parameters.single("request").map(str::to_owned);
		// Only a request object can still bring the URI.
		if in_query.is_none() && request.is_none() {
			return Err(PageRefusal::MissingRedirectUri);
		}
		let fail = |parameters: &Parameters, error| match &in_query {
			Some(uri) => Ok(Target {
				uri: uri.clone(),
				state: parameters.echoed_state(),
				issuer: &self.ports.issuer,
			}
			.error(error)),
			None => Err(PageRefusal::MissingRedirectUri),
		};
		if parameters.has_repetitions() {
			return fail(&parameters, ProtocolError::InvalidRequest);
		}
		if parameters.single("request_uri").is_some() {
			return fail(&parameters, ProtocolError::RequestUriNotSupported);
		}
		if let Some(request) = request {
			let response_type = parameters.single("response_type");
			let object = match self
				.ports
				.request_objects
				.open(&client, response_type, &request)
				.await
			{
				Ok(object) => object,
				Err(RequestObjectError::Invalid) => {
					return fail(&parameters, ProtocolError::InvalidRequestObject);
				}
				Err(RequestObjectError::Unavailable) => {
					return fail(&parameters, ProtocolError::TemporarilyUnavailable);
				}
			};
			// The URI of the object is trusted as little as any other.
			if let Some(Value::String(raw)) = object.get("redirect_uri") {
				registered(raw, &client)?;
			}
			if let Err(error) = parameters.supersede(&object) {
				return fail(&parameters, error);
			}
		}
		let uri = match parameters.single("redirect_uri") {
			Some(raw) => registered(raw, &client)?,
			None => return Err(PageRefusal::MissingRedirectUri),
		};
		let target = Target {
			uri,
			state: parameters.echoed_state(),
			issuer: &self.ports.issuer,
		};
		let validated = match self
			.validate(&parameters, &client, target.uri.clone())
			.await
		{
			Ok(validated) => validated,
			Err(error) => return Ok(target.error(error)),
		};
		Ok(match self.open(validated, browser).await {
			Ok(started) => AuthorizeOutcome::Started(started),
			// Nothing was saved (BR-027).
			Err(_) => target.error(ProtocolError::TemporarilyUnavailable),
		})
	}

	/// FR-002, FR-105: the client is read now, on every request.
	async fn client(&self, parameters: &Parameters) -> Result<RegisteredClient, PageRefusal> {
		let client_id = parameters
			.single("client_id")
			.ok_or(PageRefusal::MissingClient)?;
		match self.ports.clients.find(client_id).await {
			Ok(Some(client)) => Ok(client),
			Ok(None) => Err(PageRefusal::UnknownClient),
			Err(_) => Err(PageRefusal::Unavailable),
		}
	}

	/// FR-007 to FR-023, FR-030, FR-031, FR-123.
	async fn validate(
		&self,
		parameters: &Parameters,
		client: &RegisteredClient,
		redirect_uri: RedirectUri,
	) -> Result<RequestParameters, ProtocolError> {
		use ProtocolError::InvalidRequest;

		if parameters.has_unreadable_text() {
			return Err(InvalidRequest);
		}
		match parameters.single("response_type") {
			Some("code") => {}
			Some(_) => return Err(ProtocolError::UnsupportedResponseType),
			None => return Err(InvalidRequest),
		}
		if !client.allows_grant("authorization_code") {
			return Err(ProtocolError::UnauthorizedClient);
		}
		if parameters
			.single("response_mode")
			.is_some_and(|mode| mode != "query")
		{
			return Err(InvalidRequest);
		}
		let state = parameters
			.single("state")
			.map(State::parse)
			.transpose()
			.map_err(|_| InvalidRequest)?;
		let nonce = parameters
			.single("nonce")
			.map(Nonce::parse)
			.transpose()
			.map_err(|_| InvalidRequest)?;
		let code_challenge = CodeChallenge::parse(
			parameters.single("code_challenge"),
			parameters.single("code_challenge_method"),
		)?;
		let max_age = parameters
			.single("max_age")
			.map(MaxAge::parse)
			.transpose()?;
		let prompt = parameters
			.single("prompt")
			.map(PromptSet::parse)
			.transpose()?
			.unwrap_or_default();
		let claims = claims(parameters)?;
		let requested = parameters
			.single("scope")
			.map(ScopeSet::parse)
			.transpose()
			.map_err(|_| ProtocolError::InvalidScope)?;
		let scopes = ScopeSet::resolve(requested.as_ref(), &client.scopes)?;
		let resources = self.ports.resources.resolve(&parameters.all("resource"))?;
		let login_hint = parameters.single("login_hint");
		if login_hint.is_some_and(|hint| hint.chars().count() > MAX_LOGIN_HINT_CHARS) {
			return Err(InvalidRequest);
		}
		// Decision D-09: an essential `acr` is what `authentication` is asked for.
		let essential = claims.essential_acr_values();
		let acr_values = if essential.is_empty() {
			parameters
				.single("acr_values")
				.map(Acr::filter_values)
				.unwrap_or_default()
		} else {
			essential
		};
		let id_token_hint_sub = self.hinted_subject(parameters).await?;
		Ok(RequestParameters {
			client_id: client.client_id.clone(),
			redirect_uri,
			state,
			nonce,
			code_challenge,
			scopes,
			resources,
			claims,
			prompt,
			max_age,
			acr_values,
			login_hint: login_hint.map(str::to_owned),
			id_token_hint_sub,
		})
	}

	async fn hinted_subject(
		&self,
		parameters: &Parameters,
	) -> Result<Option<Subject>, ProtocolError> {
		let Some(token) = parameters.single("id_token_hint") else {
			return Ok(None);
		};
		match self.ports.id_token_hints.verify(token).await {
			Ok(hint) => Ok(Some(hint.sub)),
			Err(IdTokenHintError::Invalid) => Err(ProtocolError::InvalidRequest),
			Err(IdTokenHintError::Unavailable) => Err(ProtocolError::TemporarilyUnavailable),
		}
	}

	/// FR-032: saves the pending request and hands the browser over.
	async fn open(
		&self,
		parameters: RequestParameters,
		browser: Option<BrowserBinding>,
	) -> Result<StartedAuthorization, DomainError> {
		let entropy = self.ports.entropy.as_ref();
		let request_id = PendingRequestId::from_entropy(random(entropy)?);
		let browser = match browser {
			Some(browser) => browser,
			None => BrowserBinding::from_entropy(random(entropy)?),
		};
		let request = PendingAuthorizationRequest::open(
			request_id.hash(),
			browser.hash(),
			parameters,
			self.ports.clock.now(),
		);
		let mut tx = self.ports.uow.begin().await?;
		tx.pending_requests().insert(&request).await?;
		tx.commit().await?;
		let location = self.ports.interaction.authentication_location(&request_id);
		Ok(StartedAuthorization {
			request_id,
			browser,
			location,
		})
	}
}

/// FR-004: character by character.
fn registered(raw: &str, client: &RegisteredClient) -> Result<RedirectUri, PageRefusal> {
	RedirectUri::matching(raw, &client.redirect_uris).ok_or(PageRefusal::UnregisteredRedirectUri)
}

/// FR-016. Names and values are stored, so they must be readable text.
fn claims(parameters: &Parameters) -> Result<RequestedClaims, ProtocolError> {
	let Some(raw) = parameters.single("claims") else {
		return Ok(RequestedClaims::default());
	};
	let claims = parse_claims(raw)?;
	let bad =
		claims.userinfo.iter().chain(&claims.id_token).any(|claim| {
			unreadable(&claim.name) || claim.values.iter().any(|value| unreadable(value))
		});
	if bad {
		Err(ProtocolError::InvalidRequest)
	} else {
		Ok(claims)
	}
}
