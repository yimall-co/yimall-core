//! Record of an issued access token, for revocation and introspection
//! (SPEC section 12).

use super::{
	ClientId, CodeHash, FamilyId, InvalidValue, IssuedToken, Jti, RequestedClaims, ResourceSet,
	Revocation, RevocationCause, RevokedToken, Scope, ScopeSet, Subject, TokenEvent, TokenKind,
	TokenLinks, UserAuthentication,
};
use crate::shared_kernel::Timestamp;

/// Lifetime of an access token (BR-004, BR-008).
pub const ACCESS_TOKEN_SECS: i64 = 900;
/// Lifetime of an ID token (BR-005, BR-008).
pub const ID_TOKEN_SECS: i64 = 900;

/// `sub` of an access token: the user, or the client itself with
/// `client_credentials` (FR-071).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TokenSubject {
	User(Subject),
	Client(ClientId),
}

impl TokenSubject {
	pub fn as_str(&self) -> &str {
		match self {
			Self::User(sub) => sub.as_str(),
			Self::Client(client) => client.as_str(),
		}
	}

	pub fn user(&self) -> Option<&Subject> {
		match self {
			Self::User(sub) => Some(sub),
			Self::Client(_) => None,
		}
	}
}

/// `aud`: the resolved resources and, with `openid`, the issuer (FR-075).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Audience(Vec<String>);

impl Audience {
	pub fn of(resources: &ResourceSet, scopes: &ScopeSet, issuer: &str) -> Self {
		let mut values = resources.to_strings();
		if scopes.contains(Scope::OPENID) && !values.iter().any(|v| v == issuer) {
			values.push(issuer.to_owned());
		}
		Self(values)
	}

	pub fn restore(values: Vec<String>) -> Result<Self, InvalidValue> {
		(!values.is_empty())
			.then_some(Self(values))
			.ok_or(InvalidValue("aud"))
	}

	pub fn contains(&self, value: &str) -> bool {
		self.0.iter().any(|v| v == value)
	}

	pub fn values(&self) -> &[String] {
		&self.0
	}
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AccessTokenOrigin {
	/// Issued with a code, at its exchange or at a later refresh.
	AuthorizationCode {
		code: CodeHash,
		family: Option<FamilyId>,
	},
	ClientCredentials,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewAccessToken {
	pub jti: Jti,
	pub client_id: ClientId,
	pub subject: TokenSubject,
	pub scopes: ScopeSet,
	pub audience: Audience,
	pub origin: AccessTokenOrigin,
	/// `None` with `client_credentials`.
	pub authentication: Option<UserAuthentication>,
	/// For the claims of userinfo (FR-085).
	pub claims: RequestedClaims,
	/// The ID token issued along (decision D-11).
	pub id_token_jti: Option<Jti>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AccessTokenData {
	pub token: NewAccessToken,
	pub issued_at: Timestamp,
	pub expires_at: Timestamp,
	pub revocation: Option<Revocation>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AccessToken {
	data: AccessTokenData,
	events: Vec<TokenEvent>,
}

impl AccessToken {
	pub fn issue(token: NewAccessToken, now: Timestamp) -> Self {
		let issued = |kind, identifier: &Jti| {
			TokenEvent::Issued(IssuedToken {
				kind,
				identifier: identifier.as_str().to_owned(),
				client_id: token.client_id.clone(),
				sub: token.subject.user().cloned(),
				scopes: token.scopes.clone(),
				audience: match kind {
					TokenKind::Id => vec![token.client_id.as_str().to_owned()],
					_ => token.audience.values().to_vec(),
				},
				at: now,
			})
		};
		let mut events = vec![issued(TokenKind::Access, &token.jti)];
		if let Some(jti) = &token.id_token_jti {
			events.push(issued(TokenKind::Id, jti));
		}
		Self {
			data: AccessTokenData {
				token,
				issued_at: now,
				expires_at: now.plus_secs(ACCESS_TOKEN_SECS),
				revocation: None,
			},
			events,
		}
	}

	pub fn restore(data: AccessTokenData) -> Result<Self, InvalidValue> {
		let user_token = data.token.subject.user().is_some();
		if !data.expires_at.is_after(data.issued_at)
			|| user_token != data.token.authentication.is_some()
		{
			return Err(InvalidValue("access token"));
		}
		Ok(Self {
			data,
			events: Vec::new(),
		})
	}

	pub fn data(&self) -> &AccessTokenData {
		&self.data
	}

	pub fn links(&self) -> TokenLinks<'_> {
		let token = &self.data.token;
		let (code, family) = match &token.origin {
			AccessTokenOrigin::AuthorizationCode { code, family } => (Some(code), family.as_ref()),
			AccessTokenOrigin::ClientCredentials => (None, None),
		};
		TokenLinks {
			client_id: &token.client_id,
			sub: token.subject.user(),
			sid: token.authentication.as_ref().map(|a| &a.sid),
			code,
			family,
			issued_at: self.data.issued_at,
		}
	}

	/// Not expired, not revoked and issued after the suspension mark of its
	/// client (decision D-05).
	pub fn is_active(&self, now: Timestamp, invalid_before: Option<Timestamp>) -> bool {
		self.data.revocation.is_none()
			&& now.is_before(self.data.expires_at)
			&& invalid_before.is_none_or(|mark| self.data.issued_at.is_after(mark))
	}

	/// `true` if this call revoked it; repeating it or revoking an expired
	/// token changes nothing (FR-091).
	pub fn revoke(&mut self, cause: RevocationCause, now: Timestamp) -> bool {
		if !self.is_active(now, None) {
			return false;
		}
		self.data.revocation = Some(Revocation { cause, at: now });
		let token = &self.data.token;
		self.events.push(TokenEvent::Revoked(RevokedToken {
			kind: TokenKind::Access,
			identifier: token.jti.as_str().to_owned(),
			client_id: token.client_id.clone(),
			sub: token.subject.user().cloned(),
			cause,
			at: now,
		}));
		true
	}

	pub fn pull_events(&mut self) -> Vec<TokenEvent> {
		std::mem::take(&mut self.events)
	}
}
