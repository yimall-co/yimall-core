//! Contract of the storage ports of `authentication` (`UnitOfWork`, session and
//! known-browser repositories, `SessionQueries`). Every function only knows
//! the ports: the same scenarios run against memory and PostgreSQL.

use identity_provider::authentication::domain::{
	Acr, AttemptKey, BROWSER_ACCOUNT_CONFLICT, BROWSER_SLOT_CONFLICT, BrowserId, BrowserIdHash,
	COOKIE_CONFLICT, CloseCause, CodeHash, CodePurpose, EmailCode, IdentifierHash,
	KNOWN_BROWSER_SECS, KnownBrowser, MAX_SESSIONS_PER_BROWSER, NewPendingLogin, NewRecovery,
	NewSession, PENDING_LOGIN_SECS, PasswordRecovery, PendingLogin, PendingLoginHandle,
	PendingStep, RECOVERY_SECS, Reauthentication, RecoveryHandle, RecoveryStage, RequestContext,
	Session, SessionCookie, SessionId, SessionPolicy, SessionSlot, SlotCookie, SourceIp, Subject,
};
use identity_provider::shared_kernel::{DomainError, Timestamp};

use super::backends::Stores;

/// 2026-12-14T10:00:00Z.
const T0: i64 = 1_797_242_400;
const MIN: i64 = 60;
const DAY: i64 = 86_400;

pub fn at(offset: i64) -> Timestamp {
	Timestamp::from_epoch_secs(T0 + offset)
}

pub fn sub(n: u8) -> Subject {
	Subject::restore(&format!("7d4f0c1e-3b52-4a0e-9a53-0c4b1f5f2a{n:02x}")).expect("valid sub")
}

pub fn browser() -> BrowserIdHash {
	BrowserId::generate().expect("randomness").hash()
}

pub fn context() -> RequestContext {
	RequestContext::none()
		.with_ip(SourceIp::new("203.0.113.7".parse().expect("ip")))
		.with_user_agent("Mozilla/5.0 (X11; Linux)")
}

pub fn slot(n: u8) -> SessionSlot {
	SessionSlot::new(n).expect("slot in range")
}

/// A session in the slot derived from the account number (`n % 5`), so the
/// sessions of different accounts of one browser do not share a slot.
pub fn session(sub: Subject, browser: &BrowserIdHash, remember: bool, created: i64) -> Session {
	let n = u8::from_str_radix(&sub.as_str()[34..], 16).expect("test subs end in a hex byte");
	session_in(sub, browser, slot(n % 5), remember, created)
}

pub fn session_in(
	sub: Subject,
	browser: &BrowserIdHash,
	slot: SessionSlot,
	remember: bool,
	created: i64,
) -> Session {
	Session::create(
		NewSession {
			sid: SessionId::generate().expect("randomness"),
			cookie_hash: SessionCookie::generate().expect("randomness").hash(),
			sub,
			acr: Acr::Pwd,
			browser: browser.clone(),
			slot,
			remember,
			context: context(),
		},
		at(created),
	)
}

async fn save(stores: &Stores, session: &Session) {
	let mut tx = stores.uow.begin().await.expect("begin");
	tx.sessions().save(session).await.expect("save");
	tx.commit().await.expect("commit");
}

async fn load(stores: &Stores, sid: &SessionId) -> Option<Session> {
	let mut tx = stores.uow.begin().await.expect("begin");
	tx.sessions().find_by_id(sid).await.expect("find")
}

pub async fn a_session_survives_a_round_trip_with_every_field(stores: Stores) {
	let browser = browser();
	let mut stored = session(sub(1), &browser, true, 0);
	stored.touch(at(5 * MIN)).unwrap();
	save(&stores, &stored).await;

	let back = load(&stores, stored.sid()).await.expect("stored");
	assert_eq!(back.sid(), stored.sid());
	assert_eq!(back.cookie_hash(), stored.cookie_hash());
	assert_eq!(back.sub(), stored.sub());
	assert_eq!(back.acr(), Acr::Pwd);
	assert_eq!(back.browser(), &browser);
	assert_eq!(back.slot(), stored.slot());
	assert!(back.remember());
	assert_eq!(back.auth_time(), at(0));
	assert_eq!(back.created_at(), at(0));
	assert_eq!(back.last_seen_at(), at(5 * MIN));
	assert_eq!(back.expires_at(), stored.expires_at());
	assert_eq!(back.context(), stored.context());
	assert!(back.closed().is_none());

	// found by the cookie hash too
	let mut tx = stores.uow.begin().await.unwrap();
	let by_cookie = tx
		.sessions()
		.find_by_cookie(stored.cookie_hash())
		.await
		.unwrap()
		.expect("by cookie");
	assert_eq!(by_cookie.sid(), stored.sid());
	let unknown = SessionCookie::generate().unwrap().hash();
	assert!(
		tx.sessions()
			.find_by_cookie(&unknown)
			.await
			.unwrap()
			.is_none()
	);
	let other_sid = SessionId::generate().unwrap();
	assert!(
		tx.sessions()
			.find_by_id(&other_sid)
			.await
			.unwrap()
			.is_none()
	);
}

// FR-092: a stepped-up session is stored with `mfa`, the rotated cookie and
// everything else unchanged; the old cookie finds nothing, also in the queries
pub async fn a_step_up_is_stored_with_the_new_cookie_and_keeps_auth_time(stores: Stores) {
	let browser = browser();
	let mut stored = session(sub(1), &browser, true, 0);
	save(&stores, &stored).await;
	let old = SlotCookie::new(stored.slot(), stored.cookie_hash().clone());
	let fresh = SessionCookie::generate().unwrap().hash();
	stored.step_up(fresh.clone(), at(5 * MIN)).unwrap();
	save(&stores, &stored).await;

	let back = load(&stores, stored.sid()).await.expect("stored");
	assert_eq!(back.acr(), Acr::Mfa);
	assert_eq!(back.acr().amr_values(), ["pwd", "otp", "mfa"]);
	assert_eq!(back.auth_time(), at(0));
	assert_eq!(back.created_at(), at(0));
	assert_eq!(back.last_seen_at(), at(5 * MIN));
	assert_eq!(back.slot(), stored.slot());
	assert!(back.remember());
	assert_eq!(back.cookie_hash(), &fresh);
	let mut tx = stores.uow.begin().await.unwrap();
	assert!(
		tx.sessions()
			.find_by_cookie(&old.hash)
			.await
			.unwrap()
			.is_none()
	);
	assert!(
		tx.sessions()
			.find_by_cookie(&fresh)
			.await
			.unwrap()
			.is_some()
	);
	drop(tx);
	let fresh = SlotCookie::new(stored.slot(), fresh);
	assert!(
		stores
			.queries
			.valid_sessions_of_cookies(&[old], at(6 * MIN))
			.await
			.unwrap()
			.is_empty()
	);
	let seen = stores
		.queries
		.valid_sessions_of_cookies(&[fresh], at(6 * MIN))
		.await
		.unwrap();
	assert_eq!(seen.len(), 1);
	assert_eq!((seen[0].acr, seen[0].auth_time), (Acr::Mfa, at(0)));
}

