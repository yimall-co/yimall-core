//! Anti-corruption port over `client-registry` (FR-085, FR-086, FR-105). The
//! state is read at the moment of each operation: never cache it (BR-019 of
//! that context).

use async_trait::async_trait;
use serde_json::Value;

use super::{Encryption, SigningAlg};
use crate::authorization::domain::{ClientId, ScopeSet};
use crate::shared_kernel::{DomainError, Timestamp};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClientState {
	Active,
	Suspended,
	Revoked,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClientTrust {
	FirstParty,
	ThirdParty,
}

/// `token_endpoint_auth_method`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AuthMethod {
	None,
	SecretBasic,
	SecretPost,
	PrivateKeyJwt,
}

/// A registered algorithm that may be `none`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OptionalAlg {
	None,
	Signed(SigningAlg),
}

/// Where the public keys of the client are.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ClientKeys {
	None,
	Inline(Value),
	Uri(String),
}

/// What `authorization` needs to know about a client. Never its secret.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RegisteredClient {
	pub client_id: ClientId,
	pub state: ClientState,
	pub trust: ClientTrust,
	/// Registered without an initial access token (FR-145).
	pub open_registration: bool,
	/// Tokens issued up to this instant count as revoked (decision D-05).
	pub tokens_invalid_before: Option<Timestamp>,
	pub redirect_uris: Vec<String>,
	pub post_logout_redirect_uris: Vec<String>,
	pub grant_types: Vec<String>,
	pub scopes: ScopeSet,
	pub auth_method: AuthMethod,
	/// `token_endpoint_auth_signing_alg`; `None` admits all of them (FR-027
	/// of `client-registry`).
	pub assertion_alg: Option<SigningAlg>,
	pub keys: ClientKeys,
	pub id_token_alg: SigningAlg,
	pub id_token_encryption: Option<Encryption>,
	pub userinfo_alg: Option<OptionalAlg>,
	pub userinfo_encryption: Option<Encryption>,
	pub request_object_alg: Option<OptionalAlg>,
}

impl RegisteredClient {
	pub fn is_active(&self) -> bool {
		self.state == ClientState::Active
	}

	pub fn allows_grant(&self, grant_type: &str) -> bool {
		self.grant_types.iter().any(|grant| grant == grant_type)
	}

	/// The algorithms a `client_assertion` may use (FR-050).
	pub fn assertion_algs(&self) -> Vec<SigningAlg> {
		self.assertion_alg
			.map_or_else(|| SigningAlg::ALL.to_vec(), |alg| vec![alg])
	}
}

#[async_trait]
pub trait ClientDirectory: Send + Sync {
	/// `None` when the client does not exist.
	async fn find(&self, client_id: &str) -> Result<Option<RegisteredClient>, DomainError>;

	/// `false` for an unknown client, a wrong secret or one without secret.
	/// It does not look at a suspension: check the state of [`Self::find`].
	async fn verify_secret(&self, client_id: &str, secret: &str) -> Result<bool, DomainError>;
}
