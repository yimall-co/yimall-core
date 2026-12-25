//! In-memory double of the contract with `authorization`, for tests and for a
//! process without that context: it holds the pending requests and records
//! what this context hands back. It implements both ports, as
//! `AuthorizationAcl` does. A pending request lives 10 minutes (BR-026 of
//! `authorization`).

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use async_trait::async_trait;

use crate::authentication::application::ports::{
	AuthenticationOutcome, AuthorizationResultSink, Clock, PendingAuthorizationRequest,
	PendingRequest, PendingRequestId, PendingRequestUnavailable, RequestedLogout, ResultSinkError,
};
use crate::authentication::domain::{CloseCause, SessionId};
use crate::shared_kernel::Timestamp;

/// A pending request lives 10 minutes (BR-026 of `authorization`).
pub const PENDING_REQUEST_TTL_SECS: i64 = 600;

struct Entry {
	request: PendingRequest,
	created_at: Timestamp,
	delivered: Vec<AuthenticationOutcome>,
}

/// Cloning shares the state.
#[derive(Clone)]
pub struct InMemoryAuthorization {
	clock: Arc<dyn Clock>,
	entries: Arc<Mutex<HashMap<String, Entry>>>,
	/// The logouts asked, and whether they were reported done.
	logouts: Arc<Mutex<HashMap<String, (RequestedLogout, bool)>>>,
	/// The notices of ended sessions, in order (FR-052, FR-053).
	closed: Arc<Mutex<Vec<(SessionId, CloseCause)>>>,
	down: Arc<AtomicBool>,
	delay_millis: Arc<AtomicU64>,
}

impl InMemoryAuthorization {
	pub fn new(clock: Arc<dyn Clock>) -> Self {
		Self {
			clock,
			entries: Arc::default(),
			logouts: Arc::default(),
			closed: Arc::default(),
			down: Arc::default(),
			delay_millis: Arc::default(),
		}
	}

	/// A pending request created now.
	pub fn add_request(&self, request: PendingRequest) {
		self.add_request_created_at(request, self.clock.now());
	}

	/// A pending request created at `created_at`.
	pub fn add_request_created_at(&self, request: PendingRequest, created_at: Timestamp) {
		let id = request.id.as_str().to_owned();
		self.lock().insert(
			id,
			Entry {
				request,
				created_at,
				delivered: Vec::new(),
			},
		);
	}

	/// What this context handed back for the request, in order.
	pub fn delivered(&self, id: &PendingRequestId) -> Vec<AuthenticationOutcome> {
		self.lock()
			.get(id.as_str())
			.map(|entry| entry.delivered.clone())
			.unwrap_or_default()
	}

	/// A logout asked by `authorization`.
	pub fn add_logout(&self, id: &PendingRequestId, logout: RequestedLogout) {
		self.logouts_held()
			.insert(id.as_str().to_owned(), (logout, false));
	}

	/// Whether that logout was reported done.
	pub fn logout_reported(&self, id: &PendingRequestId) -> bool {
		self.logouts_held()
			.get(id.as_str())
			.is_some_and(|(_, done)| *done)
	}

	fn logouts_held(&self) -> std::sync::MutexGuard<'_, HashMap<String, (RequestedLogout, bool)>> {
		self.logouts.lock().unwrap_or_else(PoisonError::into_inner)
	}

	/// The notices of ended sessions received so far, oldest first.
	pub fn closed_notices(&self) -> Vec<(SessionId, CloseCause)> {
		self.closed
			.lock()
			.unwrap_or_else(PoisonError::into_inner)
			.clone()
	}

	/// Tests only: while `true`, both ports answer as an unreachable
	/// `authorization`.
	pub fn set_down(&self, down: bool) {
		self.down.store(down, Ordering::SeqCst);
	}

	/// Tests only: both ports wait this long before answering.
	pub fn set_delay(&self, delay: Duration) {
		let millis = u64::try_from(delay.as_millis()).unwrap_or(u64::MAX);
		self.delay_millis.store(millis, Ordering::SeqCst);
	}

	fn lock(&self) -> std::sync::MutexGuard<'_, HashMap<String, Entry>> {
		self.entries.lock().unwrap_or_else(PoisonError::into_inner)
	}

	async fn simulate_latency(&self) {
		let millis = self.delay_millis.load(Ordering::SeqCst);
		if millis > 0 {
			tokio::time::sleep(Duration::from_millis(millis)).await;
		}
	}

	fn is_alive(&self, entry: &Entry) -> bool {
		self.clock.now().secs_until(entry.created_at) >= -PENDING_REQUEST_TTL_SECS
	}
}

#[async_trait]
impl PendingAuthorizationRequest for InMemoryAuthorization {
	async fn find(
		&self,
		id: &PendingRequestId,
	) -> Result<Option<PendingRequest>, PendingRequestUnavailable> {
		self.simulate_latency().await;
		if self.down.load(Ordering::SeqCst) {
			return Err(PendingRequestUnavailable);
		}
		Ok(self
			.lock()
			.get(id.as_str())
			.filter(|entry| self.is_alive(entry))
			.map(|entry| entry.request.clone()))
	}

	async fn find_logout(
		&self,
		id: &PendingRequestId,
	) -> Result<Option<RequestedLogout>, PendingRequestUnavailable> {
		self.simulate_latency().await;
		if self.down.load(Ordering::SeqCst) {
			return Err(PendingRequestUnavailable);
		}
		Ok(self
			.logouts_held()
			.get(id.as_str())
			.map(|(logout, _)| logout.clone()))
	}
}

