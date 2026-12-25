//! Userinfo (US-013, FR-081 to FR-087).

use std::fmt;
use std::sync::Arc;

use serde_json::{Map, Value, json};

use super::ports::{AccountDirectory, OptionalAlg, ProfileClaims, RegisteredClient, TokenSigner};
use super::{AccessTokenInspector, ClientCrypto, user_claim};
use crate::authorization::domain::{RequestedClaims, Scope, ScopeSet};
use crate::shared_kernel::DomainError;

/// The claims of each scope that `identity-and-accounts` holds (OpenID Connect
/// Core 5.4).
const PROFILE_CLAIMS: &[&str] = &[
	"name",
	"given_name",
	"family_name",
	"preferred_username",
	"birthdate",
	"updated_at",
];
const EMAIL_CLAIMS: &[&str] = &["email", "email_verified"];

/// The claims of the user, in the form the client registered. `Debug` is
/// redacted: personal data.
#[derive(Clone, PartialEq, Eq)]
pub enum UserInfoResponse {
	Json(Map<String, Value>),
	/// Signed, encrypted or both (`application/jwt`).
	Jwt(String),
}

impl fmt::Debug for UserInfoResponse {
	fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
		f.write_str("UserInfoResponse(<redacted>)")
	}
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UserInfoError {
	InvalidToken,
	InsufficientScope,
	/// FR-120.
	Unavailable,
}

impl From<DomainError> for UserInfoError {
	fn from(_: DomainError) -> Self {
		Self::Unavailable
	}
}

pub struct UserInfoPorts {
	pub inspector: Arc<AccessTokenInspector>,
	pub accounts: Arc<dyn AccountDirectory>,
	pub signer: Arc<dyn TokenSigner>,
	pub crypto: ClientCrypto,
}

pub struct UserInfo {
	ports: UserInfoPorts,
}

impl UserInfo {
	pub fn new(ports: UserInfoPorts) -> Self {
		Self { ports }
	}

	/// The client and the account are checked at every call.
	pub async fn handle(&self, token: &str) -> Result<UserInfoResponse, UserInfoError> {
		let ports = &self.ports;
		let Some((record, client)) = ports.inspector.live(token).await? else {
			return Err(UserInfoError::InvalidToken);
		};
		let data = &record.data().token;
		if !data.audience.contains(ports.inspector.issuer()) {
			return Err(UserInfoError::InvalidToken);
		}
		if !data.scopes.contains(Scope::OPENID) {
			return Err(UserInfoError::InsufficientScope);
		}
		let Some(sub) = data.subject.user() else {
			return Err(UserInfoError::InvalidToken);
		};
		let account = ports.accounts.find(sub).await?;
		let Some(account) = account.filter(|account| account.is_active()) else {
			return Err(UserInfoError::InvalidToken);
		};
		let mut claims = claims_of(&account.claims, &data.scopes, &data.claims);
		claims.insert("sub".to_owned(), json!(sub.as_str()));
		self.respond(claims, &client).await
	}

	/// FR-086, FR-087: signed, then encrypted, as registered. A registered
	/// `none` means no signature: plain JSON.
	async fn respond(
		&self,
		mut claims: Map<String, Value>,
		client: &RegisteredClient,
	) -> Result<UserInfoResponse, UserInfoError> {
		let signing = match client.userinfo_alg {
			Some(OptionalAlg::Signed(alg)) => Some(alg),
			Some(OptionalAlg::None) | None => None,
		};
		let signed = match signing {
			Some(alg) => {
				let issuer = self.ports.inspector.issuer();
				claims.insert("iss".to_owned(), json!(issuer));
				claims.insert("aud".to_owned(), json!(client.client_id.as_str()));
				let payload = Value::Object(claims.clone()).to_string();
				let signer = &self.ports.signer;
				Some(signer.sign(alg, Some("JWT"), payload.as_bytes()).await?)
			}
			None => None,
		};
		let Some(with) = client.userinfo_encryption else {
			return Ok(signed.map_or(UserInfoResponse::Json(claims), UserInfoResponse::Jwt));
		};
		let (payload, cty) = match signed {
			Some(jwt) => (jwt, Some("JWT")),
			None => (Value::Object(claims).to_string(), None),
		};
		// Never in clear when it cannot be encrypted.
		self.ports
			.crypto
			.encrypt(payload.as_bytes(), cty, with, &client.keys)
			.await
			.map(UserInfoResponse::Jwt)
			.map_err(|_| UserInfoError::Unavailable)
	}
}

/// FR-085: the claims of the granted scopes and of the `userinfo` part of
/// `claims` that the account has.
fn claims_of(
	profile: &ProfileClaims,
	scopes: &ScopeSet,
	requested: &RequestedClaims,
) -> Map<String, Value> {
	let by_scope = [
		(Scope::PROFILE, PROFILE_CLAIMS),
		(Scope::EMAIL, EMAIL_CLAIMS),
	]
	.into_iter()
	.filter(|(scope, _)| scopes.contains(scope))
	.flat_map(|(_, names)| names.iter().copied());
	by_scope
		.chain(requested.userinfo.iter().map(|claim| claim.name.as_str()))
		.filter_map(|name| Some((name.to_owned(), user_claim(profile, name)?)))
		.collect()
}