pub async fn a_session_without_ip_or_user_agent_and_a_closed_one_round_trip(stores: Stores) {
	let browser = browser();
	let mut stored = Session::create(
		NewSession {
			sid: SessionId::generate().unwrap(),
			cookie_hash: SessionCookie::generate().unwrap().hash(),
			sub: sub(2),
			acr: Acr::Mfa,
			browser: browser.clone(),
			slot: slot(4),
			remember: false,
			context: RequestContext::none(),
		},
		at(0),
	);
	assert_eq!(stored.slot(), slot(4));
	stored.close(CloseCause::PasswordRecovery, at(MIN)).unwrap();
	save(&stores, &stored).await;
	let back = load(&stores, stored.sid()).await.expect("stored");
	assert_eq!(back.slot(), slot(4));
	assert_eq!(back.acr(), Acr::Mfa);
	assert_eq!(back.acr().amr_values(), ["pwd", "otp", "mfa"]);
	assert!(back.context().ip().is_none() && back.context().user_agent().is_none());
	assert_eq!(back.closed(), Some((at(MIN), CloseCause::PasswordRecovery)));
}

pub async fn every_close_cause_round_trips(stores: Stores) {
	let browser = browser();
	for (n, cause) in CloseCause::ALL.into_iter().enumerate() {
		let mut stored = session(sub(10 + n as u8), &browser, false, 0);
		stored.close(cause, at(MIN)).unwrap();
		save(&stores, &stored).await;
		let back = load(&stores, stored.sid()).await.expect("stored");
		assert_eq!(back.closed(), Some((at(MIN), cause)), "{cause:?}");
	}
}

// FR-047, BR-025: the same sid, a rotated cookie
pub async fn reauthenticating_updates_the_session_in_place_and_rotates_the_cookie(stores: Stores) {
	let browser = browser();
	let mut stored = session(sub(1), &browser, false, 0);
	let (old_cookie, old_slot) = (stored.cookie_hash().clone(), stored.slot());
	save(&stores, &stored).await;

	let mut tx = stores.uow.begin().await.unwrap();
	let mut again = tx
		.sessions()
		.find_by_id(stored.sid())
		.await
		.unwrap()
		.expect("stored");
	let new_cookie = SessionCookie::generate().unwrap().hash();
	again
		.reauthenticate(
			Reauthentication {
				cookie_hash: new_cookie.clone(),
				acr: Acr::Mfa,
				remember: true,
				context: RequestContext::none().with_user_agent("curl/8"),
			},
			at(20 * MIN),
		)
		.unwrap();
	tx.sessions().save(&again).await.unwrap();
	tx.commit().await.unwrap();

	stored = load(&stores, stored.sid()).await.expect("same sid");
	assert_eq!(stored.cookie_hash(), &new_cookie);
	assert_eq!(stored.slot(), old_slot, "decision 10: the slot is kept");
	assert_eq!(stored.auth_time(), at(20 * MIN));
	assert_eq!(stored.created_at(), at(0));
	assert_eq!(stored.acr(), Acr::Mfa);
	assert!(stored.remember());
	assert_eq!(stored.context().user_agent().unwrap().as_str(), "curl/8");
	assert!(stored.context().ip().is_none());
	// the old cookie no longer finds anything
	let mut tx = stores.uow.begin().await.unwrap();
	assert!(
		tx.sessions()
			.find_by_cookie(&old_cookie)
			.await
			.unwrap()
			.is_none()
	);
	let count = tx.sessions().open_of_browser(&browser).await.unwrap().len();
	assert_eq!(count, 1, "no second session was created");
}

// FR-110: the browser of a stored session can be replaced; the uniqueness
// rules apply to the new one
pub async fn a_session_moved_to_another_browser_is_stored_under_it(stores: Stores) {
	let (old, new) = (browser(), browser());
	let mut moved = session(sub(1), &old, false, 0);
	save(&stores, &moved).await;
	moved.reassign_browser(new.clone(), at(MIN)).unwrap();
	save(&stores, &moved).await;

	let back = load(&stores, moved.sid()).await.unwrap();
	assert_eq!(back.browser(), &new);
	let mut tx = stores.uow.begin().await.unwrap();
	assert!(
		tx.sessions()
			.open_of_browser(&old)
			.await
			.unwrap()
			.is_empty()
	);
	assert_eq!(tx.sessions().open_of_browser(&new).await.unwrap().len(), 1);
	drop(tx);

	let mut clash = session_in(sub(2), &old, moved.slot(), false, 0);
	save(&stores, &clash).await;
	clash.reassign_browser(new.clone(), at(MIN)).unwrap();
	let mut tx = stores.uow.begin().await.unwrap();
	assert_eq!(
		tx.sessions().save(&clash).await,
		Err(DomainError::conflict(BROWSER_SLOT_CONFLICT))
	);
}

pub async fn the_cookie_hash_is_unique(stores: Stores) {
	let browser = browser();
	let first = session(sub(1), &browser, false, 0);
	save(&stores, &first).await;
	let clash = Session::restore(identity_provider::authentication::domain::RestoredSession {
		sid: SessionId::generate().unwrap(),
		cookie_hash: first.cookie_hash().clone(),
		sub: sub(2),
		auth_time: at(0),
		acr: Acr::Pwd,
		browser: browser.clone(),
		// another slot, so only the cookie clashes
		slot: slot(3),
		remember: false,
		created_at: at(0),
		last_seen_at: at(0),
		context: RequestContext::none(),
		closed: None,
	})
	.unwrap();
	let mut tx = stores.uow.begin().await.unwrap();
	assert_eq!(
		tx.sessions().save(&clash).await,
		Err(DomainError::conflict(COOKIE_CONFLICT))
	);
}

// FR-047: one open session per account and browser; a closed one frees the slot
pub async fn one_open_session_per_account_and_browser(stores: Stores) {
	let browser = browser();
	let mut first = session(sub(1), &browser, false, 0);
	save(&stores, &first).await;

	// a free slot, so only the account clashes
	let duplicate = session_in(sub(1), &browser, slot(4), false, 1);
	let mut tx = stores.uow.begin().await.unwrap();
	assert_eq!(
		tx.sessions().save(&duplicate).await,
		Err(DomainError::conflict(BROWSER_ACCOUNT_CONFLICT))
	);
	drop(tx);

	// another account in the same browser, and the same account elsewhere, are fine
	save(&stores, &session(sub(2), &browser, false, 2)).await;
	save(&stores, &session(sub(1), &self::browser(), false, 3)).await;

	// closing the first frees the account for a new open session
	first.close(CloseCause::Logout, at(MIN)).unwrap();
	save(&stores, &first).await;
	save(&stores, &duplicate).await;
}

