//! Contract with `authorization` (FR-001, FR-003, FR-004, FR-005, BR-019):
//! both contexts pass control by browser redirection with an opaque
//! identifier. These two ports model what this context needs from it; the
//! adapter is `infrastructure::AuthorizationAcl`.

use async_trait::async_trait;
use thiserror::Error;

use crate::authentication::domain::{Acr, CloseCause, SessionId, Subject};
use crate::shared_kernel::Timestamp;

/// Longest identifier accepted for a pending request.
pub const MAX_REQUEST_ID_CHARS: usize = 128;

/// Opaque identifier of a pending request, issued by `authorization`
/// (BR-019). Only its shape is checked: visible URL-safe ASCII.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct PendingRequestId(String);

impl PendingRequestId {
	/// `None` if the text cannot be an identifier (empty, too long or with
	/// characters outside `A-Z a-z 0-9 - . _ ~`). A caller treats it like a
	/// request that does not exist (FR-002).
	pub fn parse(raw: &str) -> Option<Self> {
		let valid = !raw.is_empty()
			&& raw.len() <= MAX_REQUEST_ID_CHARS
			&& raw
				.bytes()
				.all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'.' | b'_' | b'~'));
		valid.then(|| Self(raw.to_owned()))
	}

	pub fn as_str(&self) -> &str {
		&self.0
	}
}

/// A value of the `prompt` parameter (glossary). `consent` belongs to
/// `consent-and-grants` and is carried but ignored here.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Prompt {
	None,
	Login,
	Consent,
	SelectAccount,
	Create,
}

impl Prompt {
	pub fn parse(raw: &str) -> Option<Self> {
		match raw {
			"none" => Some(Self::None),
			"login" => Some(Self::Login),
			"consent" => Some(Self::Consent),
			"select_account" => Some(Self::SelectAccount),
			"create" => Some(Self::Create),
			_ => None,
		}
	}
}

/// The `prompt` of a request: a set of values.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PromptSet(Vec<Prompt>);

impl PromptSet {
	pub fn new(values: impl IntoIterator<Item = Prompt>) -> Self {
		Self(values.into_iter().collect())
	}

	/// The values of a space-delimited `prompt` parameter; unknown ones are
	/// ignored (`authorization` already validated the request).
	pub fn parse(raw: &str) -> Self {
		Self(
			raw.split_ascii_whitespace()
				.filter_map(Prompt::parse)
				.collect(),
		)
	}

	pub fn contains(&self, prompt: Prompt) -> bool {
		self.0.contains(&prompt)
	}
}

/// What FR-001 says this context reads from a pending request. Already
/// validated by `authorization` (section 8).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PendingRequest {
	pub id: PendingRequestId,
	pub prompt: PromptSet,
	/// Seconds; `0` always re-authenticates (FR-009).
	pub max_age: Option<u64>,
	/// The admitted `acr_values`; empty when the request asks for none.
	pub acr_values: Vec<Acr>,
	/// Raw `login_hint`: this context decides if it has the shape of an email
	/// (FR-015).
	pub login_hint: Option<String>,
	/// `sub` of the `id_token_hint`, already validated by `authorization`.
	pub id_token_hint_sub: Option<Subject>,
	/// The `client_id` of the request, for the audit event (FR-086: «`client_id`
	/// si hay solicitud»). FR-001 does not list it among what this context
	/// reads; the provisional contract with `authorization` gains it (doubt
	/// of T-07a). Only the audit uses it.
	pub client_id: Option<String>,
}

/// What `authorization` asks to close (FR-101 of that context).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RequestedLogout {
	/// `sub` of the `id_token_hint`, already validated by `authorization`.
	pub sub: Option<Subject>,
	pub logout_hint: Option<String>,
}

/// `authorization` did not answer (FR-090): the caller fails closed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
#[error("authorization did not answer")]
pub struct PendingRequestUnavailable;

/// Read side of the pending request (FR-001, FR-002).
#[async_trait]
pub trait PendingAuthorizationRequest: Send + Sync {
	/// The pending request, or `None` if it does not exist or has expired
	/// (BR-026 of `authorization`: it lives 10 minutes). Both cases look the
	/// same (FR-002).
	async fn find(
		&self,
		id: &PendingRequestId,
	) -> Result<Option<PendingRequest>, PendingRequestUnavailable>;

