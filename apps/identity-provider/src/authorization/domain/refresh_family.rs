//! Refresh token family with rotation and reuse detection (BR-006).
//!
//! Only the current token hash lives in the aggregate; the storage adapter
//! keeps the rotated ones so a reused token still leads to its family.

use super::{
	ClientId, CodeHash, FamilyId, InvalidValue, IssuedToken, RefreshTokenHash, RequestedClaims,
	ResourceSet, Revocation, RevocationCause, RevokedToken, ScopeSet, TokenEvent, TokenKind,
	TokenLinks, UserAuthentication,
};
use crate::shared_kernel::Timestamp;

/// Maximum life of a family: 30 days from its creation (BR-006).
pub const REFRESH_FAMILY_SECS: i64 = 30 * 86_400;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewRefreshFamily {
	pub id: FamilyId,
	pub client_id: ClientId,
	pub scopes: ScopeSet,
	pub resources: ResourceSet,
	pub claims: RequestedClaims,
	pub authentication: UserAuthentication,
	/// The code it was born from (FR-059).
	pub code: CodeHash,
	/// Hash of the current token.
	pub token: RefreshTokenHash,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RefreshFamilyData {
	pub family: NewRefreshFamily,
	pub created_at: Timestamp,
	pub expires_at: Timestamp,
	pub revocation: Option<Revocation>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RefreshError {
	/// A rotated token was presented: revoke the family (FR-064).
	Reused,
	/// FR-065: `invalid_grant`.
	ClientMismatch,
	Revoked,
	Expired,
	/// FR-066: `invalid_scope`.
	ScopeExceeded,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RefreshFamily {
	data: RefreshFamilyData,
	events: Vec<TokenEvent>,
}

impl RefreshFamily {
	pub fn start(family: NewRefreshFamily, now: Timestamp) -> Self {
		let mut started = Self {
			data: RefreshFamilyData {
				family,
				created_at: now,
				expires_at: now.plus_secs(REFRESH_FAMILY_SECS),
				revocation: None,
			},
			events: Vec::new(),
		};
		started.issued(started.data.family.scopes.clone(), now);
		started
	}

	pub fn restore(data: RefreshFamilyData) -> Result<Self, InvalidValue> {
		if !data.expires_at.is_after(data.created_at) || data.family.scopes.is_empty() {
			return Err(InvalidValue("refresh token family"));
		}
		Ok(Self {
			data,
			events: Vec::new(),
		})
	}

	pub fn data(&self) -> &RefreshFamilyData {
		&self.data
	}

	pub fn links(&self) -> TokenLinks<'_> {
		let family = &self.data.family;
		TokenLinks {
			client_id: &family.client_id,
			sub: Some(&family.authentication.sub),
			sid: Some(&family.authentication.sid),
			code: Some(&family.code),
			family: Some(&family.id),
			issued_at: self.data.created_at,
		}
	}

	pub fn is_active(&self, now: Timestamp, invalid_before: Option<Timestamp>) -> bool {
		self.data.revocation.is_none()
			&& now.is_before(self.data.expires_at)
			&& invalid_before.is_none_or(|mark| self.data.created_at.is_after(mark))
	}

	/// Rotates the presented token of this family (FR-063 to FR-068) and
	/// returns the scopes of the new access token. A requested subset does not
	/// narrow the family (RFC 6749, section 6), and the expiry never moves.
	///
	/// A token that is not the current one is reuse whoever presents it
	/// (decision D-10): the caller revokes the family **and commits**.
	pub fn rotate(
		&mut self,
		presented: &RefreshTokenHash,
		client: &ClientId,
		requested: Option<&ScopeSet>,
		next: RefreshTokenHash,
		invalid_before: Option<Timestamp>,
		now: Timestamp,
	) -> Result<ScopeSet, RefreshError> {
		let family = &self.data.family;
		if !family.token.matches(presented) {
			return Err(RefreshError::Reused);
		}
		if &family.client_id != client {
			return Err(RefreshError::ClientMismatch);
		}
		if self.data.revocation.is_some()
			|| invalid_before.is_some_and(|mark| !self.data.created_at.is_after(mark))
		{
			return Err(RefreshError::Revoked);
		}
		if !now.is_before(self.data.expires_at) {
			return Err(RefreshError::Expired);
		}
		let scopes = match requested {
			Some(requested) if requested.is_empty() || !requested.is_subset_of(&family.scopes) => {
				return Err(RefreshError::ScopeExceeded);
			}
			Some(requested) => requested.clone(),
			None => family.scopes.clone(),
		};
		self.data.family.token = next;
		self.issued(scopes.clone(), now);
		Ok(scopes)
	}

	/// `true` if this call revoked it.
	pub fn revoke(&mut self, cause: RevocationCause, now: Timestamp) -> bool {
		if !self.is_active(now, None) {
			return false;
		}
		self.data.revocation = Some(Revocation { cause, at: now });
		let family = &self.data.family;
		self.events.push(TokenEvent::Revoked(RevokedToken {
			kind: TokenKind::Refresh,
			identifier: family.id.as_str().to_owned(),
			client_id: family.client_id.clone(),
			sub: Some(family.authentication.sub.clone()),
			cause,
			at: now,
		}));
		true
	}

	pub fn pull_events(&mut self) -> Vec<TokenEvent> {
		std::mem::take(&mut self.events)
	}

	fn issued(&mut self, scopes: ScopeSet, at: Timestamp) {
		let family = &self.data.family;
		self.events.push(TokenEvent::Issued(IssuedToken {
			kind: TokenKind::Refresh,
			identifier: family.id.as_str().to_owned(),
			client_id: family.client_id.clone(),
			sub: Some(family.authentication.sub.clone()),
			scopes,
			audience: family.resources.to_strings(),
			at,
		}));
	}
}
