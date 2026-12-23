//! Creates or re-authenticates the session of an account in a browser after a
//! complete authentication (FR-046, FR-047, FR-050, FR-073, FR-074, BR-007,
//! BR-025; decisions 9 to 11 of the feature document). Shared by every flow
//! that completes an authentication (password now, second factor later).
//!
//! Each session lives in its own slot of the browser (`0..=4`, decision 12):
//! a new session takes the first free slot, a re-authentication keeps its slot
//! and only rotates the cookie value.
//!
//! A slot is taken, and counts toward the limit of 5, also when the request
//! **presents** the cookie of a valid session in it, even if the browser cookie
//! is missing or new (decision 17). Such a session is never overwritten. If it
//! is of the same account it is re-authenticated in place (FR-047); otherwise
//! it counts as one of the 5.
//!
//! When the service **assigns** the browser identifier, the valid sessions the
//! request presents move to it (FR-110, [`reattach_presented`]). A request that
//! keeps its browser cookie moves nothing. A session whose account or slot is
//! already held in the new browser stays where it was (no rule in the SPEC): it
//! is still presented, so it keeps counting (decision 17).

use super::audit_trail::{closing_event, login_event, record};
use super::ports::{SessionView, Transaction};
use crate::authentication::domain::{
	Acr, BrowserIdHash, CloseCause, KnownBrowser, NewSession, Reauthentication, RequestContext,
	Session, SessionCookie, SessionId, SessionPolicy, SessionSlot, SlotCookie, Subject,
};
use crate::shared_kernel::{DomainError, Timestamp};

/// The session cookies a request presents and the browsers (hashes) of the
/// sessions they open according to the committed state. The browsers only tell
/// which advisory locks to take first, in a fixed order; what a cookie really
/// opens is read again inside the transaction.
#[derive(Debug, Clone, Default)]
pub struct Presented {
	cookies: Vec<SlotCookie>,
	browsers: Vec<BrowserIdHash>,
}

impl Presented {
	/// A request that presents no session cookie.
	pub fn none() -> Self {
		Self::default()
	}

	pub fn new(cookies: Vec<SlotCookie>, browsers: Vec<BrowserIdHash>) -> Self {
		Self { cookies, browsers }
	}

	/// Did any cookie open a session according to the committed state?
	pub(super) fn opens_any(&self) -> bool {
		!self.browsers.is_empty()
	}
}

/// What to open.
#[derive(Debug, Clone)]
pub struct IssueSession {
	pub sub: Subject,
	pub acr: Acr,
	pub remember: bool,
	pub browser: BrowserIdHash,
	/// The request came without that browser identifier: the service assigns it
	/// now, so the presented sessions move to it (FR-110).
	pub browser_assigned: bool,
	/// The slot cookies of the request (decision 17).
	pub presented: Presented,
	pub context: RequestContext,
	/// The session the user chose to close to free a slot (FR-050).
	pub close_session: Option<SessionId>,
	/// The `client_id` of the pending request, for the audit event (FR-086).
	pub client_id: Option<String>,
}

#[derive(Debug)]
pub enum Issued {
	/// The session is saved in the transaction (the caller commits), together
	/// with its audit events: `login_succeeded` and one `session_closed` for
	/// every session closed to make room (FR-085, FR-106).
	Ready {
		session: Session,
		/// New cookie value for the browser; it rotates on every
		/// authentication (FR-047).
		cookie: SessionCookie,
		/// The browser was not known for the account before this
		/// authentication (FR-073).
		new_browser: bool,
	},
	/// The browser already has 5 valid sessions of other accounts (BR-007,
	/// FR-050); the user must close one. Nothing was written.
	LimitReached(Vec<SessionView>),
}

fn inconsistent() -> DomainError {
	DomainError::unavailable("the stored session is inconsistent")
}

/// Takes the browser locks in a fixed order (the request's browser and the
/// browsers of the presented sessions, sorted by hash) so two requests that
/// present each other's cookies cannot deadlock.
async fn lock_browsers(
	tx: &mut dyn Transaction,
	browser: &BrowserIdHash,
	presented: &Presented,
) -> Result<Vec<BrowserIdHash>, DomainError> {
	let mut locked: Vec<BrowserIdHash> = Vec::new();
	for candidate in std::iter::once(browser).chain(presented.browsers.iter()) {
		if !locked.iter().any(|known| known.matches(candidate)) {
			locked.push(candidate.clone());
		}
	}
	locked.sort_by(|a, b| a.as_str().cmp(b.as_str()));
	for each in &locked {
		tx.sessions().lock_browser(each).await?;
	}
	Ok(locked)
}

