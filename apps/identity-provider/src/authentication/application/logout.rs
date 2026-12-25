//! Logout (US-007: FR-052, FR-054, FR-055, FR-056, FR-057, BR-015, BR-020,
//! BR-026).
//!
//! `authorization` asks to confirm the logout of a session, optionally naming
//! it (`sid`, the `sub` of an `id_token_hint` or a `logout_hint`). The use
//! cases here decide what the confirmation shows, close **only** the session
//! the user confirms and tell `authorization`. The sessions of a browser are
//! proved only by its slot cookies (decision 12): a `sid` is a hint, never a
//! credential, so a session without its cookie in the request cannot be
//! closed (BR-015).
//!
//! Closing is durable before it is announced: the session is closed with its
//! cause and committed, then `authorization` is told (`sid` and cause, FR-052)
//! and only after it answered the row is deleted (FR-051, BR-020). If
//! `authorization` does not answer the user is logged out all the same and the
//! closed row stays, holding only the pending notice, until the maintenance
//! ([`LoginFlow::clean_up_sessions`]) delivers it.

use super::audit_trail::{closing_event, record};
use super::flow::{LoginFlow, RequestError};
use super::password_login::OpenSession;
use super::ports::{PendingRequestId, ResultSinkError};
use crate::authentication::domain::{
	CloseCause, EmailAddress, RequestContext, SessionId, SessionSlot, SlotCookie, Subject,
};

/// What `authorization` says about the session to close (US-007, data table).
/// All of it is optional; the first one present decides, in this order: `sid`,
/// `sub`, `logout_hint` (doubt: the SPEC gives no precedence).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LogoutHints {
	pub sid: Option<SessionId>,
	/// `sub` of the `id_token_hint`.
	pub sub: Option<Subject>,
	/// Doubt: the SPEC does not say what a `logout_hint` is. It is read as an
	/// email address (like `login_hint`, FR-015) and ignored if it is not one.
	pub logout_hint: Option<String>,
}

/// What the logout confirmation shows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LogoutStep {
	/// «¿Cerrar sesión?» for the one session in question (FR-054).
	Confirm(OpenSession),
	/// More than one session and no hint tells which: the user chooses
	/// (FR-055, BR-015).
	Select(Vec<OpenSession>),
	/// The browser has no valid session that matches. Doubt: the SPEC does not
	/// say what the user sees.
	NothingToClose,
}

/// A session was closed by the user.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LoggedOut {
	pub sid: SessionId,
	/// The slot whose cookie the response must clear.
	pub slot: SessionSlot,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LogoutError {
	/// The `sid` is not a valid session this browser proves with a slot
	/// cookie: nothing is closed (BR-015).
	NotASession,
	/// The storage or a dependency failed (FR-089): nothing was closed.
	Unavailable,
}

impl From<RequestError> for LogoutError {
	fn from(_: RequestError) -> Self {
		Self::Unavailable
	}
}

impl LoginFlow {
	/// What `authorization` asked to close with the logout `id`: its hints
	/// replace any the browser could send.
	pub async fn requested_logout(
		&self,
		id: &PendingRequestId,
	) -> Result<LogoutHints, RequestError> {
		match self.bounded(self.pending.find_logout(id)).await {
			Some(Ok(Some(requested))) => Ok(LogoutHints {
				sid: None,
				sub: requested.sub,
				logout_hint: requested.logout_hint,
			}),
			Some(Ok(None)) => Err(RequestError::NotFound),
			Some(Err(_)) | None => Err(RequestError::Unavailable),
		}
	}

	/// Tells `authorization` that the logout `id` proceeded (the session was
	/// closed, or there was none) and answers where the browser goes next.
	pub async fn finish_requested_logout(
		&self,
		id: &PendingRequestId,
	) -> Result<String, RequestError> {
		match self.bounded(self.results.logout_done(id)).await {
			Some(Ok(())) => Ok(self.results.logout_return_location(id)),
			Some(Err(ResultSinkError::RequestGone)) => Err(RequestError::NotFound),
			Some(Err(ResultSinkError::Unavailable)) | None => Err(RequestError::Unavailable),
		}
	}

