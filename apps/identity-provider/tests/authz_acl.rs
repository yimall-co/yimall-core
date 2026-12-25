//! Anti-corruption adapters over the real use cases of `client-registry`,
//! `key-management` and `identity-and-accounts`, in memory (T-04).

mod common;
#[allow(dead_code)]
#[path = "identity_storage_contract/backends.rs"]
mod identity_backends;
#[path = "identity_storage_contract/harness.rs"]
mod identity_harness;

use std::sync::Arc;

use base64::Engine;
use base64::engine::general_purpose::{STANDARD, URL_SAFE_NO_PAD};
use common::*;
use identity_provider::app::{KeyManagement, KeyManagementAdapters};
use identity_provider::authorization::application::ports::*;
use identity_provider::authorization::domain::{AccountState, Subject};
use identity_provider::authorization::infrastructure::acl::*;
use identity_provider::authorization::infrastructure::{OsEntropy, RustCryptoClientJose};
use identity_provider::client_registry::application::{
	LookupClient, RegistryConfig, VerifyClientSecret,
};
use identity_provider::client_registry::infrastructure::key_management_acl::InProcessAlgorithmCatalog;
use identity_provider::identity_and_accounts::domain as identity;
use identity_provider::key_management::application::{GetAlgorithmCatalog, PublishedJwks};
use identity_provider::key_management::infrastructure::config::{
	KeyManagementConfig, MASTER_KEY_VAR,
};
use serde_json::json;

fn directory(fx: &Fixture) -> ClientRegistryDirectory {
	ClientRegistryDirectory::new(
		Arc::new(LookupClient::new(Arc::new(fx.store.clone()))),
		Arc::new(VerifyClientSecret::new(
			Arc::new(fx.store.clone()),
			Arc::new(fx.hasher),
		)),
	)
}

// FR-085, FR-086, FR-105: metadata, state and secret through the ACL
#[tokio::test]
async fn a_client_is_translated_with_its_current_state() {
	let fx = Fixture::new();
	let registered = ok_json(fx.register_open(&web_body()).await);
	let id = registered["client_id"].as_str().unwrap().to_owned();
	let secret = registered["client_secret"].as_str().unwrap().to_owned();
	let clients = directory(&fx);

	let client = clients.find(&id).await.unwrap().expect("registered");
	assert_eq!(client.client_id.as_str(), id);
	assert_eq!(client.state, ClientState::Active);
	assert_eq!(client.trust, ClientTrust::ThirdParty);
	assert!(client.open_registration);
	assert_eq!(client.tokens_invalid_before, None);
	assert_eq!(client.redirect_uris, ["https://panel.ejemplo.co/callback"]);
	assert_eq!(client.auth_method, AuthMethod::SecretBasic);
	assert_eq!(client.assertion_alg, None);
	assert_eq!(client.keys, ClientKeys::None);
	assert_eq!(client.id_token_alg, SigningAlg::Rs256);
	assert!(client.allows_grant("authorization_code"));
	assert!(client.scopes.contains("openid"));
	assert!(!format!("{client:?}").contains(&secret));

	assert!(clients.verify_secret(&id, &secret).await.unwrap());
	assert!(!clients.verify_secret(&id, "otro").await.unwrap());
	assert!(!clients.verify_secret("no-existe", &secret).await.unwrap());
	assert_eq!(clients.find("no-existe").await.unwrap(), None);
	assert_eq!(clients.find("mal formado \n").await.unwrap(), None);

	fx.advance(10);
	fx.suspend(&id).await;
	let client = clients.find(&id).await.unwrap().unwrap();
	assert_eq!(client.state, ClientState::Suspended);
	assert_eq!(client.tokens_invalid_before, Some(ts(T0 + 10)));
}

#[tokio::test]
async fn keys_and_encryption_metadata_are_translated() {
	// The algorithm catalog of the real `key-management`, as in production.
	let catalog = InProcessAlgorithmCatalog::new(GetAlgorithmCatalog::new());
	let fx = Fixture::with_config(
		RegistryConfig::new(REGISTRATION_ENDPOINT).with_algorithm_catalog(&catalog),
	);
	let body = web_body_with(json!({
		"token_endpoint_auth_method": "private_key_jwt",
		"token_endpoint_auth_signing_alg": "ES256",
		"jwks_uri": "https://panel.ejemplo.co/jwks.json",
		"id_token_signed_response_alg": "ES256",
		"id_token_encrypted_response_alg": "RSA-OAEP-256",
		"userinfo_signed_response_alg": "none",
		"userinfo_encrypted_response_alg": "RSA-OAEP",
		"userinfo_encrypted_response_enc": "A256GCM",
		"request_object_signing_alg": "RS256",
	}));
	let id = ok_json(fx.register_open(&body).await)["client_id"]
		.as_str()
		.unwrap()
		.to_owned();
	let client = directory(&fx).find(&id).await.unwrap().unwrap();
	assert_eq!(client.auth_method, AuthMethod::PrivateKeyJwt);
	assert_eq!(client.assertion_algs(), [SigningAlg::Es256]);
	assert_eq!(
		client.keys,
		ClientKeys::Uri("https://panel.ejemplo.co/jwks.json".to_owned())
	);
	assert_eq!(client.id_token_alg, SigningAlg::Es256);
	assert_eq!(
		client.id_token_encryption,
		Some(Encryption {
			alg: KeyWrapAlg::RsaOaep256,
			enc: ContentEnc::A128CbcHs256,
		})
	);
	assert_eq!(client.userinfo_alg, Some(OptionalAlg::None));
	assert_eq!(
		client.userinfo_encryption,
		Some(Encryption {
			alg: KeyWrapAlg::RsaOaep,
			enc: ContentEnc::A256Gcm,
		})
	);
	assert_eq!(
		client.request_object_alg,
		Some(OptionalAlg::Signed(SigningAlg::Rs256))
	);
}

