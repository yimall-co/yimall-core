//! RP-initiated logout (US-016: FR-098 to FR-104). This context only
//! orchestrates: `authentication` confirms and closes the session (BR-022),
//! and its notice revokes the tokens (FR-102).

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use super::ports::{
	ClientDirectory, Clock, Entropy, InteractionEntry, RegisteredClient, UnitOfWork, random,
};
use super::{ClientRedirect, IdTokenHintError, IdTokenHints, PageRefusal};
use crate::authorization::domain::{
	BrowserBinding, LogoutRequest, LogoutRequestData, MAX_LOGIN_HINT_CHARS, PendingRequestId,
	RedirectUri, State,
};
use crate::shared_kernel::DomainError;

/// What starting a logout ends in.
#[derive(Debug)]
pub enum LogoutStart {
	/// The error page: nothing is closed.
	Refused(PageRefusal),
	/// To `authentication`, with the cookie that ties it to this browser.
	Confirm {
		location: String,
		browser: BrowserBinding,
	},
}

/// What the browser gets once the logout proceeded.
#[derive(Debug)]
pub enum LogoutEnd {
	Refused(PageRefusal),
	/// Back to the client (FR-103).
	Redirect(ClientRedirect),
	/// The signed-out page (FR-104).
	SignedOut(String),
}

pub struct LogoutPorts {
	pub clients: Arc<dyn ClientDirectory>,
	pub id_token_hints: IdTokenHints,
	pub uow: Arc<dyn UnitOfWork>,
	pub interaction: Arc<dyn InteractionEntry>,
	pub entropy: Arc<dyn Entropy>,
	pub clock: Arc<dyn Clock>,
}

pub struct Logout {
	ports: LogoutPorts,
}

impl Logout {
	pub fn new(ports: LogoutPorts) -> Self {
		Self { ports }
	}

	/// `parameters` are the decoded pairs of the query or of the form;
	/// `browser` is the binding cookie the request already carries.
	pub async fn start(
		&self,
		parameters: Vec<(String, String)>,
		browser: Option<BrowserBinding>,
	) -> LogoutStart {
		self.open(parameters, browser)
			.await
			.unwrap_or_else(LogoutStart::Refused)
	}

	async fn open(
		&self,
		parameters: Vec<(String, String)>,
		browser: Option<BrowserBinding>,
	) -> Result<LogoutStart, PageRefusal> {
		use PageRefusal::{InvalidIdTokenHint, InvalidLogoutRequest, Unavailable};

		let parameters = readable(parameters)?;
		let value = |name: &str| parameters.get(name).map(String::as_str);
		let state = value("state")
			.map(State::parse)
			.transpose()
			.map_err(|_| InvalidLogoutRequest)?;
		let logout_hint = value("logout_hint");
		if logout_hint.is_some_and(|hint| hint.chars().count() > MAX_LOGIN_HINT_CHARS) {
			return Err(InvalidLogoutRequest);
		}
		// FR-099: a hint that cannot be trusted closes nothing.
		let hint = match value("id_token_hint") {
			Some(token) => Some(self.ports.id_token_hints.verify(token).await.map_err(
				|error| match error {
					IdTokenHintError::Invalid => InvalidIdTokenHint,
					IdTokenHintError::Unavailable => Unavailable,
				},
			)?),
			None => None,
		};
		let asked = value("client_id");
		if let (Some(asked), Some(hint)) = (asked, &hint)
			&& !hint.audience.iter().any(|aud| aud == asked)
		{
			return Err(InvalidIdTokenHint);
		}
		// FR-103: the client of the request or, without one, of the hint.
		let named = asked.or_else(|| match hint.as_ref().map(|h| h.audience.as_slice()) {
			Some([only]) => Some(only),
			_ => None,
		});
		let client = match named {
			Some(id) => self
				.ports
				.clients
				.find(id)
				.await
				.map_err(|_| Unavailable)?
				.filter(RegisteredClient::is_active),
			None => None,
		};
		// FR-103, FR-104: only an exactly registered URI is ever followed.
		let redirect_uri = client.as_ref().and_then(|client| {
			RedirectUri::matching(
				value("post_logout_redirect_uri")?,
				&client.post_logout_redirect_uris,
			)
		});

		let entropy = self.ports.entropy.as_ref();
		let id = PendingRequestId::from_entropy(random(entropy).map_err(|_| Unavailable)?);
		let browser = match browser {
			Some(browser) => browser,
			None => BrowserBinding::from_entropy(random(entropy).map_err(|_| Unavailable)?),
		};
		let request = LogoutRequest::open(LogoutRequestData {
			id: id.hash(),
			browser: browser.hash(),
			client_id: client.map(|client| client.client_id),
			redirect_uri,
			state,
			sub: hint.map(|hint| hint.sub),
			logout_hint: logout_hint.map(str::to_owned),
			created_at: self.ports.clock.now(),
			done_at: None,
			completed_at: None,
		});
		self.save_new(&request).await.map_err(|_| Unavailable)?;
		Ok(LogoutStart::Confirm {
			location: self.ports.interaction.logout_location(&id),
			browser,
		})
	}