// BR-007, decision 12: one open session per slot of a browser; a closed one
// frees its slot and the slot is not shared across browsers
pub async fn one_open_session_per_slot_of_a_browser(stores: Stores) {
	let browser = browser();
	let mut first = session_in(sub(1), &browser, slot(2), false, 0);
	save(&stores, &first).await;

	// another account in the same slot of the same browser is refused
	let clash = session_in(sub(4), &browser, slot(2), false, 1);
	let mut tx = stores.uow.begin().await.unwrap();
	assert_eq!(
		tx.sessions().save(&clash).await,
		Err(DomainError::conflict(BROWSER_SLOT_CONFLICT))
	);
	drop(tx);

	// another slot of the browser, and the same slot of another browser, are fine
	save(&stores, &session_in(sub(2), &browser, slot(0), false, 2)).await;
	save(
		&stores,
		&session_in(sub(3), &self::browser(), slot(2), false, 3),
	)
	.await;

	// saving the same session again (same slot) is not a clash
	save(&stores, &first).await;

	// closing frees the slot for the account that was refused
	first.close(CloseCause::Logout, at(MIN)).unwrap();
	save(&stores, &first).await;
	save(&stores, &clash).await;
	let mut tx = stores.uow.begin().await.unwrap();
	let open = tx.sessions().open_of_browser(&browser).await.unwrap();
	let slots: Vec<_> = open.iter().map(|s| s.slot()).collect();
	assert_eq!(slots.len(), 2);
	assert!(slots.contains(&slot(0)) && slots.contains(&slot(2)));
}

pub async fn open_sessions_are_listed_by_browser_and_by_account_oldest_first(stores: Stores) {
	let browser_a = browser();
	let browser_b = browser();
	let newest = session(sub(1), &browser_a, false, 30);
	let oldest = session(sub(2), &browser_a, false, 10);
	let middle = session(sub(3), &browser_a, false, 20);
	let mut closed = session(sub(4), &browser_a, false, 5);
	closed.close(CloseCause::Logout, at(6)).unwrap();
	let elsewhere = session(sub(1), &browser_b, false, 1);
	for s in [&newest, &oldest, &middle, &closed, &elsewhere] {
		save(&stores, s).await;
	}
	let mut tx = stores.uow.begin().await.unwrap();
	let listed = tx.sessions().open_of_browser(&browser_a).await.unwrap();
	let sids: Vec<_> = listed.iter().map(|s| s.sid().clone()).collect();
	assert_eq!(
		sids,
		[
			oldest.sid().clone(),
			middle.sid().clone(),
			newest.sid().clone()
		]
	);
	let of_account = tx.sessions().open_of_subject(&sub(1)).await.unwrap();
	let sids: Vec<_> = of_account.iter().map(|s| s.sid().clone()).collect();
	assert_eq!(sids, [elsewhere.sid().clone(), newest.sid().clone()]);
	assert!(
		tx.sessions()
			.open_of_subject(&sub(9))
			.await
			.unwrap()
			.is_empty()
	);
}

// FR-051, BR-020
pub async fn deleting_a_session_removes_its_data_and_reports_whether_it_existed(stores: Stores) {
	let stored = session(sub(1), &browser(), false, 0);
	save(&stores, &stored).await;
	let mut tx = stores.uow.begin().await.unwrap();
	assert!(tx.sessions().delete(stored.sid()).await.unwrap());
	assert!(!tx.sessions().delete(stored.sid()).await.unwrap());
	tx.commit().await.unwrap();
	assert!(load(&stores, stored.sid()).await.is_none());
	// deleting also frees its cookie hash and its slot
	save(&stores, &stored).await;
}

// FR-051, FR-053, BR-020: what is pending removal is the closed (until its
// notice is delivered) and the open past its limit; never a valid session
pub async fn pending_removal_lists_closed_and_expired_sessions_and_never_valid_ones(
	stores: Stores,
) {
	let browser = browser();
	let standard = session(sub(1), &browser, false, 0);
	let remembered = session(sub(2), &browser, true, 0);
	let mut closed_just_now = session(sub(3), &browser, false, 0);
	closed_just_now.close(CloseCause::Logout, at(MIN)).unwrap();
	for s in [&standard, &remembered, &closed_just_now] {
		save(&stores, s).await;
	}
	let limit = standard.expires_at().epoch_secs() - T0;
	assert_eq!(limit, 30 * MIN);

	let sids =
		|due: &[Session]| -> Vec<SessionId> { due.iter().map(|s| s.sid().clone()).collect() };
	let mut tx = stores.uow.begin().await.unwrap();
	// exactly at the limit the standard session is still valid: only the closed
	// one is pending
	let due = tx.sessions().pending_removal(at(limit), 10).await.unwrap();
	assert_eq!(sids(&due), [closed_just_now.sid().clone()]);
	assert_eq!(due[0].closed(), Some((at(MIN), CloseCause::Logout)));
	// one second later the standard one is due too, the remembered one is not
	let due = tx
		.sessions()
		.pending_removal(at(limit + 1), 10)
		.await
		.unwrap();
	let mut found = sids(&due);
	found.sort_by(|a, b| a.as_str().cmp(b.as_str()));
	let mut expected = vec![standard.sid().clone(), closed_just_now.sid().clone()];
	expected.sort_by(|a, b| a.as_str().cmp(b.as_str()));
	assert_eq!(found, expected);
	assert!(
		due.iter().any(|s| s.closed().is_none()),
		"the open expired one"
	);
	// a remembered session is valid for 7 idle days
	let due = tx
		.sessions()
		.pending_removal(at(7 * DAY), 10)
		.await
		.unwrap();
	assert!(!sids(&due).contains(remembered.sid()));
	let due = tx
		.sessions()
		.pending_removal(at(7 * DAY + 1), 10)
		.await
		.unwrap();
	assert!(sids(&due).contains(remembered.sid()));
	// listing deletes nothing
	assert!(
		tx.sessions()
			.find_by_id(standard.sid())
			.await
			.unwrap()
			.is_some()
	);
}

// FR-051: the oldest first and no more than asked; deleting ends the pending
pub async fn pending_removal_is_oldest_first_bounded_and_ends_with_the_delete(stores: Stores) {
	let browser = browser();
	let mut first = session(sub(1), &browser, false, 0);
	let mut second = session(sub(2), &browser, false, 10);
	let mut third = session(sub(3), &browser, false, 20);
	for s in [&mut first, &mut second, &mut third] {
		s.close(CloseCause::Logout, at(MIN)).unwrap();
		save(&stores, s).await;
	}
	let mut tx = stores.uow.begin().await.unwrap();
	let due = tx.sessions().pending_removal(at(MIN), 2).await.unwrap();
	assert_eq!(due.len(), 2);
	assert_eq!(due[0].sid(), first.sid());
	assert_eq!(due[1].sid(), second.sid());
	assert!(tx.sessions().delete(first.sid()).await.unwrap());
	let due = tx.sessions().pending_removal(at(MIN), 2).await.unwrap();
	assert_eq!(due[0].sid(), second.sid());
	assert_eq!(due[1].sid(), third.sid());
	assert!(
		tx.sessions()
			.pending_removal(at(MIN), 0)
			.await
			.unwrap()
			.is_empty()
	);
	tx.commit().await.unwrap();
}