/// The open sessions the presented cookies open, in any browser, in slot order.
/// A cookie opens a session only with its own slot and hash. They may include
/// expired ones: the caller decides. Browsers not locked yet are locked here.
async fn presented_sessions(
	tx: &mut dyn Transaction,
	presented: &Presented,
	locked: &mut Vec<BrowserIdHash>,
) -> Result<Vec<Session>, DomainError> {
	let mut found: Vec<Session> = Vec::new();
	for cookie in &presented.cookies {
		let Some(session) = tx.sessions().find_by_cookie(&cookie.hash).await? else {
			continue;
		};
		if session.closed().is_some()
			|| !cookie.opens(&session)
			|| found.iter().any(|known| known.sid() == session.sid())
		{
			continue;
		}
		if !locked.iter().any(|known| known.matches(session.browser())) {
			tx.sessions().lock_browser(session.browser()).await?;
			locked.push(session.browser().clone());
		}
		found.push(session);
	}
	found.sort_by_key(Session::slot);
	Ok(found)
}

/// The sessions of the browser plus the presented ones, without repeating any.
fn merged(open: &[Session], presented: &[Session]) -> Vec<Session> {
	let mut all: Vec<Session> = open.to_vec();
	for session in presented {
		if !all.iter().any(|known| known.sid() == session.sid()) {
			all.push(session.clone());
		}
	}
	all
}

/// Moves the presented sessions to `browser`. Newest authentication first: of
/// two sessions of one account only that one can move (one per account and
/// browser, FR-047). The browser locks are already held. The slots of the
/// presented sessions are distinct (one cookie per slot), so the limit of 5
/// holds.
async fn move_to_browser(
	tx: &mut dyn Transaction,
	browser: &BrowserIdHash,
	mut shown: Vec<Session>,
	now: Timestamp,
) -> Result<(), DomainError> {
	let mut held = tx.sessions().open_of_browser(browser).await?;
	shown.retain(|session| session.is_valid_at(now) && !session.browser().matches(browser));
	shown.sort_by_key(|session| (std::cmp::Reverse(session.auth_time()), session.slot()));
	for mut session in shown {
		let taken = held
			.iter()
			.any(|other| other.sub() == session.sub() || other.slot() == session.slot());
		if taken {
			continue;
		}
		session
			.reassign_browser(browser.clone(), now)
			.map_err(|_| inconsistent())?;
		tx.sessions().save(&session).await?;
		held.push(session);
	}
	Ok(())
}

/// FR-110: the service assigned `browser` to the request, so the valid sessions
/// its cookies prove are associated with it. Runs inside the caller's
/// transaction and takes the browser locks first.
pub async fn reattach_presented(
	tx: &mut dyn Transaction,
	browser: &BrowserIdHash,
	presented: &Presented,
	now: Timestamp,
) -> Result<(), DomainError> {
	let mut locked = lock_browsers(tx, browser, presented).await?;
	let shown = presented_sessions(tx, presented, &mut locked).await?;
	move_to_browser(tx, browser, shown, now).await
}

