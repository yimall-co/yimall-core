//! What `authentication` does with a pending request: it reads it and records
//! the outcome in it (FR-032; FR-001, FR-003 to FR-005 of that context).

use std::sync::Arc;

use super::ports::{Clock, PendingRequestQueries, UnitOfWork};
use crate::authorization::domain::{
	NoUserOutcome, PendingRequestId, RequestParameters, Subject, UserAuthentication,
};
use crate::shared_kernel::DomainError;

pub struct PendingInteractions {
	queries: Arc<dyn PendingRequestQueries>,
	uow: Arc<dyn UnitOfWork>,
	clock: Arc<dyn Clock>,
}

impl PendingInteractions {
	pub fn new(
		queries: Arc<dyn PendingRequestQueries>,
		uow: Arc<dyn UnitOfWork>,
		clock: Arc<dyn Clock>,
	) -> Self {
		Self {
			queries,
			uow,
			clock,
		}
	}

	/// The open request with that identifier; `None` if it does not exist,
	/// expired or was already answered.
	pub async fn find(&self, id: &str) -> Result<Option<RequestParameters>, DomainError> {
		let Some(id) = PendingRequestId::parse(id) else {
			return Ok(None);
		};
		let request = self
			.queries
			.open_request(&id.hash(), self.clock.now())
			.await?;
		Ok(request.map(|request| request.data().parameters.clone()))
	}

	/// What `authorization` asks to close (FR-101): the `sub` of the hint and
	/// the `logout_hint`. `None` if there is no such open logout.
	pub async fn find_logout(
		&self,
		id: &str,
	) -> Result<Option<(Option<Subject>, Option<String>)>, DomainError> {
		let Some(id) = PendingRequestId::parse(id) else {
			return Ok(None);
		};
		let request = self
			.queries
			.open_logout(&id.hash(), self.clock.now())
			.await?;
		Ok(request.map(|request| {
			let data = request.data();
			(data.sub.clone(), data.logout_hint.clone())
		}))
	}

	/// The session was closed, or there was none to close. `false` if the
	/// logout is gone.
	pub async fn logout_done(&self, id: &str) -> Result<bool, DomainError> {
		let Some(id) = PendingRequestId::parse(id) else {
			return Ok(false);
		};
		let now = self.clock.now();
		let mut tx = self.uow.begin().await?;
		let Some(mut request) = tx.logout_requests().find_for_update(&id.hash()).await? else {
			return Ok(false);
		};
		if request.mark_done(now).is_err() {
			return Ok(false);
		}
		tx.logout_requests().save(&request).await?;
		tx.commit().await?;
		Ok(true)
	}

	/// The user that was authenticated. `false` if the request is gone.
	pub async fn authenticated(
		&self,
		id: &str,
		authentication: UserAuthentication,
	) -> Result<bool, DomainError> {
		self.record(id, Ok(authentication)).await
	}

	/// An outcome without user. `false` if the request is gone.
	pub async fn without_user(
		&self,
		id: &str,
		outcome: NoUserOutcome,
	) -> Result<bool, DomainError> {
		self.record(id, Err(outcome)).await
	}

	async fn record(
		&self,
		id: &str,
		outcome: Result<UserAuthentication, NoUserOutcome>,
	) -> Result<bool, DomainError> {
		let Some(id) = PendingRequestId::parse(id) else {
			return Ok(false);
		};
		let now = self.clock.now();
		let mut tx = self.uow.begin().await?;
		let Some(mut request) = tx.pending_requests().find_for_update(&id.hash()).await? else {
			return Ok(false);
		};
		let recorded = match outcome {
			Ok(authentication) => request.record_authentication(authentication, now),
			Err(outcome) => request.record_no_user(outcome, now),
		};
		if recorded.is_err() {
			return Ok(false);
		}
		tx.pending_requests().save(&request).await?;
		tx.commit().await?;
		Ok(true)
	}
}