// FR-073, FR-074, section 12
pub async fn known_browsers_round_trip_renew_and_purge(stores: Stores) {
	let browser = browser();
	let mut known = KnownBrowser::authenticated(sub(1), browser.clone(), at(0));
	let mut tx = stores.uow.begin().await.unwrap();
	assert!(
		tx.known_browsers()
			.find(&sub(1), &browser)
			.await
			.unwrap()
			.is_none()
	);
	tx.known_browsers().save(&known).await.unwrap();
	tx.commit().await.unwrap();

	let mut tx = stores.uow.begin().await.unwrap();
	let back = tx
		.known_browsers()
		.find(&sub(1), &browser)
		.await
		.unwrap()
		.expect("stored");
	assert_eq!(back, known);
	assert!(
		tx.known_browsers()
			.find(&sub(2), &browser)
			.await
			.unwrap()
			.is_none()
	);
	known.renew(at(DAY));
	tx.known_browsers().save(&known).await.unwrap();
	tx.commit().await.unwrap();

	let mut tx = stores.uow.begin().await.unwrap();
	let renewed = tx
		.known_browsers()
		.find(&sub(1), &browser)
		.await
		.unwrap()
		.unwrap();
	assert_eq!(renewed.last_authenticated_at(), at(DAY));
	let other = KnownBrowser::authenticated(sub(2), browser.clone(), at(0));
	tx.known_browsers().save(&other).await.unwrap();
	// the limit instant is kept; one second later the older one is purged
	let limit = KNOWN_BROWSER_SECS;
	assert_eq!(
		tx.known_browsers()
			.purge_expired(at(limit), 100)
			.await
			.unwrap(),
		0
	);
	assert_eq!(
		tx.known_browsers()
			.purge_expired(at(limit + 1), 100)
			.await
			.unwrap(),
		1
	);
	assert!(
		tx.known_browsers()
			.find(&sub(2), &browser)
			.await
			.unwrap()
			.is_none()
	);
	assert!(
		tx.known_browsers()
			.find(&sub(1), &browser)
			.await
			.unwrap()
			.is_some()
	);
}

pub async fn dropped_writes_are_discarded(stores: Stores) {
	let browser = browser();
	let kept = session(sub(1), &browser, false, 0);
	let mut tx = stores.uow.begin().await.unwrap();
	tx.sessions().save(&kept).await.unwrap();
	tx.known_browsers()
		.save(&KnownBrowser::authenticated(sub(1), browser.clone(), at(0)))
		.await
		.unwrap();
	drop(tx);
	assert!(load(&stores, kept.sid()).await.is_none());
	assert!(
		!stores
			.queries
			.is_known_browser(&sub(1), &browser, at(0))
			.await
			.unwrap()
	);
	// and the next transaction still works
	save(&stores, &kept).await;
	assert!(load(&stores, kept.sid()).await.is_some());
}

pub async fn a_dropped_transaction_is_discarded_and_releases_its_resources(stores: Stores) {
	let browser = browser();
	let stored = session(sub(1), &browser, false, 0);
	save(&stores, &stored).await;
	for _ in 0..30 {
		let mut tx = stores.uow.begin().await.unwrap();
		tx.sessions().lock_browser(&browser).await.unwrap();
		tx.sessions().find_by_id(stored.sid()).await.unwrap();
		drop(tx);
	}
	// the row is neither locked nor changed
	let mut tx = stores.uow.begin().await.unwrap();
	tx.sessions().lock_browser(&browser).await.unwrap();
	assert!(
		tx.sessions()
			.find_by_id(stored.sid())
			.await
			.unwrap()
			.is_some()
	);
}

pub async fn concurrent_transactions_all_finish(stores: Stores) {
	let mut tasks = Vec::new();
	for n in 0..24_u8 {
		let stores = stores.clone();
		tasks.push(tokio::spawn(async move {
			let stored = session(sub(n), &browser(), false, i64::from(n));
			let mut tx = stores.uow.begin().await.unwrap();
			tx.sessions().save(&stored).await.unwrap();
			tx.commit().await.unwrap();
			stored.sid().clone()
		}));
	}
	for task in tasks {
		let sid = task.await.unwrap();
		assert!(load(&stores, &sid).await.is_some());
	}
}

// BR-007: under concurrency the browser never exceeds 5 valid sessions
pub async fn the_browser_lock_serializes_concurrent_creators(stores: Stores) {
	let browser = browser();
	let mut tasks = Vec::new();
	for n in 0..8_u8 {
		let stores = stores.clone();
		let browser = browser.clone();
		tasks.push(tokio::spawn(async move {
			let mut tx = stores.uow.begin().await.unwrap();
			tx.sessions().lock_browser(&browser).await.unwrap();
			let open = tx.sessions().open_of_browser(&browser).await.unwrap();
			// give a racing creator the chance to interleave
			tokio::time::sleep(std::time::Duration::from_millis(30)).await;
			if SessionPolicy::has_room_for_another(open.len()) {
				let free = SessionSlot::first_free(open.iter().map(Session::slot))
					.expect("room means a free slot");
				tx.sessions()
					.save(&session_in(sub(n), &browser, free, false, i64::from(n)))
					.await
					.unwrap();
			}
			tx.commit().await.unwrap();
		}));
	}
	for task in tasks {
		task.await.unwrap();
	}
	let mut tx = stores.uow.begin().await.unwrap();
	let open = tx.sessions().open_of_browser(&browser).await.unwrap();
	assert_eq!(open.len(), MAX_SESSIONS_PER_BROWSER);
	let mut slots: Vec<u8> = open.iter().map(|s| s.slot().index()).collect();
	slots.sort_unstable();
	assert_eq!(
		slots,
		[0, 1, 2, 3, 4],
		"each racing creator got its own slot"
	);
}

// Read side (CQRS-lite): valid sessions only
pub async fn the_query_side_sees_only_valid_sessions(stores: Stores) {
	let browser = browser();
	let live = session(sub(1), &browser, false, 0);
	let mut closed = session(sub(2), &browser, false, 0);
	closed.close(CloseCause::Logout, at(MIN)).unwrap();
	let remembered = session(sub(3), &browser, true, 10);
	for s in [&live, &closed, &remembered] {
		save(&stores, s).await;
	}
	let q = &stores.queries;

	let found = q
		.find_valid_by_cookie(live.cookie_hash(), at(10 * MIN))
		.await
		.unwrap()
		.expect("valid");
	assert_eq!(found.sid, *live.sid());
	assert_eq!(found.sub, sub(1));
	assert_eq!(found.acr, Acr::Pwd);
	assert_eq!(found.auth_time, at(0));
	assert_eq!(found.expires_at, at(30 * MIN));
	assert!(!found.remember);
	// expired: after the idle limit
	assert!(
		q.find_valid_by_cookie(live.cookie_hash(), at(30 * MIN + 1))
			.await
			.unwrap()
			.is_none()
	);
	// closed or unknown cookie
	assert!(
		q.find_valid_by_cookie(closed.cookie_hash(), at(2 * MIN))
			.await
			.unwrap()
			.is_none()
	);
	let unknown = SessionCookie::generate().unwrap().hash();
	assert!(
		q.find_valid_by_cookie(&unknown, at(0))
			.await
			.unwrap()
			.is_none()
	);

	// the slot cookies the browser presents locate its valid sessions, oldest first
	let cookie_of = |s: &Session| SlotCookie::new(s.slot(), s.cookie_hash().clone());
	let presented = [cookie_of(&live), cookie_of(&closed), cookie_of(&remembered)];
	let valid = q
		.valid_sessions_of_cookies(&presented, at(10 * MIN))
		.await
		.unwrap();
	let subs: Vec<_> = valid.iter().map(|v| v.sub.clone()).collect();
	assert_eq!(subs, [sub(1), sub(3)], "the closed one is ignored");
	assert_eq!(valid[0].slot, live.slot());
	assert_eq!(valid[0].browser, browser);
	let later = q
		.valid_sessions_of_cookies(&presented, at(DAY))
		.await
		.unwrap();
	let subs: Vec<_> = later.iter().map(|v| v.sub.clone()).collect();
	assert_eq!(subs, [sub(3)], "only the remembered one lasts a day");

	// a cookie opens a session only in its own slot
	let wrong_slot = SlotCookie::new(slot(0), remembered.cookie_hash().clone());
	assert_ne!(wrong_slot.slot, remembered.slot());
	assert!(
		q.valid_sessions_of_cookies(&[wrong_slot], at(0))
			.await
			.unwrap()
			.is_empty()
	);
	// unknown cookies and no cookies at all locate nothing
	let unknown = SlotCookie::new(slot(1), SessionCookie::generate().unwrap().hash());
	assert!(
		q.valid_sessions_of_cookies(&[unknown], at(0))
			.await
			.unwrap()
			.is_empty()
	);
	assert!(
		q.valid_sessions_of_cookies(&[], at(0))
			.await
			.unwrap()
			.is_empty()
	);
}

