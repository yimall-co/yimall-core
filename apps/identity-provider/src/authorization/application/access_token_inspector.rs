//! Reading an access token presented back to the Identity Provider (userinfo,
//! revocation, introspection).

use std::sync::Arc;

use serde_json::Value;

use super::ports::{
	ClientDirectory, Clock, IssuerKeys, Jose, JwkSet, MAX_JWS_BYTES, RegisteredClient, SigningAlg,
	TokenQueries,
};
use crate::authorization::domain::{AccessToken, Jti};
use crate::shared_kernel::DomainError;

pub struct AccessTokenInspectorPorts {
	pub jose: Arc<dyn Jose>,
	pub keys: Arc<dyn IssuerKeys>,
	pub tokens: Arc<dyn TokenQueries>,
	pub clients: Arc<dyn ClientDirectory>,
	pub clock: Arc<dyn Clock>,
	pub issuer: String,
}

pub struct AccessTokenInspector {
	ports: AccessTokenInspectorPorts,
}

impl AccessTokenInspector {
	pub fn new(ports: AccessTokenInspectorPorts) -> Self {
		Self { ports }
	}

	pub fn issuer(&self) -> &str {
		&self.ports.issuer
	}

	/// The record of `token`, whatever its state. `None` for anything that is
	/// not an access token signed by this issuer; an error when the signature
	/// or the record cannot be checked.
	pub async fn find(&self, token: &str) -> Result<Option<AccessToken>, DomainError> {
		// Only a compact JWS can be one: nothing else needs the keys.
		if token.len() > MAX_JWS_BYTES || token.split('.').count() != 3 {
			return Ok(None);
		}
		let keys = self.ports.keys.published().await?;
		let Some(jti) = self.jti_of(token, &keys) else {
			return Ok(None);
		};
		self.ports.tokens.access_token(&jti).await
	}

	/// The record of `token` and its client, only while the token is usable:
	/// not expired, not revoked and of a client that is active now (FR-105),
	/// issued after its suspension mark (decision D-05). The account is for the
	/// caller to check.
	pub async fn live(
		&self,
		token: &str,
	) -> Result<Option<(AccessToken, RegisteredClient)>, DomainError> {
		let Some(record) = self.find(token).await? else {
			return Ok(None);
		};
		let client_id = record.data().token.client_id.as_str();
		let Some(client) = self.ports.clients.find(client_id).await? else {
			return Ok(None);
		};
		let usable = client.is_active()
			&& record.is_active(self.ports.clock.now(), client.tokens_invalid_before);
		Ok(usable.then_some((record, client)))
	}

	/// The `jti` of a JWT access token (RFC 9068) of this issuer.
	fn jti_of(&self, token: &str, keys: &JwkSet) -> Option<Jti> {
		let jws = self
			.ports
			.jose
			.verify(token, keys, &[SigningAlg::Rs256])
			.ok()?;
		// An ID token or a userinfo response is signed by the same keys.
		if !jws.typ?.eq_ignore_ascii_case("at+jwt") {
			return None;
		}
		let claims: Value = serde_json::from_slice(&jws.payload).ok()?;
		if claims.get("iss")?.as_str()? != self.ports.issuer {
			return None;
		}
		Jti::parse(claims.get("jti")?.as_str()?).ok()
	}
}
