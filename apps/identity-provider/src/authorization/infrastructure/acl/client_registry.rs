//! `client-registry` (`internal_lookup`, FR-085, FR-086). A stored value that
//! this context does not understand fails closed.

use std::sync::Arc;

use async_trait::async_trait;

use crate::authorization::application::ports::{
	AuthMethod, ClientDirectory, ClientKeys, ClientState, ClientTrust, ContentEnc, Encryption,
	KeyWrapAlg, OptionalAlg, RegisteredClient, SigningAlg,
};
use crate::authorization::domain::{ClientId, ScopeSet};
use crate::client_registry::application::queries::{ClientDetail, EncryptionView};
use crate::client_registry::application::{
	LookupClient, SecretVerification, VerifyClientSecret, VerifyClientSecretCommand,
};
use crate::client_registry::domain::{ClientStatus, RegistrationOrigin, TrustLevel};
use crate::shared_kernel::DomainError;

pub struct ClientRegistryDirectory {
	lookup: Arc<LookupClient>,
	secrets: Arc<VerifyClientSecret>,
}

impl ClientRegistryDirectory {
	pub fn new(lookup: Arc<LookupClient>, secrets: Arc<VerifyClientSecret>) -> Self {
		Self { lookup, secrets }
	}
}

fn unreadable() -> DomainError {
	DomainError::unavailable("client-registry returned a client that cannot be read")
}

fn unavailable() -> DomainError {
	DomainError::unavailable("client-registry did not answer")
}

fn signing(raw: &str) -> Result<SigningAlg, DomainError> {
	SigningAlg::parse(raw).ok_or_else(unreadable)
}

fn optional(raw: Option<&str>) -> Result<Option<OptionalAlg>, DomainError> {
	raw.map(|raw| match raw {
		"none" => Ok(OptionalAlg::None),
		other => signing(other).map(OptionalAlg::Signed),
	})
	.transpose()
}

fn encryption(view: Option<&EncryptionView>) -> Result<Option<Encryption>, DomainError> {
	view.map(|view| {
		Ok(Encryption {
			alg: KeyWrapAlg::parse(&view.alg).ok_or_else(unreadable)?,
			enc: ContentEnc::parse(&view.enc).ok_or_else(unreadable)?,
		})
	})
	.transpose()
}

fn translate(detail: ClientDetail) -> Result<RegisteredClient, DomainError> {
	let metadata = detail.metadata;
	let auth_method = match metadata.token_endpoint_auth_method.as_str() {
		"none" => AuthMethod::None,
		"client_secret_basic" => AuthMethod::SecretBasic,
		"client_secret_post" => AuthMethod::SecretPost,
		"private_key_jwt" => AuthMethod::PrivateKeyJwt,
		_ => return Err(unreadable()),
	};
	let keys = match (metadata.jwks, metadata.jwks_uri) {
		(Some(jwks), None) => ClientKeys::Inline(jwks),
		(None, Some(uri)) => ClientKeys::Uri(uri),
		(None, None) => ClientKeys::None,
		(Some(_), Some(_)) => return Err(unreadable()),
	};
	Ok(RegisteredClient {
		client_id: ClientId::parse(detail.client_id.as_str()).map_err(|_| unreadable())?,
		state: match detail.status {
			ClientStatus::Active => ClientState::Active,
			ClientStatus::Suspended => ClientState::Suspended,
			ClientStatus::Revoked => ClientState::Revoked,
		},
		trust: match detail.trust_level {
			TrustLevel::FirstParty => ClientTrust::FirstParty,
			TrustLevel::ThirdParty => ClientTrust::ThirdParty,
		},
		open_registration: detail.origin == RegistrationOrigin::Open,
		tokens_invalid_before: detail.tokens_invalid_before,
		redirect_uris: metadata.redirect_uris,
		post_logout_redirect_uris: metadata.post_logout_redirect_uris,
		grant_types: metadata.grant_types,
		scopes: ScopeSet::parse(&metadata.scope).map_err(|_| unreadable())?,
		auth_method,
		assertion_alg: metadata
			.token_endpoint_auth_signing_alg
			.as_deref()
			.map(signing)
			.transpose()?,
		keys,
		id_token_alg: signing(&metadata.id_token_signed_response_alg)?,
		id_token_encryption: encryption(metadata.id_token_encryption.as_ref())?,
		userinfo_alg: optional(metadata.userinfo_signed_response_alg.as_deref())?,
		userinfo_encryption: encryption(metadata.userinfo_encryption.as_ref())?,
		request_object_alg: optional(metadata.request_object_signing_alg.as_deref())?,
	})
}

#[async_trait]
impl ClientDirectory for ClientRegistryDirectory {
	async fn find(&self, client_id: &str) -> Result<Option<RegisteredClient>, DomainError> {
		match self.lookup.handle(client_id).await {
			Ok(detail) => translate(detail).map(Some),
			Err(DomainError::NotFound { .. }) => Ok(None),
			Err(_) => Err(unavailable()),
		}
	}

	async fn verify_secret(&self, client_id: &str, secret: &str) -> Result<bool, DomainError> {
		let command = VerifyClientSecretCommand { client_id, secret };
		match self.secrets.handle(command).await {
			Ok(result) => Ok(result == SecretVerification::Matches),
			Err(DomainError::NotFound { .. }) => Ok(false),
			Err(_) => Err(unavailable()),
		}
	}
}
