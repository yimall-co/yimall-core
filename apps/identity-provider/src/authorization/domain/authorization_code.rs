//! Single-use authorization code (BR-003, FR-044).

use super::{
	ClientId, CodeChallenge, CodeHash, CodeVerifier, InvalidValue, Nonce, RedirectUri,
	RequestParameters, RequestedClaim, RequestedClaims, ResourceSet, Revocation, RevocationCause,
	ScopeSet, TokenLinks, UserAuthentication,
};
use crate::shared_kernel::Timestamp;

/// Lifetime of a code (BR-003, FR-045).
pub const AUTHORIZATION_CODE_SECS: i64 = 60;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AuthorizationCodeData {
	pub hash: CodeHash,
	pub client_id: ClientId,
	pub redirect_uri: RedirectUri,
	pub code_challenge: CodeChallenge,
	pub scopes: ScopeSet,
	pub resources: ResourceSet,
	pub nonce: Option<Nonce>,
	pub claims: RequestedClaims,
	pub authentication: UserAuthentication,
	pub issued_at: Timestamp,
	pub expires_at: Timestamp,
	pub redeemed_at: Option<Timestamp>,
	/// A code of a closed session or revoked grant can no longer be redeemed.
	pub revocation: Option<Revocation>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RedemptionError {
	/// Already redeemed: revoke everything issued with it (FR-059).
	Reused,
	/// FR-055: `invalid_grant`.
	ClientMismatch,
	Expired,
	Revoked,
	/// FR-056: `invalid_grant`.
	RedirectUriMismatch,
	/// FR-058: `invalid_grant`, audited as a PKCE failure.
	PkceMismatch,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AuthorizationCode {
	data: AuthorizationCodeData,
}

impl AuthorizationCode {
	/// Only a pending request issues codes.
	pub(super) fn issue(
		hash: CodeHash,
		parameters: &RequestParameters,
		scopes: ScopeSet,
		authentication: &UserAuthentication,
		now: Timestamp,
	) -> Self {
		Self {
			data: AuthorizationCodeData {
				hash,
				client_id: parameters.client_id.clone(),
				redirect_uri: parameters.redirect_uri.clone(),
				code_challenge: parameters.code_challenge.clone(),
				scopes,
				resources: parameters.resources.clone(),
				nonce: parameters.nonce.clone(),
				claims: parameters.claims.clone(),
				authentication: authentication.clone(),
				issued_at: now,
				expires_at: now.plus_secs(AUTHORIZATION_CODE_SECS),
				redeemed_at: None,
				revocation: None,
			},
		}
	}

	pub fn restore(data: AuthorizationCodeData) -> Result<Self, InvalidValue> {
		if !data.expires_at.is_after(data.issued_at) || data.scopes.is_empty() {
			return Err(InvalidValue("authorization code"));
		}
		Ok(Self { data })
	}

	pub fn data(&self) -> &AuthorizationCodeData {
		&self.data
	}

	/// Keeps only the claims that were consented (FR-042).
	pub fn restrict_claims(&mut self, consented: &RequestedClaims) {
		let named = |list: &[RequestedClaim], name: &str| list.iter().any(|c| c.name == name);
		let claims = &mut self.data.claims;
		claims
			.userinfo
			.retain(|claim| named(&consented.userinfo, &claim.name));
		claims
			.id_token
			.retain(|claim| named(&consented.id_token, &claim.name));
	}

	pub fn links(&self) -> TokenLinks<'_> {
		TokenLinks {
			client_id: &self.data.client_id,
			sub: Some(&self.data.authentication.sub),
			sid: Some(&self.data.authentication.sid),
			code: Some(&self.data.hash),
			family: None,
			issued_at: self.data.issued_at,
		}
	}

	/// Redeems the code (FR-055 to FR-059). Reuse is reported first, whoever
	/// presents it (decision D-10). The mark is only kept if the transaction
	/// commits. `invalid_before` is the suspension mark of the client
	/// (decision D-05).
	pub fn redeem(
		&mut self,
		client: &ClientId,
		redirect_uri: &str,
		verifier: &CodeVerifier,
		invalid_before: Option<Timestamp>,
		now: Timestamp,
	) -> Result<(), RedemptionError> {
		let data = &self.data;
		if data.redeemed_at.is_some() {
			return Err(RedemptionError::Reused);
		}
		if &data.client_id != client {
			return Err(RedemptionError::ClientMismatch);
		}
		if data.revocation.is_some() || invalid_before.is_some_and(|mark| data.issued_at <= mark) {
			return Err(RedemptionError::Revoked);
		}
		if !now.is_before(data.expires_at) {
			return Err(RedemptionError::Expired);
		}
		if data.redirect_uri.as_str() != redirect_uri {
			return Err(RedemptionError::RedirectUriMismatch);
		}
		if !data.code_challenge.is_met_by(verifier) {
			return Err(RedemptionError::PkceMismatch);
		}
		self.data.redeemed_at = Some(now);
		Ok(())
	}

	/// `false` if it was already unusable for revocation or redemption.
	pub fn revoke(&mut self, cause: RevocationCause, now: Timestamp) -> bool {
		if self.data.revocation.is_some() || self.data.redeemed_at.is_some() {
			return false;
		}
		self.data.revocation = Some(Revocation { cause, at: now });
		true
	}
}