pub async fn the_query_side_reports_known_browsers_for_90_days(stores: Stores) {
	let browser = browser();
	let mut tx = stores.uow.begin().await.unwrap();
	tx.known_browsers()
		.save(&KnownBrowser::authenticated(sub(1), browser.clone(), at(0)))
		.await
		.unwrap();
	tx.commit().await.unwrap();
	let q = &stores.queries;
	assert!(
		q.is_known_browser(&sub(1), &browser, at(KNOWN_BROWSER_SECS))
			.await
			.unwrap()
	);
	assert!(
		!q.is_known_browser(&sub(1), &browser, at(KNOWN_BROWSER_SECS + 1))
			.await
			.unwrap()
	);
	assert!(!q.is_known_browser(&sub(2), &browser, at(0)).await.unwrap());
	assert!(
		!q.is_known_browser(&sub(1), &self::browser(), at(0))
			.await
			.unwrap()
	);
}

// ADR-002: reads take no locks, so they do not wait for a writer that holds
// the row `FOR UPDATE`
pub async fn reads_do_not_wait_for_a_writer_holding_the_row(stores: Stores) {
	let browser = browser();
	let stored = session(sub(1), &browser, false, 0);
	save(&stores, &stored).await;
	let mut writer = stores.uow.begin().await.unwrap();
	writer.sessions().lock_browser(&browser).await.unwrap();
	writer
		.sessions()
		.find_by_id(stored.sid())
		.await
		.unwrap()
		.expect("locked row");

	let reading = tokio::time::timeout(std::time::Duration::from_secs(5), async {
		let found = stores
			.queries
			.find_valid_by_cookie(stored.cookie_hash(), at(MIN))
			.await
			.unwrap();
		let listed = stores
			.queries
			.valid_sessions_of_cookies(
				&[SlotCookie::new(stored.slot(), stored.cookie_hash().clone())],
				at(MIN),
			)
			.await
			.unwrap();
		(found.is_some(), listed.len())
	})
	.await
	.expect("the reads must not wait for the writer");
	assert_eq!(reading, (true, 1));
	drop(writer);
}

// --- Lockout (US-010) ---

fn pair(identifier: &str, ip: &str) -> AttemptKey {
	AttemptKey::of(identifier, SourceIp::new(ip.parse().expect("ip")))
}

async fn record(stores: &Stores, key: &AttemptKey, failed_at: i64) {
	let mut tx = stores.uow.begin().await.expect("begin");
	tx.login_attempts()
		.add_failure(key, at(failed_at))
		.await
		.expect("add");
	tx.commit().await.expect("commit");
}

async fn count_after(stores: &Stores, key: &AttemptKey, since: i64) -> usize {
	let mut tx = stores.uow.begin().await.expect("begin");
	tx.login_attempts()
		.count_failures_after(key, at(since))
		.await
		.expect("count")
}

// FR-070, BR-029: failures are counted per pair; the window start is open
pub async fn failures_are_counted_per_pair_strictly_after_the_window_start(stores: Stores) {
	let ana = pair("ana@yimall.co", "203.0.113.5");
	for second in [0, 100, 100, 200] {
		record(&stores, &ana, second).await;
	}
	record(&stores, &pair("ana@yimall.co", "198.51.100.7"), 100).await;
	record(&stores, &pair("luis@yimall.co", "203.0.113.5"), 100).await;
	assert_eq!(count_after(&stores, &ana, -1).await, 4);
	assert_eq!(
		count_after(&stores, &ana, 0).await,
		3,
		"a failure at the start is out"
	);
	assert_eq!(count_after(&stores, &ana, 99).await, 3);
	assert_eq!(count_after(&stores, &ana, 100).await, 1);
	assert_eq!(count_after(&stores, &ana, 200).await, 0);
	// the identifier is normalized and an IPv4-mapped address is the same IP
	let same = pair("  ANA@yimall.co ", "::ffff:203.0.113.5");
	assert_eq!(count_after(&stores, &same, -1).await, 4);
}

// Pruning removes the failures that left the window and only those of the pair
pub async fn pruning_removes_only_the_old_failures_of_the_pair(stores: Stores) {
	let ana = pair("ana@yimall.co", "203.0.113.5");
	let luis = pair("luis@yimall.co", "203.0.113.5");
	for second in [0, 100, 200] {
		record(&stores, &ana, second).await;
	}
	record(&stores, &luis, 0).await;
	let mut tx = stores.uow.begin().await.unwrap();
	let removed = tx
		.login_attempts()
		.prune_failures(&ana, at(100))
		.await
		.unwrap();
	tx.commit().await.unwrap();
	assert_eq!(removed, 2, "the failures at 0 and at 100");
	assert_eq!(count_after(&stores, &ana, -1).await, 1);
	assert_eq!(count_after(&stores, &luis, -1).await, 1);
}

// FR-071: a block is read at an instant; it ends exactly at `until`
pub async fn a_block_lasts_until_its_instant_and_is_per_pair(stores: Stores) {
	let ana = pair("ana@yimall.co", "203.0.113.5");
	assert_eq!(
		stores.lockout.blocked_until(&ana, at(0)).await.unwrap(),
		None
	);
	let mut tx = stores.uow.begin().await.unwrap();
	tx.login_attempts().block(&ana, at(300)).await.unwrap();
	tx.commit().await.unwrap();
	assert_eq!(
		stores.lockout.blocked_until(&ana, at(0)).await.unwrap(),
		Some(at(300))
	);
	assert_eq!(
		stores.lockout.blocked_until(&ana, at(299)).await.unwrap(),
		Some(at(300))
	);
	assert_eq!(
		stores.lockout.blocked_until(&ana, at(300)).await.unwrap(),
		None,
		"at the end instant the pair is free again"
	);
	for other in [
		pair("ana@yimall.co", "198.51.100.7"),
		pair("luis@yimall.co", "203.0.113.5"),
	] {
		assert_eq!(
			stores.lockout.blocked_until(&other, at(0)).await.unwrap(),
			None
		);
	}
}

