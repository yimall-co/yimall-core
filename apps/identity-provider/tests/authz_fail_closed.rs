//! US-022 (FR-120, FR-121, BR-027): a dependency that stalls is given up on
//! and reported as unavailable. How each endpoint answers an unavailable
//! dependency is proven by the tests of that endpoint; the composed app with
//! stalled storage by `authz_app`.

use std::future::{Future, pending};
use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use identity_provider::authorization::application::ports::*;
use identity_provider::authorization::domain::*;
use identity_provider::authorization::infrastructure::{DEPENDENCY_TIMEOUT, Deadline};
use identity_provider::shared_kernel::{DomainError, Timestamp};

/// Every port, never answering.
struct Stalled;

#[async_trait]
impl ClientDirectory for Stalled {
	async fn find(&self, _: &str) -> Result<Option<RegisteredClient>, DomainError> {
		pending().await
	}

	async fn verify_secret(&self, _: &str, _: &str) -> Result<bool, DomainError> {
		pending().await
	}
}

#[async_trait]
impl AccountDirectory for Stalled {
	async fn find(&self, _: &Subject) -> Result<Option<Account>, DomainError> {
		pending().await
	}
}

#[async_trait]
impl AdministratorDirectory for Stalled {
	async fn check(&self, _: &Subject, _: Acr) -> Result<AdministratorStatus, DomainError> {
		pending().await
	}
}

#[async_trait]
impl TokenSigner for Stalled {
	async fn sign(&self, _: SigningAlg, _: Option<&str>, _: &[u8]) -> Result<String, DomainError> {
		pending().await
	}
}

#[async_trait]
impl RequestObjectDecrypter for Stalled {
	async fn decrypt(&self, _: &str) -> Result<Vec<u8>, DecryptError> {
		pending().await
	}
}

#[async_trait]
impl IssuerKeys for Stalled {
	async fn published(&self) -> Result<JwkSet, DomainError> {
		pending().await
	}
}

#[async_trait]
impl ConsentService for Stalled {
	async fn decide(&self, _: &ConsentQuery) -> Result<ConsentDecision, DomainError> {
		pending().await
	}

	async fn result(
		&self,
		_: &PendingRequestId,
		_: &Subject,
	) -> Result<ConsentResult, DomainError> {
		pending().await
	}

	fn screen_location(&self, _: &PendingRequestId) -> String {
		"/consent".to_owned()
	}
}

#[async_trait]
impl BrowserSessions for Stalled {
	async fn owner(
		&self,
		_: &SessionId,
		_: &PresentedCookies,
		_: Timestamp,
	) -> Result<Option<Subject>, DomainError> {
		pending().await
	}
}

fn bounded() -> Deadline<Stalled> {
	Deadline::within(Arc::new(Stalled), Duration::from_millis(20))
}

/// The answer, if the call gives up by itself.
async fn given_up<R>(call: impl Future<Output = R>) -> R {
	tokio::time::timeout(Duration::from_secs(5), call)
		.await
		.unwrap_or_else(|_| panic!("the call waited for a stalled dependency"))
}

fn unavailable<R: std::fmt::Debug>(result: Result<R, DomainError>) {
	assert!(
		matches!(result, Err(DomainError::Unavailable { .. })),
		"{result:?}"
	);
}

fn subject() -> Subject {
	Subject::parse("0b0e7c9e-9d0b-4c3f-9a53-1f9a8f0b2c11").unwrap()
}

#[test]
fn a_dependency_has_two_seconds() {
	assert_eq!(DEPENDENCY_TIMEOUT, Duration::from_secs(2));
}

#[tokio::test]
async fn client_registry_is_given_up_on() {
	let port = bounded();
	unavailable(given_up(ClientDirectory::find(&port, "app")).await);
	unavailable(given_up(port.verify_secret("app", "secret")).await);
}

#[tokio::test]
async fn identity_and_accounts_is_given_up_on() {
	let port = bounded();
	unavailable(given_up(AccountDirectory::find(&port, &subject())).await);
	unavailable(given_up(port.check(&subject(), Acr::Mfa)).await);
}

#[tokio::test]
async fn key_management_is_given_up_on() {
	let port = bounded();
	unavailable(given_up(port.sign(SigningAlg::Rs256, None, b"{}")).await);
	unavailable(given_up(port.published()).await);
	assert_eq!(
		given_up(port.decrypt("a.b.c.d.e")).await,
		Err(DecryptError::Unavailable)
	);
}

#[tokio::test]
async fn consent_and_authentication_are_given_up_on() {
	let port = bounded();
	let id = PendingRequestId::from_entropy([1; 32]);
	let query = ConsentQuery {
		sub: subject(),
		client_id: ClientId::parse("app").unwrap(),
		scopes: ScopeSet::parse("openid").unwrap(),
		claims: RequestedClaims::default(),
		prompt_consent: false,
		request_id: id.clone(),
	};
	unavailable(given_up(port.decide(&query)).await);
	unavailable(given_up(port.result(&id, &query.sub)).await);
	assert_eq!(port.screen_location(&id), "/consent");
	let sid = SessionId::parse("s-1").unwrap();
	let cookies = PresentedCookies::default();
	unavailable(given_up(port.owner(&sid, &cookies, Timestamp::from_epoch_secs(0))).await);
}
