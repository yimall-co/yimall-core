//! What other contexts notify and ends tokens: a closed session
//! (`authentication`, FR-126), a removed account (`identity-and-accounts`,
//! FR-107) and a revoked grant (`consent-and-grants`, FR-136).
//!
//! Notices are delivered at least once. Each one is one transaction that takes
//! the lock of its scope (decision D-13) and confirms only once it committed;
//! a repeat finds nothing left to revoke and changes nothing.

use std::sync::Arc;

use async_trait::async_trait;

use super::ports::{Clock, SessionEnded, UnitOfWork};
use super::revoke_scope;
use crate::authorization::domain::{
	AccountState, AuditContext, ClientId, RevocationCause, RevocationScope, SessionId, Subject,
};
use crate::shared_kernel::DomainError;

pub struct RevocationNotices {
	uow: Arc<dyn UnitOfWork>,
	clock: Arc<dyn Clock>,
}

impl RevocationNotices {
	pub fn new(uow: Arc<dyn UnitOfWork>, clock: Arc<dyn Clock>) -> Self {
		Self { uow, clock }
	}

	/// FR-107, FR-140: the account reached `state`. Returns how many tokens,
	/// ID tokens included, were revoked.
	pub async fn account_removed(
		&self,
		sub: &Subject,
		state: AccountState,
	) -> Result<usize, DomainError> {
		self.revoke(
			RevocationScope::User(sub.clone()),
			RevocationCause::AccountDeactivation(Some(state)),
		)
		.await
	}

	/// FR-136: the grant of the pair was revoked, by the user, by an
	/// administrator or because the client was revoked: the same effect here.
	pub async fn grant_revoked(
		&self,
		sub: &Subject,
		client_id: &ClientId,
	) -> Result<usize, DomainError> {
		let scope = RevocationScope::Grant {
			sub: sub.clone(),
			client_id: client_id.clone(),
		};
		self.revoke(scope, RevocationCause::GrantRevocation).await
	}

	async fn revoke(
		&self,
		scope: RevocationScope,
		cause: RevocationCause,
	) -> Result<usize, DomainError> {
		let mut tx = self.uow.begin().await?;
		tx.lock_revocation(&scope).await?;
		let revoked = revoke_scope(
			tx.as_mut(),
			&scope,
			cause,
			self.clock.now(),
			&AuditContext::default(),
		)
		.await?;
		tx.commit().await?;
		Ok(revoked)
	}
}

#[async_trait]
impl SessionEnded for RevocationNotices {
	/// FR-102, FR-126, BR-015.
	async fn session_ended(
		&self,
		sid: &SessionId,
		cause: RevocationCause,
	) -> Result<(), DomainError> {
		self.revoke(RevocationScope::Session(sid.clone()), cause)
			.await
			.map(drop)
	}
}