// A block is never shortened by a later, earlier-ending one
pub async fn a_block_is_never_shortened(stores: Stores) {
	let ana = pair("ana@yimall.co", "203.0.113.5");
	for until in [600, 300, 900, 450] {
		let mut tx = stores.uow.begin().await.unwrap();
		tx.login_attempts().block(&ana, at(until)).await.unwrap();
		tx.commit().await.unwrap();
	}
	assert_eq!(
		stores.lockout.blocked_until(&ana, at(0)).await.unwrap(),
		Some(at(900))
	);
}

// A dropped transaction discards its failures and blocks; reads see only the
// committed state
pub async fn dropped_lockout_writes_are_discarded(stores: Stores) {
	let ana = pair("ana@yimall.co", "203.0.113.5");
	let mut tx = stores.uow.begin().await.unwrap();
	tx.login_attempts().add_failure(&ana, at(0)).await.unwrap();
	tx.login_attempts().block(&ana, at(300)).await.unwrap();
	assert_eq!(
		stores.lockout.blocked_until(&ana, at(0)).await.unwrap(),
		None
	);
	drop(tx);
	assert_eq!(count_after(&stores, &ana, -1).await, 0);
	assert_eq!(
		stores.lockout.blocked_until(&ana, at(0)).await.unwrap(),
		None
	);
}

// Housekeeping drops the failures out of the window and the ended blocks
pub async fn purging_removes_old_failures_and_ended_blocks(stores: Stores) {
	let ana = pair("ana@yimall.co", "203.0.113.5");
	let luis = pair("luis@yimall.co", "203.0.113.5");
	for second in [0, 299, 300] {
		record(&stores, &ana, second).await;
	}
	let mut tx = stores.uow.begin().await.unwrap();
	tx.login_attempts().block(&ana, at(300)).await.unwrap();
	tx.login_attempts().block(&luis, at(1000)).await.unwrap();
	tx.commit().await.unwrap();

	// now = 600: the window is (300, 600]; ana's block ended at 300
	let mut tx = stores.uow.begin().await.unwrap();
	let purged = tx
		.login_attempts()
		.purge_expired(at(600), 100)
		.await
		.unwrap();
	tx.commit().await.unwrap();
	assert_eq!(purged, 4, "three failures and one block");
	assert_eq!(count_after(&stores, &ana, -1).await, 0);
	assert_eq!(
		stores.lockout.blocked_until(&luis, at(600)).await.unwrap(),
		Some(at(1000))
	);
}

// BR-011: concurrent failures of one pair cannot both miss the count
pub async fn concurrent_failures_of_a_pair_are_all_counted(stores: Stores) {
	let ana = pair("ana@yimall.co", "203.0.113.5");
	let mut tasks = Vec::new();
	for _ in 0..8 {
		let stores = stores.clone();
		let key = ana.clone();
		tasks.push(tokio::spawn(async move {
			let mut tx = stores.uow.begin().await.unwrap();
			tx.login_attempts().lock_pair(&key).await.unwrap();
			tx.login_attempts().add_failure(&key, at(0)).await.unwrap();
			tx.commit().await.unwrap();
		}));
	}
	for task in tasks {
		task.await.unwrap();
	}
	assert_eq!(count_after(&stores, &ana, -1).await, 8);
}

// --- Pending logins (US-004, US-005) ---

fn pending_login(
	handle: &PendingLoginHandle,
	n: u8,
	browser: &BrowserIdHash,
	step: PendingStep,
	close: Option<SessionId>,
	created: i64,
) -> PendingLogin {
	PendingLogin::begin(
		NewPendingLogin {
			hash: handle.hash(),
			request_id: "req-1".to_owned(),
			sub: sub(n),
			identifier: IdentifierHash::of("ana@yimall.co"),
			browser: browser.clone(),
			remember: true,
			close_session: close,
			step,
			step_up: None,
		},
		at(created),
	)
}

// A pending login survives a round trip with every field
pub async fn a_pending_login_survives_a_round_trip_with_every_field(stores: Stores) {
	let browser = browser();
	let close = SessionId::generate().unwrap();
	// FR-092: the third one is the pending login of a step-up
	let step_up = SessionId::generate().unwrap();
	for (step, close, step_up) in [
		(PendingStep::SecondFactor, None, None),
		(PendingStep::Enrollment, Some(close), None),
		(PendingStep::SecondFactor, None, Some(step_up)),
	] {
		let handle = PendingLoginHandle::generate().unwrap();
		let mut saved = pending_login(&handle, 1, &browser, step, close, 5);
		if let Some(sid) = step_up {
			saved = PendingLogin::begin(
				NewPendingLogin {
					hash: handle.hash(),
					request_id: "req-1".to_owned(),
					sub: sub(1),
					identifier: IdentifierHash::of("ana@yimall.co"),
					browser: browser.clone(),
					remember: true,
					close_session: None,
					step,
					step_up: Some(sid),
				},
				at(5),
			);
		}
		let mut tx = stores.uow.begin().await.unwrap();
		tx.pending_logins().save(&saved).await.unwrap();
		tx.commit().await.unwrap();
		let mut tx = stores.uow.begin().await.unwrap();
		let found = tx
			.pending_logins()
			.find(&handle.hash())
			.await
			.unwrap()
			.expect("stored");
		assert_eq!(found, saved);
		assert_eq!(found.created_at(), at(5));
		assert!(
			tx.pending_logins()
				.find(&PendingLoginHandle::generate().unwrap().hash())
				.await
				.unwrap()
				.is_none()
		);
	}
}

// A handle is single use: only the first delete reports it existed
pub async fn deleting_a_pending_login_reports_whether_it_existed(stores: Stores) {
	let browser = browser();
	let handle = PendingLoginHandle::generate().unwrap();
	let mut tx = stores.uow.begin().await.unwrap();
	tx.pending_logins()
		.save(&pending_login(
			&handle,
			1,
			&browser,
			PendingStep::SecondFactor,
			None,
			0,
		))
		.await
		.unwrap();
	tx.commit().await.unwrap();
	let mut tx = stores.uow.begin().await.unwrap();
	assert!(tx.pending_logins().delete(&handle.hash()).await.unwrap());
	assert!(!tx.pending_logins().delete(&handle.hash()).await.unwrap());
	tx.commit().await.unwrap();
	let mut tx = stores.uow.begin().await.unwrap();
	assert!(
		tx.pending_logins()
			.find(&handle.hash())
			.await
			.unwrap()
			.is_none()
	);
}

