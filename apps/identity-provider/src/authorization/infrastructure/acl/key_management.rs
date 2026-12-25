use std::sync::Arc;

use async_trait::async_trait;

use crate::authorization::application::ports::{
	DecryptError, IssuerKeys, JwkSet, RequestObjectDecrypter, SigningAlg, TokenSigner,
};
use crate::key_management::application::{
	DecryptRequestObject, KeyOperationError, PublishedJwks, SignPayload, SignRequest,
};
use crate::shared_kernel::DomainError;

pub struct KeyManagementSigner(Arc<SignPayload>);

impl KeyManagementSigner {
	pub fn new(signer: Arc<SignPayload>) -> Self {
		Self(signer)
	}
}

#[async_trait]
impl TokenSigner for KeyManagementSigner {
	async fn sign(
		&self,
		alg: SigningAlg,
		typ: Option<&str>,
		claims: &[u8],
	) -> Result<String, DomainError> {
		let request = SignRequest {
			algorithm: alg.as_str(),
			payload: claims,
			typ,
		};
		self.0
			.sign(request)
			.await
			.map_err(|_| DomainError::unavailable("key-management cannot sign"))
	}
}

pub struct KeyManagementDecrypter(Arc<DecryptRequestObject>);

impl KeyManagementDecrypter {
	pub fn new(decryptor: Arc<DecryptRequestObject>) -> Self {
		Self(decryptor)
	}
}

#[async_trait]
impl RequestObjectDecrypter for KeyManagementDecrypter {
	async fn decrypt(&self, jwe: &str) -> Result<Vec<u8>, DecryptError> {
		use KeyOperationError as Refusal;

		self.0.decrypt(jwe).await.map_err(|error| match error {
			Refusal::UnsupportedAlgorithm
			| Refusal::UnsupportedContentEncryption
			| Refusal::MissingKeyId
			| Refusal::UnknownKey
			| Refusal::MalformedJwe
			| Refusal::DecryptionFailed => DecryptError::Rejected,
			Refusal::NoActiveKey
			| Refusal::SigningDisabledByLimit
			| Refusal::CustodyUnavailable
			| Refusal::KeyUnusable
			| Refusal::StorageUnavailable => DecryptError::Unavailable,
		})
	}
}

pub struct KeyManagementIssuerKeys(Arc<PublishedJwks>);

impl KeyManagementIssuerKeys {
	pub fn new(jwks: Arc<PublishedJwks>) -> Self {
		Self(jwks)
	}
}

#[async_trait]
impl IssuerKeys for KeyManagementIssuerKeys {
	async fn published(&self) -> Result<JwkSet, DomainError> {
		self.0
			.handle()
			.await
			.map(JwkSet)
			.map_err(|_| DomainError::unavailable("key-management cannot publish its keys"))
	}
}