	async fn save_new(&self, request: &LogoutRequest) -> Result<(), DomainError> {
		let mut tx = self.ports.uow.begin().await?;
		tx.logout_requests().insert(request).await?;
		tx.commit().await
	}

	/// The browser comes back from `authentication`. Answered once, only to
	/// the browser that asked (decision D-01) and only after the logout
	/// proceeded.
	pub async fn finish(&self, id: &str, browser: Option<BrowserBinding>) -> LogoutEnd {
		let request = match self.complete(id, browser).await {
			Ok(request) => request,
			Err(refusal) => return LogoutEnd::Refused(refusal),
		};
		let data = request.data();
		let (Some(client_id), Some(uri)) = (&data.client_id, &data.redirect_uri) else {
			return self.signed_out();
		};
		// Read again: the client may have changed. The session is closed by
		// now, so any doubt ends in the signed-out page.
		match self.ports.clients.find(client_id.as_str()).await {
			Ok(Some(client))
				if client.is_active()
					&& RedirectUri::matching(uri.as_str(), &client.post_logout_redirect_uris)
						.is_some() =>
			{
				let state = data.state.as_ref().map(State::as_str);
				LogoutEnd::Redirect(ClientRedirect::logout(uri, state))
			}
			_ => self.signed_out(),
		}
	}

	fn signed_out(&self) -> LogoutEnd {
		LogoutEnd::SignedOut(self.ports.interaction.signed_out_location())
	}

	async fn complete(
		&self,
		id: &str,
		browser: Option<BrowserBinding>,
	) -> Result<LogoutRequest, PageRefusal> {
		use PageRefusal::{OtherBrowser, Unavailable, UnusableRequest};

		let id = PendingRequestId::parse(id).ok_or(UnusableRequest)?;
		let now = self.ports.clock.now();
		let mut tx = self.ports.uow.begin().await.map_err(|_| Unavailable)?;
		let mut request = tx
			.logout_requests()
			.find_for_update(&id.hash())
			.await
			.map_err(|_| Unavailable)?
			.ok_or(UnusableRequest)?;
		if !browser.is_some_and(|browser| request.data().browser.matches(&browser.hash())) {
			return Err(OtherBrowser);
		}
		request.complete(now).map_err(|_| UnusableRequest)?;
		tx.logout_requests()
			.save(&request)
			.await
			.map_err(|_| Unavailable)?;
		tx.commit().await.map_err(|_| Unavailable)?;
		Ok(request)
	}
}

/// The parameters by name; one without value counts as omitted. A repeated or
/// unreadable one refuses the request (as FR-007 does for `/authorize`).
fn readable(pairs: Vec<(String, String)>) -> Result<HashMap<String, String>, PageRefusal> {
	let unreadable = |text: &str| {
		text.chars()
			.any(|c| c.is_control() || c == char::REPLACEMENT_CHARACTER)
	};
	let mut seen = HashSet::new();
	let mut parameters = HashMap::new();
	for (name, value) in pairs {
		if unreadable(&name) || unreadable(&value) || !seen.insert(name.clone()) {
			return Err(PageRefusal::InvalidLogoutRequest);
		}
		if !value.is_empty() {
			parameters.insert(name, value);
		}
	}
	Ok(parameters)
}