// Housekeeping removes only the pending logins whose lifetime elapsed
pub async fn purging_removes_only_expired_pending_logins(stores: Stores) {
	let browser = browser();
	let (old, live) = (
		PendingLoginHandle::generate().unwrap(),
		PendingLoginHandle::generate().unwrap(),
	);
	let mut tx = stores.uow.begin().await.unwrap();
	tx.pending_logins()
		.save(&pending_login(
			&old,
			1,
			&browser,
			PendingStep::SecondFactor,
			None,
			0,
		))
		.await
		.unwrap();
	tx.pending_logins()
		.save(&pending_login(
			&live,
			2,
			&browser,
			PendingStep::SecondFactor,
			None,
			100,
		))
		.await
		.unwrap();
	tx.commit().await.unwrap();
	let mut tx = stores.uow.begin().await.unwrap();
	// at 600 the first lived exactly its 10 minutes: expired; the second not
	assert_eq!(
		tx.pending_logins()
			.purge_expired(at(PENDING_LOGIN_SECS), 100)
			.await
			.unwrap(),
		1
	);
	assert!(
		tx.pending_logins()
			.find(&old.hash())
			.await
			.unwrap()
			.is_none()
	);
	assert!(
		tx.pending_logins()
			.find(&live.hash())
			.await
			.unwrap()
			.is_some()
	);
}

// Writes of a dropped transaction vanish
pub async fn a_dropped_pending_login_write_is_discarded(stores: Stores) {
	let browser = browser();
	let handle = PendingLoginHandle::generate().unwrap();
	{
		let mut tx = stores.uow.begin().await.unwrap();
		tx.pending_logins()
			.save(&pending_login(
				&handle,
				1,
				&browser,
				PendingStep::Enrollment,
				None,
				0,
			))
			.await
			.unwrap();
	}
	let mut tx = stores.uow.begin().await.unwrap();
	assert!(
		tx.pending_logins()
			.find(&handle.hash())
			.await
			.unwrap()
			.is_none()
	);
}

// --- Password recoveries (US-009) ---

fn recovery(
	handle: &RecoveryHandle,
	n: u8,
	browser: &BrowserIdHash,
	stage: RecoveryStage,
	verified: bool,
	created: i64,
) -> PasswordRecovery {
	PasswordRecovery::begin(
		NewRecovery {
			hash: handle.hash(),
			request_id: "req-1".to_owned(),
			sub: sub(n),
			identifier: IdentifierHash::of("ana@yimall.co"),
			browser: browser.clone(),
			stage,
			second_factor_verified: verified,
		},
		at(created),
	)
}

// A recovery survives a round trip with every field and every stage
pub async fn a_recovery_survives_a_round_trip_with_every_field(stores: Stores) {
	let browser = browser();
	for (stage, verified) in [
		(RecoveryStage::SecondFactor, false),
		(RecoveryStage::NewPassword, false),
		(RecoveryStage::NewPassword, true),
		(RecoveryStage::Applying, true),
	] {
		let handle = RecoveryHandle::generate().unwrap();
		let saved = recovery(&handle, 1, &browser, stage, verified, 5);
		let mut tx = stores.uow.begin().await.unwrap();
		tx.recoveries().save(&saved).await.unwrap();
		tx.commit().await.unwrap();
		let mut tx = stores.uow.begin().await.unwrap();
		let found = tx
			.recoveries()
			.find(&handle.hash())
			.await
			.unwrap()
			.expect("stored");
		assert_eq!(found, saved);
		assert_eq!(found.created_at(), at(5));
		assert_eq!(found.stage(), stage);
		assert_eq!(found.has_verified_second_factor(), verified);
		assert!(
			tx.recoveries()
				.find(&RecoveryHandle::generate().unwrap().hash())
				.await
				.unwrap()
				.is_none()
		);
	}
}

// Saving again updates the stage in place (claim and release)
pub async fn saving_a_recovery_again_updates_its_stage(stores: Stores) {
	let browser = browser();
	let handle = RecoveryHandle::generate().unwrap();
	let mut stored = recovery(&handle, 1, &browser, RecoveryStage::NewPassword, true, 0);
	let mut tx = stores.uow.begin().await.unwrap();
	tx.recoveries().save(&stored).await.unwrap();
	tx.commit().await.unwrap();
	stored.start_applying().unwrap();
	let mut tx = stores.uow.begin().await.unwrap();
	tx.recoveries().save(&stored).await.unwrap();
	tx.commit().await.unwrap();
	let mut tx = stores.uow.begin().await.unwrap();
	let found = tx.recoveries().find(&handle.hash()).await.unwrap().unwrap();
	assert_eq!(found.stage(), RecoveryStage::Applying);
	assert_eq!(found.created_at(), at(0), "the creation instant stays");
}

// A handle is single use: only the first delete reports it existed
pub async fn deleting_a_recovery_reports_whether_it_existed(stores: Stores) {
	let browser = browser();
	let handle = RecoveryHandle::generate().unwrap();
	let mut tx = stores.uow.begin().await.unwrap();
	tx.recoveries()
		.save(&recovery(
			&handle,
			1,
			&browser,
			RecoveryStage::NewPassword,
			false,
			0,
		))
		.await
		.unwrap();
	tx.commit().await.unwrap();
	let mut tx = stores.uow.begin().await.unwrap();
	assert!(tx.recoveries().delete(&handle.hash()).await.unwrap());
	assert!(!tx.recoveries().delete(&handle.hash()).await.unwrap());
	tx.commit().await.unwrap();
	let mut tx = stores.uow.begin().await.unwrap();
	assert!(
		tx.recoveries()
			.find(&handle.hash())
			.await
			.unwrap()
			.is_none()
	);
}

// Housekeeping removes only the recoveries whose lifetime elapsed
pub async fn purging_removes_only_expired_recoveries(stores: Stores) {
	let browser = browser();
	let (old, live) = (
		RecoveryHandle::generate().unwrap(),
		RecoveryHandle::generate().unwrap(),
	);
	let mut tx = stores.uow.begin().await.unwrap();
	tx.recoveries()
		.save(&recovery(
			&old,
			1,
			&browser,
			RecoveryStage::NewPassword,
			false,
			0,
		))
		.await
		.unwrap();
	tx.recoveries()
		.save(&recovery(
			&live,
			2,
			&browser,
			RecoveryStage::NewPassword,
			false,
			100,
		))
		.await
		.unwrap();
	tx.commit().await.unwrap();
	let mut tx = stores.uow.begin().await.unwrap();
	assert_eq!(
		tx.recoveries()
			.purge_expired(at(RECOVERY_SECS - 1), 100)
			.await
			.unwrap(),
		0
	);
	assert_eq!(
		tx.recoveries()
			.purge_expired(at(RECOVERY_SECS), 100)
			.await
			.unwrap(),
		1
	);
	assert!(tx.recoveries().find(&old.hash()).await.unwrap().is_none());
	assert!(tx.recoveries().find(&live.hash()).await.unwrap().is_some());
}

// Writes of a dropped transaction vanish
pub async fn a_dropped_recovery_write_is_discarded(stores: Stores) {
	let browser = browser();
	let handle = RecoveryHandle::generate().unwrap();
	{
		let mut tx = stores.uow.begin().await.unwrap();
		tx.recoveries()
			.save(&recovery(
				&handle,
				1,
				&browser,
				RecoveryStage::NewPassword,
				false,
				0,
			))
			.await
			.unwrap();
	}
	let mut tx = stores.uow.begin().await.unwrap();
	assert!(
		tx.recoveries()
			.find(&handle.hash())
			.await
			.unwrap()
			.is_none()
	);
}