#[async_trait]
impl AuthorizationResultSink for InMemoryAuthorization {
	async fn deliver(
		&self,
		id: &PendingRequestId,
		outcome: AuthenticationOutcome,
	) -> Result<(), ResultSinkError> {
		self.simulate_latency().await;
		if self.down.load(Ordering::SeqCst) {
			return Err(ResultSinkError::Unavailable);
		}
		let mut entries = self.lock();
		match entries
			.get_mut(id.as_str())
			.filter(|entry| self.is_alive(entry))
		{
			Some(entry) => {
				entry.delivered.push(outcome);
				Ok(())
			}
			None => Err(ResultSinkError::RequestGone),
		}
	}

	async fn session_closed(
		&self,
		sid: &SessionId,
		cause: CloseCause,
	) -> Result<(), ResultSinkError> {
		self.simulate_latency().await;
		if self.down.load(Ordering::SeqCst) {
			return Err(ResultSinkError::Unavailable);
		}
		self.closed
			.lock()
			.unwrap_or_else(PoisonError::into_inner)
			.push((sid.clone(), cause));
		Ok(())
	}

	fn return_location(&self, id: &PendingRequestId) -> String {
		format!("/authorize/resume/{}", id.as_str())
	}

	async fn logout_done(&self, id: &PendingRequestId) -> Result<(), ResultSinkError> {
		self.simulate_latency().await;
		if self.down.load(Ordering::SeqCst) {
			return Err(ResultSinkError::Unavailable);
		}
		match self.logouts_held().get_mut(id.as_str()) {
			Some((_, done)) => {
				*done = true;
				Ok(())
			}
			None => Err(ResultSinkError::RequestGone),
		}
	}

	fn logout_return_location(&self, id: &PendingRequestId) -> String {
		format!("/logout/resume/{}", id.as_str())
	}
}

#[cfg(test)]
mod tests {
	use super::*;
	use crate::authentication::application::ports::{NoUserResult, PromptSet};
	use crate::authentication::infrastructure::memory::ManualClock;

	const T0: i64 = 1_797_242_400;

	fn request(id: &str) -> PendingRequest {
		PendingRequest {
			id: PendingRequestId::parse(id).unwrap(),
			prompt: PromptSet::default(),
			max_age: None,
			acr_values: Vec::new(),
			login_hint: None,
			id_token_hint_sub: None,
			client_id: None,
		}
	}

	fn adapter() -> (Arc<ManualClock>, InMemoryAuthorization) {
		let clock = Arc::new(ManualClock::new(Timestamp::from_epoch_secs(T0)));
		(clock.clone(), InMemoryAuthorization::new(clock))
	}

	// FR-002, BR-026 of `authorization`
	#[tokio::test]
	async fn a_request_lives_ten_minutes() {
		let (clock, adapter) = adapter();
		adapter.add_request(request("req-1"));
		let id = PendingRequestId::parse("req-1").unwrap();
		clock.advance_secs(PENDING_REQUEST_TTL_SECS);
		assert!(adapter.find(&id).await.unwrap().is_some());
		clock.advance_secs(1);
		assert!(adapter.find(&id).await.unwrap().is_none());
		assert_eq!(
			adapter
				.deliver(&id, AuthenticationOutcome::NoUser(NoUserResult::Cancelled))
				.await,
			Err(ResultSinkError::RequestGone)
		);
		let unknown = PendingRequestId::parse("nope").unwrap();
		assert!(adapter.find(&unknown).await.unwrap().is_none());
	}

	#[tokio::test]
	async fn what_is_handed_back_is_recorded_in_order() {
		let (_, adapter) = adapter();
		adapter.add_request(request("req-1"));
		let id = PendingRequestId::parse("req-1").unwrap();
		for result in [NoUserResult::Cancelled, NoUserResult::LoginRequired] {
			adapter
				.deliver(&id, AuthenticationOutcome::NoUser(result))
				.await
				.unwrap();
		}
		assert_eq!(
			adapter.delivered(&id),
			[
				AuthenticationOutcome::NoUser(NoUserResult::Cancelled),
				AuthenticationOutcome::NoUser(NoUserResult::LoginRequired),
			]
		);
	}

	// FR-052, FR-053: the notice is the `sid` and the cause, in order, and it
	// needs no pending request
	#[tokio::test]
	async fn the_notices_of_ended_sessions_are_recorded_in_order_and_fail_when_down() {
		let (_, adapter) = adapter();
		let first = SessionId::generate().unwrap();
		let second = SessionId::generate().unwrap();
		adapter
			.session_closed(&first, CloseCause::Logout)
			.await
			.unwrap();
		adapter.set_down(true);
		assert_eq!(
			adapter
				.session_closed(&second, CloseCause::Expiration)
				.await,
			Err(ResultSinkError::Unavailable)
		);
		adapter.set_down(false);
		adapter
			.session_closed(&second, CloseCause::Expiration)
			.await
			.unwrap();
		assert_eq!(
			adapter.closed_notices(),
			[
				(first, CloseCause::Logout),
				(second, CloseCause::Expiration)
			]
		);
	}

	#[tokio::test]
	async fn an_unreachable_authorization_fails_both_ports() {
		let (_, adapter) = adapter();
		adapter.add_request(request("req-1"));
		let id = PendingRequestId::parse("req-1").unwrap();
		adapter.set_down(true);
		assert_eq!(adapter.find(&id).await, Err(PendingRequestUnavailable));
		assert_eq!(
			adapter
				.deliver(&id, AuthenticationOutcome::NoUser(NoUserResult::Cancelled))
				.await,
			Err(ResultSinkError::Unavailable)
		);
		adapter.set_down(false);
		assert!(adapter.find(&id).await.unwrap().is_some());
	}
}