	/// FR-054, FR-055, BR-015: what the confirmation shows for the sessions the
	/// browser proves with its slot cookies. Writes nothing.
	pub async fn prepare_logout(
		&self,
		cookies: &[SlotCookie],
		hints: &LogoutHints,
	) -> Result<LogoutStep, LogoutError> {
		let views = self
			.sessions
			.valid_sessions_of_cookies(cookies, self.clock.now())
			.await
			.map_err(|_| LogoutError::Unavailable)?;
		let mut sessions = Vec::with_capacity(views.len());
		for view in views {
			let email = self.email_of(&view.sub).await?;
			sessions.push((
				view.sub,
				OpenSession {
					sid: view.sid,
					email,
				},
			));
		}
		let hint_email = hints
			.logout_hint
			.as_deref()
			.and_then(|hint| EmailAddress::parse(hint).ok());
		let mut matching: Vec<OpenSession> = sessions
			.into_iter()
			.filter(
				|(sub, session)| match (&hints.sid, &hints.sub, &hint_email) {
					(Some(sid), _, _) => session.sid == *sid,
					(None, Some(wanted), _) => sub == wanted,
					(None, None, Some(email)) => session.email.as_ref() == Some(email),
					(None, None, None) => true,
				},
			)
			.map(|(_, session)| session)
			.collect();
		Ok(match matching.len() {
			0 => LogoutStep::NothingToClose,
			1 => LogoutStep::Confirm(matching.remove(0)),
			_ => LogoutStep::Select(matching),
		})
	}

	/// FR-056, FR-052, BR-015, BR-020: the user confirmed the logout of `sid`.
	/// Only that session is closed, with cause `logout`, and only if the
	/// browser proves it with the cookie of its slot. Then `authorization` is
	/// told and the row is deleted.
	pub async fn confirm_logout(
		&self,
		cookies: &[SlotCookie],
		sid: &SessionId,
	) -> Result<LoggedOut, LogoutError> {
		self.confirm_logout_with_context(cookies, sid, &RequestContext::none())
			.await
	}

	/// Like [`LoginFlow::confirm_logout`] with the IP and user agent of the
	/// request, which go to the audit event of the closing (FR-086).
	pub async fn confirm_logout_with_context(
		&self,
		cookies: &[SlotCookie],
		sid: &SessionId,
		context: &RequestContext,
	) -> Result<LoggedOut, LogoutError> {
		let now = self.clock.now();
		let valid = self
			.sessions
			.valid_sessions_of_cookies(cookies, now)
			.await
			.map_err(|_| LogoutError::Unavailable)?;
		let view = valid
			.into_iter()
			.find(|view| view.sid == *sid)
			.ok_or(LogoutError::NotASession)?;
		let unavailable = |_| LogoutError::Unavailable;
		let mut tx = self.unit_of_work.begin().await.map_err(unavailable)?;
		tx.sessions()
			.lock_browser(&view.browser)
			.await
			.map_err(unavailable)?;
		let found = tx.sessions().find_by_id(sid).await.map_err(unavailable)?;
		// The cookie is the credential: a session closed, re-authenticated
		// (rotated cookie) or gone since the read is not the one presented.
		let mut session = found
			.filter(|session| cookies.iter().any(|cookie| cookie.opens(session)))
			.ok_or(LogoutError::NotASession)?;
		session
			.close(CloseCause::Logout, now)
			.map_err(|_| LogoutError::NotASession)?;
		tx.sessions().save(&session).await.map_err(unavailable)?;
		// FR-085, FR-106: the closing and its audit commit together.
		record(
			tx.as_mut(),
			closing_event(&session, CloseCause::Logout, context, now),
		)
		.await
		.map_err(unavailable)?;
		tx.commit().await.map_err(unavailable)?;
		// The session is closed for good. If the notice or the deletion fails,
		// the closed row waits for the maintenance.
		self.announce_and_remove(session.sid(), CloseCause::Logout)
			.await;
		Ok(LoggedOut {
			sid: session.sid().clone(),
			slot: session.slot(),
		})
	}
}