// --- Email codes (BR-008, BR-029) ---

fn email_code(n: u8, purpose: CodePurpose, issued: i64, attempts: u32) -> EmailCode {
	EmailCode::restore(
		sub(n),
		purpose,
		CodeHash::restore("salt$digest").unwrap(),
		at(issued),
		attempts,
	)
}

// The live code of an account round-trips; saving another replaces it (FR-031)
pub async fn an_email_code_round_trips_and_a_new_one_replaces_it(stores: Stores) {
	let mut tx = stores.uow.begin().await.unwrap();
	tx.email_codes().lock_account(&sub(1)).await.unwrap();
	assert!(tx.email_codes().find(&sub(1)).await.unwrap().is_none());
	let first = email_code(1, CodePurpose::SecondFactor, 0, 2);
	tx.email_codes().save(&first).await.unwrap();
	tx.email_codes()
		.save(&email_code(2, CodePurpose::Recovery, 0, 0))
		.await
		.unwrap();
	tx.commit().await.unwrap();

	let mut tx = stores.uow.begin().await.unwrap();
	assert_eq!(tx.email_codes().find(&sub(1)).await.unwrap(), Some(first));
	let second = EmailCode::restore(
		sub(1),
		CodePurpose::Enrollment,
		CodeHash::restore("other$hash").unwrap(),
		at(60),
		0,
	);
	tx.email_codes().save(&second).await.unwrap();
	tx.commit().await.unwrap();

	let mut tx = stores.uow.begin().await.unwrap();
	assert_eq!(tx.email_codes().find(&sub(1)).await.unwrap(), Some(second));
	let other = tx.email_codes().find(&sub(2)).await.unwrap().unwrap();
	assert_eq!(
		other.purpose(),
		CodePurpose::Recovery,
		"another account untouched"
	);
}

// The failed attempts persist when the use case saves them
pub async fn the_attempts_of_a_code_are_saved(stores: Stores) {
	let mut code = email_code(1, CodePurpose::SecondFactor, 0, 0);
	let mut tx = stores.uow.begin().await.unwrap();
	tx.email_codes().save(&code).await.unwrap();
	tx.commit().await.unwrap();
	for expected in 1..=4 {
		let mut tx = stores.uow.begin().await.unwrap();
		let mut stored = tx.email_codes().find(&sub(1)).await.unwrap().unwrap();
		stored.record_failure();
		tx.email_codes().save(&stored).await.unwrap();
		tx.commit().await.unwrap();
		code.record_failure();
		let mut tx = stores.uow.begin().await.unwrap();
		let reread = tx.email_codes().find(&sub(1)).await.unwrap().unwrap();
		assert_eq!(reread.attempts(), expected);
		assert_eq!(reread, code);
	}
}

// Deleting reports whether there was a live code
pub async fn deleting_an_email_code_reports_whether_it_existed(stores: Stores) {
	let mut tx = stores.uow.begin().await.unwrap();
	tx.email_codes()
		.save(&email_code(1, CodePurpose::SecondFactor, 0, 0))
		.await
		.unwrap();
	assert!(tx.email_codes().delete(&sub(1)).await.unwrap());
	assert!(!tx.email_codes().delete(&sub(1)).await.unwrap());
	assert!(!tx.email_codes().delete(&sub(2)).await.unwrap());
	tx.commit().await.unwrap();
	let mut tx = stores.uow.begin().await.unwrap();
	assert!(tx.email_codes().find(&sub(1)).await.unwrap().is_none());
}

// FR-032, BR-029: sends are counted per account strictly after the window start
pub async fn email_sends_are_listed_per_account_after_the_window_start(stores: Stores) {
	let mut tx = stores.uow.begin().await.unwrap();
	for second in [480, 0, 240] {
		tx.email_codes()
			.record_send(&sub(1), at(second))
			.await
			.unwrap();
	}
	tx.email_codes()
		.record_send(&sub(2), at(100))
		.await
		.unwrap();
	tx.commit().await.unwrap();
	let mut tx = stores.uow.begin().await.unwrap();
	assert_eq!(
		tx.email_codes().sends_after(&sub(1), at(-1)).await.unwrap(),
		[at(0), at(240), at(480)],
		"oldest first"
	);
	assert_eq!(
		tx.email_codes().sends_after(&sub(1), at(0)).await.unwrap(),
		[at(240), at(480)],
		"the window start is open"
	);
	assert_eq!(
		tx.email_codes().sends_after(&sub(2), at(0)).await.unwrap(),
		[at(100)]
	);
	assert!(
		tx.email_codes()
			.sends_after(&sub(3), at(-1))
			.await
			.unwrap()
			.is_empty()
	);
}

// Housekeeping removes dead codes and the sends that left the window
pub async fn purging_removes_dead_codes_and_old_sends(stores: Stores) {
	let mut tx = stores.uow.begin().await.unwrap();
	tx.email_codes()
		.save(&email_code(1, CodePurpose::SecondFactor, 0, 0))
		.await
		.unwrap();
	tx.email_codes()
		.save(&email_code(2, CodePurpose::SecondFactor, 500, 0))
		.await
		.unwrap();
	tx.email_codes()
		.save(&email_code(3, CodePurpose::SecondFactor, 500, 5))
		.await
		.unwrap();
	tx.email_codes().record_send(&sub(1), at(0)).await.unwrap();
	tx.email_codes()
		.record_send(&sub(1), at(500))
		.await
		.unwrap();
	tx.commit().await.unwrap();
	let mut tx = stores.uow.begin().await.unwrap();
	// at 900: the first code lived 15 minutes (dead), the second 400 s (alive),
	// the third is exhausted; the send at 0 left the window, the one at 500 not
	let purged = tx.email_codes().purge_expired(at(900), 100).await.unwrap();
	tx.commit().await.unwrap();
	assert_eq!(purged, 3);
	let mut tx = stores.uow.begin().await.unwrap();
	assert!(tx.email_codes().find(&sub(1)).await.unwrap().is_none());
	assert!(tx.email_codes().find(&sub(2)).await.unwrap().is_some());
	assert!(tx.email_codes().find(&sub(3)).await.unwrap().is_none());
	assert_eq!(
		tx.email_codes().sends_after(&sub(1), at(-1)).await.unwrap(),
		[at(500)]
	);
}

// The account lock serializes concurrent sends: none is lost
pub async fn concurrent_sends_to_an_account_are_all_recorded(stores: Stores) {
	let mut tasks = Vec::new();
	for _ in 0..6 {
		let stores = stores.clone();
		tasks.push(tokio::spawn(async move {
			let mut tx = stores.uow.begin().await.unwrap();
			tx.email_codes().lock_account(&sub(1)).await.unwrap();
			tx.email_codes().record_send(&sub(1), at(0)).await.unwrap();
			tx.commit().await.unwrap();
		}));
	}
	for task in tasks {
		task.await.unwrap();
	}
	let mut tx = stores.uow.begin().await.unwrap();
	assert_eq!(
		tx.email_codes()
			.sends_after(&sub(1), at(-1))
			.await
			.unwrap()
			.len(),
		6
	);
}
