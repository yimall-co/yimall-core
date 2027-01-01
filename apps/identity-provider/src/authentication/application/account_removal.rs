//! Closing of every session of an account that was deactivated, is being
//! deleted or was deleted (US-008: FR-058, FR-103, BR-014).

use super::audit_trail::{closing_event, record};
use super::flow::{LoginFlow, RequestError};
use super::ports::AccountStanding;
use crate::authentication::domain::{
	BrowserIdHash, CloseCause, RequestContext, Session, SessionId, Subject,
};
use crate::shared_kernel::DomainError;

/// Why a session that was just opened does not stand.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum NotKept {
	/// The account is not active any more.
	AccountRemoved,
	/// `identity-and-accounts` did not answer: fail closed (BR-017).
	Unavailable,
}

impl LoginFlow {
	/// Looks at the account again once its new session is **committed**. The
	/// state was read before the credentials were verified, and the account may
	/// have left since: its notice closed what there was then, not this one,
	/// which would come back to life if the account is reactivated.
	///
	/// Either this sees the account gone, or it leaves later and its notice
	/// finds the session already stored: one of the two closes it.
	pub(super) async fn keep_if_active(&self, session: &Session) -> Result<(), NotKept> {
		let (refusal, cause) = match self.bounded(self.directory.find(session.sub())).await {
			Some(Ok(Some(account))) if account.standing == AccountStanding::Active => {
				return Ok(());
			}
			Some(Ok(_)) => (NotKept::AccountRemoved, CloseCause::AccountRemoval),
			Some(Err(_)) | None => (NotKept::Unavailable, CloseCause::Logout),
		};
		// Without storage the session stays open, but nobody has its cookie.
		if self.close_one(session.sid(), cause).await.is_ok() {
			self.announce_and_remove(session.sid(), cause).await;
		}
		Err(refusal)
	}

	async fn close_one(&self, sid: &SessionId, cause: CloseCause) -> Result<(), DomainError> {
		let now = self.clock.now();
		let mut tx = self.unit_of_work.begin().await?;
		let Some(mut session) = tx.sessions().find_by_id(sid).await? else {
			return Ok(());
		};
		// Already closed by the notice: nothing to do.
		if session.close(cause, now).is_err() {
			return Ok(());
		}
		tx.sessions().save(&session).await?;
		record(
			tx.as_mut(),
			closing_event(&session, cause, session.context(), now),
		)
		.await?;
		tx.commit().await
	}

	/// Closes the open sessions of `sub`, in every browser, with the cause
	/// `account_removal`, and tells `authorization` each one (FR-052). Once
	/// this answers, no session is valid; a notice that `authorization` did
	/// not answer is retried by the maintenance, like any other closing.
	///
	/// Repeated, it finds nothing open and confirms again (FR-103). It is the
	/// account that left, not a request: no IP or user agent is recorded.
	pub async fn close_sessions_of_account(&self, sub: &Subject) -> Result<(), RequestError> {
		let closed = self
			.try_close_sessions_of_account(sub)
			.await
			.map_err(|_| RequestError::Unavailable)?;
		for sid in &closed {
			if !self
				.announce_and_remove(sid, CloseCause::AccountRemoval)
				.await
			{
				break;
			}
		}
		Ok(())
	}

	async fn try_close_sessions_of_account(
		&self,
		sub: &Subject,
	) -> Result<Vec<SessionId>, DomainError> {
		let now = self.clock.now();
		let mut tx = self.unit_of_work.begin().await?;
		let mut browsers: Vec<BrowserIdHash> = Vec::new();
		for session in tx.sessions().open_of_subject(sub).await? {
			if !browsers.iter().any(|b| b.matches(session.browser())) {
				browsers.push(session.browser().clone());
			}
		}
		// Always in the same order: two closings never wait for each other.
		browsers.sort_by(|a, b| a.as_str().cmp(b.as_str()));
		for browser in &browsers {
			tx.sessions().lock_browser(browser).await?;
		}
		let mut closed = Vec::new();
		// Read again under the locks: a login may have slipped in.
		for mut session in tx.sessions().open_of_subject(sub).await? {
			session
				.close(CloseCause::AccountRemoval, now)
				.map_err(|_| DomainError::unavailable("the stored session is inconsistent"))?;
			tx.sessions().save(&session).await?;
			record(
				tx.as_mut(),
				closing_event(
					&session,
					CloseCause::AccountRemoval,
					&RequestContext::none(),
					now,
				),
			)
			.await?;
			closed.push(session.sid().clone());
		}
		tx.commit().await?;
		Ok(closed)
	}
}
