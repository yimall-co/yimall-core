//! What other contexts notify about accounts and clients (US-010, FR-038 to
//! FR-043, FR-051, FR-052). `Ok(())` confirms the notice; with an error the
//! sender repeats it, and a repeated one is confirmed without applying it
//! again.
//!
//! A client may have many grants, so they are changed in committed batches of
//! [`NOTICE_BATCH`]. Each batch only takes what is still to be changed: a
//! notice that is interrupted goes on where it was.

use std::sync::Arc;

use super::audit_trail::record_changes;
use super::ports::{ClientDirectory, Clock, Transaction, UnitOfWork};
use crate::consent_and_grants::domain::{
	Actor, ClientId, NoticeId, RequestContext, RevocationCause, Subject,
};
use crate::shared_kernel::DomainError;

/// Grants changed per transaction.
pub const NOTICE_BATCH: usize = 200;

/// The new trust level of a client.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrustLevel {
	/// `propio`.
	FirstParty,
	/// `tercero`.
	ThirdParty,
}

/// The new state of an account.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AccountState {
	/// `desactivada`.
	Deactivated,
	/// `en borrado`.
	PendingDeletion,
	/// `borrada`.
	Deleted,
}

pub struct LifecycleNotices {
	clients: Arc<dyn ClientDirectory>,
	uow: Arc<dyn UnitOfWork>,
	clock: Arc<dyn Clock>,
}

impl LifecycleNotices {
	pub fn new(
		clients: Arc<dyn ClientDirectory>,
		uow: Arc<dyn UnitOfWork>,
		clock: Arc<dyn Clock>,
	) -> Self {
		Self {
			clients,
			uow,
			clock,
		}
	}

	/// FR-040: one revocation, with its notice to `authorization`, per grant.
	pub async fn client_revoked(
		&self,
		notice: &NoticeId,
		client_id: &ClientId,
	) -> Result<(), DomainError> {
		loop {
			let mut tx = self.uow.begin().await?;
			tx.lock_client(client_id).await?;
			if tx.notices().is_applied(notice).await? {
				return Ok(());
			}
			let grants = tx
				.grants()
				.of_client_for_update(client_id, NOTICE_BATCH)
				.await?;
			let last = grants.len() < NOTICE_BATCH;
			let now = self.clock.now();
			for mut grant in grants {
				grant.revoke(RevocationCause::ClientRevoked, now);
				tx.grants().delete(grant.key()).await?;
				record_changes(
					tx.as_mut(),
					&mut grant,
					&Actor::ClientRegistry,
					&RequestContext::default(),
				)
				.await?;
			}
			if self.finish(tx, notice, last).await? {
				return Ok(());
			}
		}
	}

	/// FR-042, FR-051, FR-052.
	pub async fn trust_level_changed(
		&self,
		notice: &NoticeId,
		client_id: &ClientId,
		level: TrustLevel,
	) -> Result<(), DomainError> {
		if level == TrustLevel::FirstParty {
			return self.applied(notice).await;
		}
		loop {
			let mut tx = self.uow.begin().await?;
			tx.lock_client(client_id).await?;
			if tx.notices().is_applied(notice).await? {
				return Ok(());
			}
			// The scopes that are registered now, not the ones of the notice.
			// Read after the lock: no acceptance in between is trimmed by an
			// older list.
			let registered = self
				.clients
				.find(client_id)
				.await?
				.map(|client| client.scopes)
				.unwrap_or_default();
			let grants = tx
				.grants()
				.exceeding_for_update(client_id, &registered, NOTICE_BATCH)
				.await?;
			let last = grants.len() < NOTICE_BATCH;
			let now = self.clock.now();
			for mut grant in grants {
				if grant.trim(&registered, now) {
					tx.grants().save(&grant).await?;
				} else {
					tx.grants().delete(grant.key()).await?;
				}
				record_changes(
					tx.as_mut(),
					&mut grant,
					&Actor::ClientRegistry,
					&RequestContext::default(),
				)
				.await?;
			}
			if self.finish(tx, notice, last).await? {
				return Ok(());
			}
		}
	}

	/// FR-038, FR-039.
	pub async fn account_state_changed(
		&self,
		notice: &NoticeId,
		sub: &Subject,
		state: AccountState,
	) -> Result<(), DomainError> {
		if state != AccountState::Deleted {
			return self.applied(notice).await;
		}
		loop {
			let mut tx = self.uow.begin().await?;
			tx.lock_subject(sub).await?;
			if tx.notices().is_applied(notice).await? {
				return Ok(());
			}
			let grants = tx.grants().of_subject_for_update(sub, NOTICE_BATCH).await?;
			let last = grants.len() < NOTICE_BATCH;
			let now = self.clock.now();
			for mut grant in grants {
				grant.delete_with_account(now);
				tx.grants().delete(grant.key()).await?;
				record_changes(
					tx.as_mut(),
					&mut grant,
					&Actor::IdentityAndAccounts,
					&RequestContext::default(),
				)
				.await?;
			}
			if self.finish(tx, notice, last).await? {
				return Ok(());
			}
		}
	}

	/// Commits a batch; the last one marks the notice as applied.
	async fn finish(
		&self,
		mut tx: Box<dyn Transaction + '_>,
		notice: &NoticeId,
		last: bool,
	) -> Result<bool, DomainError> {
		if last {
			tx.notices().mark_applied(notice, self.clock.now()).await?;
		}
		tx.commit().await?;
		Ok(last)
	}

	/// A notice that changes nothing.
	async fn applied(&self, notice: &NoticeId) -> Result<(), DomainError> {
		let tx = self.uow.begin().await?;
		self.finish(tx, notice, true).await.map(|_| ())
	}
}
