//! Fail closed on a dependency that does not answer (BR-011, FR-045, FR-046):
//! every call to another context is given up on after [`DEPENDENCY_TIMEOUT`]
//! and reported as unavailable. Dropping the call drops the transaction of its
//! caller, so nothing is left half done.

use std::future::Future;
use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;

use crate::consent_and_grants::application::ports::{
	AccessControl, AccessError, BrowserSessions, Client, ClientDirectory, PendingRequest,
	PendingRequests, PresentedCookies, TokenRevocation,
};
use crate::consent_and_grants::domain::{ClientId, GrantKey, RequestId, RevocationCause, Subject};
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
			eprintln!("identity-provider: consent-and-grants: a dependency did not answer in time");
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
	async fn find(&self, client_id: &ClientId) -> Result<Option<Client>, DomainError> {
		self.bounded(self.inner.find(client_id)).await
	}

	/// The limit is for the whole page.
	async fn find_all(&self, client_ids: &[ClientId]) -> Result<Vec<Option<Client>>, DomainError> {
		self.bounded(self.inner.find_all(client_ids)).await
	}
}

#[async_trait]
impl<T: PendingRequests + ?Sized> PendingRequests for Deadline<T> {
	async fn find(&self, id: &RequestId) -> Result<Option<PendingRequest>, DomainError> {
		self.bounded(self.inner.find(id)).await
	}

	fn return_location(&self, id: &RequestId) -> String {
		self.inner.return_location(id)
	}

	fn decide_again_location(&self, id: &RequestId) -> String {
		self.inner.decide_again_location(id)
	}
}

#[async_trait]
impl<T: BrowserSessions + ?Sized> BrowserSessions for Deadline<T> {
	async fn has_session_of(
		&self,
		sub: &Subject,
		cookies: &PresentedCookies,
		now: Timestamp,
	) -> Result<bool, DomainError> {
		self.bounded(self.inner.has_session_of(sub, cookies, now))
			.await
	}
}

#[async_trait]
impl<T: TokenRevocation + ?Sized> TokenRevocation for Deadline<T> {
	async fn grant_revoked(
		&self,
		grant: &GrantKey,
		cause: RevocationCause,
	) -> Result<(), DomainError> {
		self.bounded(self.inner.grant_revoked(grant, cause)).await
	}
}

#[async_trait]
impl<T: AccessControl + ?Sized> AccessControl for Deadline<T> {
	async fn user(&self, authorization: Option<&str>) -> Result<(Subject, ClientId), AccessError> {
		self.wait(self.inner.user(authorization))
			.await
			.unwrap_or(Err(AccessError::Unavailable))
	}

	async fn administrator(&self, authorization: Option<&str>) -> Result<Subject, AccessError> {
		self.wait(self.inner.administrator(authorization))
			.await
			.unwrap_or(Err(AccessError::Unavailable))
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	/// Never answers.
	struct Hung;

	#[async_trait]
	impl ClientDirectory for Hung {
		async fn find(&self, _: &ClientId) -> Result<Option<Client>, DomainError> {
			std::future::pending().await
		}
	}

	#[async_trait]
	impl PendingRequests for Hung {
		async fn find(&self, _: &RequestId) -> Result<Option<PendingRequest>, DomainError> {
			std::future::pending().await
		}
		fn return_location(&self, _: &RequestId) -> String {
			"/return".to_owned()
		}
		fn decide_again_location(&self, _: &RequestId) -> String {
			"/again".to_owned()
		}
	}

	#[async_trait]
	impl BrowserSessions for Hung {
		async fn has_session_of(
			&self,
			_: &Subject,
			_: &PresentedCookies,
			_: Timestamp,
		) -> Result<bool, DomainError> {
			std::future::pending().await
		}
	}

	#[async_trait]
	impl TokenRevocation for Hung {
		async fn grant_revoked(&self, _: &GrantKey, _: RevocationCause) -> Result<(), DomainError> {
			std::future::pending().await
		}
	}

	#[async_trait]
	impl AccessControl for Hung {
		async fn user(&self, _: Option<&str>) -> Result<(Subject, ClientId), AccessError> {
			std::future::pending().await
		}
		async fn administrator(&self, _: Option<&str>) -> Result<Subject, AccessError> {
			std::future::pending().await
		}
	}

	// FR-045, FR-046, BR-011
	#[tokio::test]
	async fn every_port_is_given_up_on() {
		assert_eq!(DEPENDENCY_TIMEOUT, Duration::from_secs(2));
		let port = Deadline::within(Arc::new(Hung), Duration::from_millis(5));
		let client = ClientId::parse("app-a").unwrap();
		let sub = Subject::parse("7d4f0c1e-3b52-4a0e-9a53-0c4b1f5f2a10").unwrap();
		let id = RequestId::parse(&"a".repeat(43)).unwrap();
		let now = Timestamp::from_epoch_secs(1);
		assert!(ClientDirectory::find(&port, &client).await.is_err());
		assert!(port.find_all(std::slice::from_ref(&client)).await.is_err());
		assert!(PendingRequests::find(&port, &id).await.is_err());
		let cookies = PresentedCookies::default();
		assert!(port.has_session_of(&sub, &cookies, now).await.is_err());
		let grant = GrantKey::new(sub, client);
		let revoked = port.grant_revoked(&grant, RevocationCause::User).await;
		assert!(revoked.is_err());
		assert_eq!(port.user(None).await, Err(AccessError::Unavailable));
		let admin = port.administrator(None).await;
		assert_eq!(admin, Err(AccessError::Unavailable));
		assert_eq!(port.return_location(&id), "/return");
		assert_eq!(port.decide_again_location(&id), "/again");
	}
}
