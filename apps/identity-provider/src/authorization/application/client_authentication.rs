//! Client authentication (US-008, FR-048 to FR-052), shared by the token,
//! revocation and introspection endpoints (FR-088, FR-094).

use std::fmt;
use std::sync::Arc;

use base64::Engine;
use base64::engine::general_purpose::{STANDARD, URL_SAFE_NO_PAD};
use serde_json::{Map, Value};
use zeroize::Zeroizing;

use super::ports::{AuthMethod, ClientDirectory, Clock, RegisteredClient, UnitOfWork};
use super::request_form::is_unreadable;
use super::{ClientCrypto, RequestForm, record_rejection};
use crate::authorization::domain::{
	AttemptKey, AuditContext, ClientId, RejectionReason, UsedAssertion,
};
use crate::shared_kernel::{DomainError, Timestamp};

/// Furthest `exp` of a `client_assertion` from now, which also bounds how long
/// its `jti` is remembered.
pub const MAX_ASSERTION_SECS: i64 = 600;

const ASSERTION_TYPE: &str = "urn:ietf:params:oauth:client-assertion-type:jwt-bearer";
/// Tolerated clock skew for `nbf` and `iat`.
const SKEW_SECS: i64 = 60;

enum Credential {
	None,
	Basic(Zeroizing<String>),
	Post(Zeroizing<String>),
	Assertion(String),
	/// More than one method, or one that cannot be read.
	Unusable,
}

/// What a request presented to authenticate its client. `Debug` is redacted.
pub struct PresentedCredentials {
	client_id: Option<String>,
	via_header: bool,
	credential: Credential,
}

impl fmt::Debug for PresentedCredentials {
	fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
		f.write_str("PresentedCredentials(<redacted>)")
	}
}

impl PresentedCredentials {
	/// `authorization` holds the values of every `Authorization` header.
	pub fn read(authorization: &[String], form: &RequestForm) -> Self {
		let basic = match authorization {
			[only] => parse_basic(only),
			_ => None,
		};
		let secret = form.first("client_secret");
		let assertion = form.first("client_assertion");
		let assertion_type = form.first("client_assertion_type");
		let jwt = assertion.is_some() || assertion_type.is_some();
		let methods = authorization.len() + usize::from(secret.is_some()) + usize::from(jwt);
		let in_body = form.first("client_id");
		let subject = assertion.and_then(unverified_subject);
		let client_id = basic
			.as_ref()
			.map(|(id, _)| id.clone())
			.or_else(|| in_body.map(str::to_owned))
			.or_else(|| subject.clone());
		// A `client_id` in the body names the client that authenticates.
		let agrees = in_body.is_none_or(|id| {
			basic.as_ref().is_none_or(|(basic, _)| basic == id)
				&& subject.as_ref().is_none_or(|subject| subject == id)
		});
		let credential = match (basic, secret, assertion) {
			_ if methods > 1 || !agrees => Credential::Unusable,
			(Some((_, secret)), ..) => Credential::Basic(secret),
			_ if !authorization.is_empty() => Credential::Unusable,
			(None, Some(secret), _) => Credential::Post(Zeroizing::new(secret.to_owned())),
			(None, None, Some(assertion)) if assertion_type == Some(ASSERTION_TYPE) => {
				Credential::Assertion(assertion.to_owned())
			}
			_ if jwt => Credential::Unusable,
			_ => Credential::None,
		};
		Self {
			client_id,
			via_header: !authorization.is_empty(),
			credential,
		}
	}

	/// The `client_id` the request claims, not yet proven.
	pub fn client_id(&self) -> Option<&str> {
		self.client_id.as_deref()
	}
}

/// `Authorization: Basic`, whose two parts are form-urlencoded before the
/// Base64 (RFC 6749, 2.3.1).
fn parse_basic(header: &str) -> Option<(String, Zeroizing<String>)> {
	let (scheme, encoded) = header.split_once(' ')?;
	if !scheme.eq_ignore_ascii_case("basic") {
		return None;
	}
	let decoded = Zeroizing::new(STANDARD.decode(encoded.trim()).ok()?);
	let (id, secret) = std::str::from_utf8(&decoded).ok()?.split_once(':')?;
	let id = form_decode(id)?;
	let secret = Zeroizing::new(form_decode(secret)?);
	(!id.is_empty() && !is_unreadable(&id) && !is_unreadable(&secret)).then_some((id, secret))
}

/// `None` for a malformed escape or for bytes that are not UTF-8.
fn form_decode(encoded: &str) -> Option<String> {
	let mut bytes = encoded.bytes();
	let mut decoded = Vec::with_capacity(encoded.len());
	while let Some(byte) = bytes.next() {
		decoded.push(match byte {
			b'+' => b' ',
			b'%' => {
				let digit = |b: u8| char::from(b).to_digit(16);
				let high = digit(bytes.next()?)?;
				let low = digit(bytes.next()?)?;
				u8::try_from(high * 16 + low).ok()?
			}
			other => other,
		});
	}
	String::from_utf8(decoded).ok()
}

fn claims_of(payload: &[u8]) -> Option<Map<String, Value>> {
	serde_json::from_slice(payload).ok()
}

