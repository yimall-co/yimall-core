//! Closing of every session of an account that was deactivated, is being
//! deleted or was deleted (US-008: FR-058, FR-103, BR-014), or whose owner
//! changed the password (US-018: FR-101, FR-103, BR-030).

use super::audit_trail::{closing_event, record};
use super::flow::{LoginFlow, RequestError, Who};
use super::ports::{AccountStanding, SecurityNotice};
use crate::authentication::domain::{
	BrowserIdHash, CloseCause, RequestContext, Session, SessionId, Subject,
};
use crate::shared_kernel::{DomainError, Timestamp};

/// A login that checked the old password may store its session a moment after
/// the change: it is closed too.
const LOGIN_IN_FLIGHT_SECS: i64 = 5;

/// Why a session that was just opened does not stand.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum NotKept {
	/// The account is not active any more.
	AccountRemoved,
	/// The password it was opened with is not the one of the account any more.
	PasswordChanged,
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
	///
	/// The same goes for the password, checked at `password_at`: if it changed
	/// since, the session falls here even if the notice comes late or passed
	/// already. `None` when the session does not come from a password.
	pub(super) async fn keep_if_active(
		&self,
		session: &Session,
		password_at: Option<Timestamp>,
	) -> Result<(), NotKept> {
		let (refusal, cause) = match self.bounded(self.directory.find(session.sub())).await {
			Some(Ok(Some(account))) if account.standing == AccountStanding::Active => {
				if !password_at.is_some_and(|at| account.password_changed_since(at)) {
					return Ok(());
				}
				(NotKept::PasswordChanged, CloseCause::PasswordChange)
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

	/// Closes the open sessions of `sub`, in every browser, with `cause`, and
	/// tells `authorization` each one (FR-052). Once
	/// this answers, no session is valid; a notice that `authorization` did
	/// not answer is retried by the maintenance, like any other closing.
	///
	/// The logins waiting for a second factor are discarded too.
	///
	/// Repeated, it finds nothing open and confirms again (FR-103). It is the
	/// account that left, not a request: no IP or user agent is recorded.
	///
	/// With `opened_until`, only what was authenticated until then: a late or
	/// repeated password change leaves the sessions opened with the new one.
	///
	/// A password change is also told to the person (FR-075), only when it
	/// closed something: a repeated request does not send the notice again. It
	/// goes before the notices to `authorization`, which are retried.
	pub async fn close_sessions_of_account(
		&self,
		sub: &Subject,
		cause: CloseCause,
		opened_until: Option<Timestamp>,
	) -> Result<(), RequestError> {
		let closed = self
			.try_close_sessions_of_account(sub, cause, opened_until)
			.await
			.map_err(|_| RequestError::Unavailable)?;
		if cause == CloseCause::PasswordChange
			&& !closed.is_empty()
			&& let Ok(Some(email)) = self.email_of(sub).await
		{
			let context = RequestContext::none();
			let who = Who {
				sub: Some(sub),
				client_id: None,
				context: &context,
			};
			self.notify(&email, SecurityNotice::PasswordChanged, who)
				.await;
		}
		for sid in &closed {
			if !self.announce_and_remove(sid, cause).await {
				break;
			}
		}
		Ok(())
	}

	async fn try_close_sessions_of_account(
		&self,
		sub: &Subject,
		cause: CloseCause,
		opened_until: Option<Timestamp>,
	) -> Result<Vec<SessionId>, DomainError> {
		let now = self.clock.now();
		let limit = opened_until.map(|at| at.plus_secs(LOGIN_IN_FLIGHT_SECS));
		let mut tx = self.unit_of_work.begin().await?;
		// The logins halfway passed the old password: the second factor does not
		// finish them. Before reading the sessions: one that is finishing right
		// now holds its row, and its session is there once this goes on.
		tx.pending_logins().delete_of_account(sub, limit).await?;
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
			if limit.is_some_and(|limit| limit.is_before(session.auth_time())) {
				continue;
			}
			session
				.close(cause, now)
				.map_err(|_| DomainError::unavailable("the stored session is inconsistent"))?;
			tx.sessions().save(&session).await?;
			record(
				tx.as_mut(),
				closing_event(&session, cause, &RequestContext::none(), now),
			)
			.await?;
			closed.push(session.sid().clone());
		}
		tx.commit().await?;
		Ok(closed)
	}
}