/// Runs inside the caller's transaction. It takes the browser lock first.
pub async fn issue_session(
	tx: &mut dyn Transaction,
	request: IssueSession,
	now: Timestamp,
) -> Result<Issued, DomainError> {
	let IssueSession {
		sub,
		acr,
		remember,
		browser,
		browser_assigned,
		presented,
		context,
		close_session,
		client_id,
	} = request;
	if browser_assigned {
		reattach_presented(tx, &browser, &presented, now).await?;
	}
	let mut locked = lock_browsers(tx, &browser, &presented).await?;
	let open = tx.sessions().open_of_browser(&browser).await?;
	let shown = presented_sessions(tx, &presented, &mut locked).await?;
	let all = merged(&open, &shown);
	let cookie = SessionCookie::generate()
		.map_err(|_| DomainError::unavailable("no randomness for the session cookie"))?;
	// The account's session of this browser; else one the request presents
	// from a browser id it lost (never a second session of the account).
	let existing = open
		.iter()
		.chain(shown.iter())
		.find(|session| *session.sub() == sub && session.is_valid_at(now))
		.cloned();

	let session = match existing {
		// FR-047: same account, same browser: keep the `sid`, the slot and the
		// creation instant, update the authentication, rotate the cookie.
		Some(mut session) => {
			session
				.reauthenticate(
					Reauthentication {
						cookie_hash: cookie.hash(),
						acr,
						remember,
						context: context.clone(),
					},
					now,
				)
				.map_err(|_| inconsistent())?;
			tx.sessions().save(&session).await?;
			session
		}
		_ => {
			// An open session that already passed its limit does not count: it
			// is closed as expired so its slot is free again (FR-053).
			for stale in open.iter().filter(|session| !session.is_valid_at(now)) {
				let mut expired = stale.clone();
				expired.expire(now).map_err(|_| inconsistent())?;
				tx.sessions().save(&expired).await?;
				record(
					tx,
					closing_event(&expired, CloseCause::Expiration, &context, now),
				)
				.await?;
			}
			let valid: Vec<&Session> = all
				.iter()
				.filter(|session| *session.sub() != sub && session.is_valid_at(now))
				.collect();
			let mut taken: Vec<SessionSlot> = valid.iter().map(|session| session.slot()).collect();
			if !SessionPolicy::has_room_for_another(valid.len()) {
				let chosen = close_session
					.as_ref()
					.and_then(|sid| valid.iter().find(|session| session.sid() == sid));
				let Some(chosen) = chosen else {
					return Ok(Issued::LimitReached(
						valid.into_iter().map(SessionView::of).collect(),
					));
				};
				// Decision 11: freeing a slot closes with cause `logout`; the
				// slot becomes reusable right away.
				let mut closing = Session::clone(chosen);
				closing
					.close(CloseCause::Logout, now)
					.map_err(|_| inconsistent())?;
				tx.sessions().save(&closing).await?;
				record(
					tx,
					closing_event(&closing, CloseCause::Logout, &context, now),
				)
				.await?;
				taken.retain(|slot| *slot != closing.slot());
			}
			let slot = SessionSlot::first_free(taken).ok_or_else(inconsistent)?;
			let session = Session::create(
				NewSession {
					sid: SessionId::generate()
						.map_err(|_| DomainError::unavailable("no randomness for the sid"))?,
					cookie_hash: cookie.hash(),
					sub: sub.clone(),
					acr,
					browser: browser.clone(),
					slot,
					remember,
					context: context.clone(),
				},
				now,
			);
			tx.sessions().save(&session).await?;
			session
		}
	};
	record(
		tx,
		login_event(&session, client_id.as_deref(), &context, now),
	)
	.await?;

	// FR-073, FR-074: the browser is known 90 days from this authentication.
	let known = tx.known_browsers().find(&sub, &browser).await?;
	let new_browser = known.as_ref().is_none_or(|known| !known.is_known_at(now));
	let known = match known {
		Some(mut known) => {
			known.renew(now);
			known
		}
		None => KnownBrowser::authenticated(sub, browser, now),
	};
	tx.known_browsers().save(&known).await?;

	Ok(Issued::Ready {
		session,
		cookie,
		new_browser,
	})
}

/// Would a session of `sub` fit in the browser (BR-007, FR-050)? Read-only:
/// nothing is closed or written. `None` means it fits (a re-authentication of
/// an existing valid session, a free slot or a session the user chose to
/// close); otherwise the valid sessions the user must choose from. Runs inside
/// the caller's transaction and takes the browser locks first. The sessions
/// the request presents count as the browser's (decision 17).
pub async fn check_capacity(
	tx: &mut dyn Transaction,
	sub: &Subject,
	browser: &BrowserIdHash,
	presented: &Presented,
	close_session: Option<&SessionId>,
	now: Timestamp,
) -> Result<Option<Vec<SessionView>>, DomainError> {
	let mut locked = lock_browsers(tx, browser, presented).await?;
	let open = tx.sessions().open_of_browser(browser).await?;
	let shown = presented_sessions(tx, presented, &mut locked).await?;
	let all = merged(&open, &shown);
	if all
		.iter()
		.any(|session| session.sub() == sub && session.is_valid_at(now))
	{
		return Ok(None);
	}
	let valid: Vec<&Session> = all
		.iter()
		.filter(|session| session.sub() != sub && session.is_valid_at(now))
		.collect();
	if SessionPolicy::has_room_for_another(valid.len()) {
		return Ok(None);
	}
	let chosen = close_session.is_some_and(|sid| valid.iter().any(|session| session.sid() == sid));
	if chosen {
		return Ok(None);
	}
	Ok(Some(valid.into_iter().map(SessionView::of).collect()))
}