/// The `sub` of an assertion **not yet verified**: only to know who to verify.
fn unverified_subject(assertion: &str) -> Option<String> {
	let payload = URL_SAFE_NO_PAD.decode(assertion.split('.').nth(1)?).ok()?;
	claims_of(&payload)?.get("sub")?.as_str().map(str::to_owned)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ClientAuthError {
	/// `invalid_client`; `via_header` selects 401 over 400 (FR-052).
	Invalid { via_header: bool },
	/// A dependency did not answer (FR-120).
	Unavailable(DomainError),
}

impl From<DomainError> for ClientAuthError {
	fn from(error: DomainError) -> Self {
		Self::Unavailable(error)
	}
}

pub struct ClientAuthenticator {
	ports: ClientAuthenticatorPorts,
}

pub struct ClientAuthenticatorPorts {
	pub clients: Arc<dyn ClientDirectory>,
	pub crypto: ClientCrypto,
	pub uow: Arc<dyn UnitOfWork>,
	pub clock: Arc<dyn Clock>,
	pub issuer: String,
	/// URL of the token endpoint, accepted as `aud` with the issuer.
	pub token_endpoint: String,
}

impl ClientAuthenticator {
	pub fn new(ports: ClientAuthenticatorPorts) -> Self {
		Self { ports }
	}

	/// The active client that proved to be the caller, with its registered
	/// method only (FR-048).
	///
	/// A refusal is recorded here, audit and outbox in one transaction
	/// (FR-117, FR-138), with a failure of `attempts` if the endpoint limits
	/// them (only the token endpoint does, FR-109). If it cannot be recorded
	/// the answer is `Unavailable`.
	pub async fn authenticate(
		&self,
		presented: &PresentedCredentials,
		context: &AuditContext,
		attempts: Option<&AttemptKey>,
	) -> Result<RegisteredClient, ClientAuthError> {
		if let Some(client) = self.verify(presented).await? {
			return Ok(client);
		}
		record_rejection(
			self.ports.uow.as_ref(),
			RejectionReason::ClientAuthenticationFailed,
			presented.client_id(),
			self.ports.clock.now(),
			context,
			attempts,
		)
		.await?;
		Err(ClientAuthError::Invalid {
			via_header: presented.via_header,
		})
	}

	/// `None`: `invalid_client`.
	async fn verify(
		&self,
		presented: &PresentedCredentials,
	) -> Result<Option<RegisteredClient>, DomainError> {
		if matches!(presented.credential, Credential::Unusable) {
			return Ok(None);
		}
		let Some(client_id) = presented.client_id() else {
			return Ok(None);
		};
		let Some(client) = self.ports.clients.find(client_id).await? else {
			return Ok(None);
		};
		// Read at each request (FR-105); `verify_secret` does not look at it.
		if !client.is_active() {
			return Ok(None);
		}
		let proven = match (&presented.credential, client.auth_method) {
			(Credential::Basic(secret), AuthMethod::SecretBasic)
			| (Credential::Post(secret), AuthMethod::SecretPost) => {
				self.ports.clients.verify_secret(client_id, secret).await?
			}
			// Without an assertion or secret, the `client_id` came in the body.
			(Credential::None, AuthMethod::None) => true,
			(Credential::Assertion(assertion), AuthMethod::PrivateKeyJwt) => {
				self.verify_assertion(&client, assertion).await?
			}
			_ => false,
		};
		Ok(proven.then_some(client))
	}

	/// FR-050. Without the keys of the client it fails closed: a stale copy is
	/// never used (decision D-06).
	async fn verify_assertion(
		&self,
		client: &RegisteredClient,
		assertion: &str,
	) -> Result<bool, DomainError> {
		let Ok(verified) = self
			.ports
			.crypto
			.verify(assertion, &client.keys, &client.assertion_algs())
			.await
		else {
			return Ok(false);
		};
		let now = self.ports.clock.now();
		let Some(used) = self.accept_claims(&client.client_id, &verified.payload, now) else {
			return Ok(false);
		};
		let mut tx = self.ports.uow.begin().await?;
		let new = tx.used_assertions().record_if_new(&used, now).await?;
		tx.commit().await?;
		Ok(new)
	}

	fn accept_claims(
		&self,
		client_id: &ClientId,
		payload: &[u8],
		now: Timestamp,
	) -> Option<UsedAssertion> {
		let claims = claims_of(payload)?;
		let text = |name: &str| claims.get(name).and_then(Value::as_str);
		let is_client = |name| text(name) == Some(client_id.as_str());
		if !is_client("iss") || !is_client("sub") {
			return None;
		}
		let accepted = |value: &Value| {
			value
				.as_str()
				.is_some_and(|aud| aud == self.ports.issuer || aud == self.ports.token_endpoint)
		};
		let audience = claims.get("aud")?;
		if !audience
			.as_array()
			.map_or_else(|| accepted(audience), |all| all.iter().any(accepted))
		{
			return None;
		}
		// A NumericDate may carry a fraction.
		let instant = |value: &Value| value.as_f64().map(|secs| secs.floor() as i64);
		let expires = instant(claims.get("exp")?)?;
		let now = now.epoch_secs();
		if expires <= now || expires > now.saturating_add(MAX_ASSERTION_SECS) {
			return None;
		}
		for name in ["nbf", "iat"] {
			if let Some(value) = claims.get(name)
				&& instant(value)? > now + SKEW_SECS
			{
				return None;
			}
		}
		UsedAssertion::new(
			client_id.clone(),
			text("jti")?,
			Timestamp::from_epoch_secs(expires),
		)
		.ok()
	}
}