	/// The logout with that identifier, or `None` if it does not exist,
	/// expired or was already answered.
	async fn find_logout(
		&self,
		id: &PendingRequestId,
	) -> Result<Option<RequestedLogout>, PendingRequestUnavailable>;
}

/// An authenticated user (FR-003). The `amr` is not stored: it derives from
/// the `acr` (BR-005).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AuthenticationResult {
	pub sub: Subject,
	pub auth_time: Timestamp,
	pub acr: Acr,
	pub sid: SessionId,
}

/// Result without a user (section 11 glossary, section 15).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NoUserResult {
	/// The user cancelled (FR-004).
	Cancelled,
	LoginRequired,
	AccountSelectionRequired,
	InteractionRequired,
}

/// What is handed back to `authorization`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AuthenticationOutcome {
	Authenticated(AuthenticationResult),
	NoUser(NoUserResult),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum ResultSinkError {
	/// The pending request no longer exists (it expired).
	#[error("the pending request no longer exists")]
	RequestGone,
	/// `authorization` did not answer (FR-090).
	#[error("authorization did not answer")]
	Unavailable,
}

/// Write side: "return to `authorization`" (FR-003, FR-004, FR-005).
#[async_trait]
pub trait AuthorizationResultSink: Send + Sync {
	/// Registers the outcome in the pending request. The interface then sends
	/// the browser to [`Self::return_location`].
	async fn deliver(
		&self,
		id: &PendingRequestId,
		outcome: AuthenticationOutcome,
	) -> Result<(), ResultSinkError>;

	/// Notice of a session that ended (FR-052, FR-053, BR-026): its `sid` and
	/// the cause, so `authorization` revokes the tokens of the session,
	/// `offline_access` included. Only what those requirements state: no
	/// request identifier, `sub` or other field. It may be delivered more than
	/// once for the same session (at least once): `authorization` must treat a
	/// repeat as already revoked. `Unavailable` if it did not answer (FR-090);
	/// `RequestGone` is never returned.
	async fn session_closed(
		&self,
		sid: &SessionId,
		cause: CloseCause,
	) -> Result<(), ResultSinkError>;

	/// Where the browser goes once the outcome of `id` was delivered
	/// (BR-019).
	fn return_location(&self, id: &PendingRequestId) -> String;

	/// The requested logout proceeded: its session was closed, or there was
	/// none to close.
	async fn logout_done(&self, id: &PendingRequestId) -> Result<(), ResultSinkError>;

	/// Where the browser goes after [`Self::logout_done`].
	fn logout_return_location(&self, id: &PendingRequestId) -> String;
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn the_ports_are_object_safe_and_thread_safe() {
		fn assert_send_sync<T: Send + Sync + ?Sized>() {}
		assert_send_sync::<dyn PendingAuthorizationRequest>();
		assert_send_sync::<dyn AuthorizationResultSink>();
	}

	#[test]
	fn only_url_safe_visible_identifiers_up_to_128_chars_parse() {
		for good in ["req-1", "A.b_c~9", &"a".repeat(128)] {
			assert_eq!(PendingRequestId::parse(good).unwrap().as_str(), good);
		}
		for bad in ["", "a b", "a/b", "a?b", "é", "a\n", &"a".repeat(129)] {
			assert!(PendingRequestId::parse(bad).is_none(), "{bad:?}");
		}
	}

	#[test]
	fn a_prompt_parameter_splits_on_whitespace_and_ignores_unknown_values() {
		let set = PromptSet::parse("login  select_account bogus");
		assert!(set.contains(Prompt::Login) && set.contains(Prompt::SelectAccount));
		assert!(!set.contains(Prompt::None) && !set.contains(Prompt::Create));
		assert!(!PromptSet::parse("").contains(Prompt::Login));
		for (raw, prompt) in [
			("none", Prompt::None),
			("consent", Prompt::Consent),
			("create", Prompt::Create),
		] {
			assert!(PromptSet::parse(raw).contains(prompt), "{raw}");
		}
	}
}