async fn key_management(
	master: Option<String>,
) -> (
	KeyManagementSigner,
	KeyManagementDecrypter,
	KeyManagementIssuerKeys,
) {
	let config = KeyManagementConfig::from_lookup(move |name| {
		(name == MASTER_KEY_VAR).then(|| master.clone()).flatten()
	});
	let adapters = KeyManagementAdapters::in_memory(&config);
	let queries = adapters.queries.clone();
	let km = KeyManagement::start(adapters).await.unwrap();
	(
		KeyManagementSigner::new(km.signer.clone()),
		KeyManagementDecrypter::new(km.decryptor.clone()),
		KeyManagementIssuerKeys::new(Arc::new(PublishedJwks::new(queries))),
	)
}

#[tokio::test(flavor = "multi_thread")]
async fn key_management_signs_tokens_that_its_published_keys_verify() {
	let (signer, decrypter, keys) = key_management(Some(STANDARD.encode([7_u8; 32]))).await;
	let jose = RustCryptoClientJose::new(Arc::new(OsEntropy));
	let published = keys.published().await.unwrap();
	for alg in SigningAlg::ALL {
		let jws = signer
			.sign(alg, Some("at+jwt"), br#"{"a":1}"#)
			.await
			.unwrap();
		let verified = jose.verify(&jws, &published, &[alg]).unwrap();
		assert_eq!(verified.typ.as_deref(), Some("at+jwt"));
		assert_eq!(verified.payload, br#"{"a":1}"#);
	}

	// A request object encrypted for the published encryption key.
	let with = Encryption {
		alg: KeyWrapAlg::RsaOaep256,
		enc: ContentEnc::A256Gcm,
	};
	let jwe = jose
		.encrypt(b"a.b.c", Some("JWT"), with, &published)
		.unwrap();
	assert_eq!(decrypter.decrypt(&jwe).await.unwrap(), b"a.b.c");
	let header = URL_SAFE_NO_PAD.encode(r#"{"alg":"RSA-OAEP","enc":"A256GCM","kid":"x"}"#);
	for bad in [
		"a.b.c.d.e".to_owned(),
		format!("{header}.AA.AAAAAAAAAAAAAAAA.AA.AAAAAAAAAAAAAAAAAAAAAA"),
	] {
		assert_eq!(
			decrypter.decrypt(&bad).await,
			Err(DecryptError::Rejected),
			"{bad}"
		);
	}
}

#[tokio::test(flavor = "multi_thread")]
async fn without_custody_nothing_is_signed_or_decrypted() {
	let (signer, decrypter, _) = key_management(None).await;
	assert!(matches!(
		signer.sign(SigningAlg::Rs256, None, b"{}").await,
		Err(identity_provider::shared_kernel::DomainError::Unavailable { .. })
	));
	assert_eq!(
		decrypter.decrypt("a.b.c.d.e").await,
		Err(DecryptError::Unavailable)
	);
}

// FR-080, FR-128: state and claims of the account
#[tokio::test(flavor = "multi_thread")]
async fn an_account_is_translated_with_its_state_and_claims() {
	use identity_backends::MemoryBackend;
	use identity_harness::Harness;

	let backend = MemoryBackend::new();
	let harness = Harness::with_queries(backend.uow(), backend.queries());
	let accounts = IdentityAccounts::new(harness.adapters.query_account());
	let sub = |account: &identity::Account| Subject::parse(account.id().as_str()).unwrap();

	for (email, state, expected) in [
		(
			"ana@yimall.co",
			identity::AccountState::Active,
			AccountStatus::Active,
		),
		(
			"bea@yimall.co",
			identity::AccountState::Deactivated,
			AccountStatus::Inactive(AccountState::Deactivated),
		),
		(
			"cid@yimall.co",
			identity::AccountState::PendingDeletion,
			AccountStatus::Inactive(AccountState::PendingDeletion),
		),
	] {
		let seeded = harness
			.seed(
				email,
				None,
				state,
				identity::AccountOrigin::SelfRegistration,
			)
			.await;
		let account = accounts.find(&sub(&seeded)).await.unwrap().expect(email);
		assert_eq!(account.status, expected);
		assert_eq!(account.is_active(), expected == AccountStatus::Active);
		assert_eq!(account.claims.email, email);
		assert_eq!(
			account.claims.name,
			format!(
				"{} {}",
				account.claims.given_name, account.claims.family_name
			)
		);
		assert_eq!(account.claims.birthdate.len(), 10);
		assert!(!format!("{account:?}").contains(email));
	}

	let deleted = harness
		.seed(
			"dan@yimall.co",
			None,
			identity::AccountState::Deleted,
			identity::AccountOrigin::SelfRegistration,
		)
		.await;
	assert_eq!(accounts.find(&sub(&deleted)).await.unwrap(), None);
}
