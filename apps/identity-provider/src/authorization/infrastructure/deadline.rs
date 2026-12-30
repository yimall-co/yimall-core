//! Fail closed on a dependency that does not answer (US-022, FR-120, FR-121,
//! BR-027): every call to another context is given up on after
//! [`DEPENDENCY_TIMEOUT`] and reported as unavailable. Dropping the call drops
//! the transaction of its caller, so nothing is left half done or spent.
//!
//! The SPEC names no value: two seconds, as `authentication` (its BR-029) and
//! the IP block query (FR-143). Keys of a client by `jwks_uri` are bounded by
//! the fetcher of `client-registry` (decision D-06), and the IP block query by
//! its own guard (it fails open).

use std::future::Future;
use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;

use crate::authorization::application::ports::{
	Account, AccountDirectory, AdministratorDirectory, AdministratorStatus, BrowserSessions,
	ClientDirectory, ConsentDecision, ConsentQuery, ConsentResult, ConsentService, DecryptError,
	IssuerKeys, JwkSet, PresentedCookies, RegisteredClient, RequestObjectDecrypter, SigningAlg,
	TokenSigner,
};
use crate::authorization::domain::{Acr, PendingRequestId, SessionId, Subject};
use crate::shared_kernel::{DomainError, Timestamp};

/// Longest wait for a dependency.
pub const DEPENDENCY_TIMEOUT: Duration = Duration::from_secs(2);

/// Any port over another context, with a limit on each call.
pub struct Deadline<T: ?Sized> {
	inner: Arc<T>,
	limit: Duration,
}

impl<T: ?Sized> Deadline<T> {
	pub fn new(inner: Arc<T>) -> Self {
		Self::within(inner, DEPENDENCY_TIMEOUT)
	}

	/// Another limit (tests use a short one).
	pub fn within(inner: Arc<T>, limit: Duration) -> Self {
		Self { inner, limit }
	}

	/// `None`: it did not answer in time.
	async fn wait<R>(&self, call: impl Future<Output = R>) -> Option<R> {
		let answer = tokio::time::timeout(self.limit, call).await.ok();
		if answer.is_none() {
			eprintln!("identity-provider: authorization: a dependency did not answer in time");
		}
		answer
	}

	async fn bounded<R>(
		&self,
		call: impl Future<Output = Result<R, DomainError>>,
	) -> Result<R, DomainError> {
		self.wait(call).await.unwrap_or_else(|| {
			Err(DomainError::unavailable(
				"a dependency did not answer in time",
			))
		})
	}
}

#[async_trait]
impl<T: ClientDirectory + ?Sized> ClientDirectory for Deadline<T> {
	async fn find(&self, client_id: &str) -> Result<Option<RegisteredClient>, DomainError> {
		self.bounded(self.inner.find(client_id)).await
	}

	async fn verify_secret(&self, client_id: &str, secret: &str) -> Result<bool, DomainError> {
		self.bounded(self.inner.verify_secret(client_id, secret))
			.await
	}
}

#[async_trait]
impl<T: AccountDirectory + ?Sized> AccountDirectory for Deadline<T> {
	async fn find(&self, sub: &Subject) -> Result<Option<Account>, DomainError> {
		self.bounded(self.inner.find(sub)).await
	}
}

#[async_trait]
impl<T: AdministratorDirectory + ?Sized> AdministratorDirectory for Deadline<T> {
	async fn check(&self, sub: &Subject, acr: Acr) -> Result<AdministratorStatus, DomainError> {
		self.bounded(self.inner.check(sub, acr)).await
	}
}

#[async_trait]
impl<T: TokenSigner + ?Sized> TokenSigner for Deadline<T> {
	async fn sign(
		&self,
		alg: SigningAlg,
		typ: Option<&str>,
		claims: &[u8],
	) -> Result<String, DomainError> {
		self.bounded(self.inner.sign(alg, typ, claims)).await
	}
}

#[async_trait]
impl<T: RequestObjectDecrypter + ?Sized> RequestObjectDecrypter for Deadline<T> {
	async fn decrypt(&self, jwe: &str) -> Result<Vec<u8>, DecryptError> {
		self.wait(self.inner.decrypt(jwe))
			.await
			.unwrap_or(Err(DecryptError::Unavailable))
	}
}

#[async_trait]
impl<T: IssuerKeys + ?Sized> IssuerKeys for Deadline<T> {
	async fn published(&self) -> Result<JwkSet, DomainError> {
		self.bounded(self.inner.published()).await
	}
}

#[async_trait]
impl<T: ConsentService + ?Sized> ConsentService for Deadline<T> {
	async fn decide(&self, query: &ConsentQuery) -> Result<ConsentDecision, DomainError> {
		self.bounded(self.inner.decide(query)).await
	}

	async fn result(
		&self,
		id: &PendingRequestId,
		sub: &Subject,
	) -> Result<ConsentResult, DomainError> {
		self.bounded(self.inner.result(id, sub)).await
	}

	fn screen_location(&self, id: &PendingRequestId) -> String {
		self.inner.screen_location(id)
	}
}

#[async_trait]
impl<T: BrowserSessions + ?Sized> BrowserSessions for Deadline<T> {
	async fn owner(
		&self,
		sid: &SessionId,
		cookies: &PresentedCookies,
		now: Timestamp,
	) -> Result<Option<Subject>, DomainError> {
		self.bounded(self.inner.owner(sid, cookies, now)).await
	}
}
