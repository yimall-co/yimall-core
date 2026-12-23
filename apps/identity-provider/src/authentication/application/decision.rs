//! Decision on a pending request (US-002: FR-006 to FR-021, BR-023, BR-029;
//! flow "Decision al recibir una solicitud pendiente" of section 11).
//!
//! Pure: it receives the request, the valid sessions the browser proves with
//! its slot cookies whose
//! account is active and the current instant, and says what to do. The use case
//! that calls it performs the effects (touching the session, handing the result
//! back, asking the directory).

use super::ports::{NoUserResult, PendingRequest, Prompt, SessionView};
use crate::authentication::domain::{Acr, EmailAddress, SessionId, Subject};
use crate::shared_kernel::Timestamp;

/// A valid session the browser proves together with its (active) account.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BrowserAccount {
	pub session: SessionView,
	pub email: EmailAddress,
}

impl BrowserAccount {
	pub fn sub(&self) -> &Subject {
		&self.session.sub
	}

	pub fn sid(&self) -> &SessionId {
		&self.session.sid
	}
}

/// What the login screen is prefilled with.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Prefill {
	/// Nothing (FR-013, FR-015).
	Nothing,
	/// A well-formed `login_hint` (FR-014) or the email of a known session.
	Email(EmailAddress),
	/// The `sub` of an `id_token_hint` without session; the caller resolves its
	/// email (FR-016).
	Account(Subject),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Decision {
	/// `prompt=create`: hand over to the self-registration (FR-094).
	SelfRegistration,
	/// Hand an error back to `authorization` without screens (`prompt=none`).
	Fail(NoUserResult),
	/// Show the login screen.
	Login(Prefill),
	/// Show the account selection (FR-010, FR-011).
	SelectAccount,
	/// The session is enough: SSO (FR-007).
	Complete(BrowserAccount),
	/// The session lacks the requested `acr`: only the second factor, or the
	/// password again plus an enrollment, is missing (FR-017, FR-092). The
	/// caller checks whether the account has a factor.
	RaiseAcr(BrowserAccount),
}

/// FR-006: the account of the request is the one of the `id_token_hint`, else
/// the one of a well-formed `login_hint`, else the only valid session.
pub fn decide(request: &PendingRequest, accounts: &[BrowserAccount], now: Timestamp) -> Decision {
	let prompt = &request.prompt;
	if prompt.contains(Prompt::Create) {
		return Decision::SelfRegistration;
	}
	let hint_email = request
		.login_hint
		.as_deref()
		.and_then(|hint| EmailAddress::parse(hint).ok());
	let selection_needed = prompt.contains(Prompt::SelectAccount)
		|| (request.id_token_hint_sub.is_none() && hint_email.is_none() && accounts.len() > 1);
	if selection_needed {
		return if prompt.contains(Prompt::None) {
			Decision::Fail(NoUserResult::AccountSelectionRequired)
		} else {
			Decision::SelectAccount
		};
	}
	let (session, prefill) = if let Some(sub) = &request.id_token_hint_sub {
		(
			accounts.iter().find(|account| account.sub() == sub),
			Prefill::Account(sub.clone()),
		)
	} else if let Some(email) = hint_email {
		(
			accounts.iter().find(|account| account.email == email),
			Prefill::Email(email),
		)
	} else {
		(accounts.first(), Prefill::Nothing)
	};
	match session {
		Some(account) => decide_for_account(request, account, now),
		None if prompt.contains(Prompt::None) => Decision::Fail(NoUserResult::LoginRequired),
		None => Decision::Login(prefill),
	}
}

/// FR-007 to FR-009, FR-012, FR-017, FR-018, FR-021, FR-092: the request has
/// an account with a valid session.
pub fn decide_for_account(
	request: &PendingRequest,
	account: &BrowserAccount,
	now: Timestamp,
) -> Decision {
	let none = request.prompt.contains(Prompt::None);
	let reauthenticate = request.prompt.contains(Prompt::Login)
		|| max_age_exceeded(request.max_age, account.session.auth_time, now);
	if reauthenticate {
		return if none {
			Decision::Fail(NoUserResult::LoginRequired)
		} else {
			Decision::Login(Prefill::Email(account.email.clone()))
		};
	}
	if !acr_is_enough(&request.acr_values, account.session.acr) {
		return if none {
			Decision::Fail(NoUserResult::InteractionRequired)
		} else {
			Decision::RaiseAcr(account.clone())
		};
	}
	Decision::Complete(account.clone())
}

/// FR-009: exceeded when more than `max_age` seconds passed since `auth_time`;
/// `max_age=0` always re-authenticates.
fn max_age_exceeded(max_age: Option<u64>, auth_time: Timestamp, now: Timestamp) -> bool {
	match max_age {
		None => false,
		Some(0) => true,
		Some(limit) => {
			u64::try_from(auth_time.secs_until(now)).is_ok_and(|elapsed| elapsed > limit)
		}
	}
}

/// FR-007, BR-029: without `acr_values` any `acr` serves; otherwise the one of
/// the session must be among them. An `mfa` session also serves a request that
/// only lists `pwd` (assumption: the SPEC only describes the missing-`mfa`
/// case).
fn acr_is_enough(requested: &[Acr], session: Acr) -> bool {
	requested.is_empty() || requested.contains(&session) || session == Acr::Mfa
}

#[cfg(test)]
mod tests {
	use super::*;
	use crate::authentication::application::ports::{PendingRequestId, PromptSet};
	use crate::authentication::domain::{BrowserId, SessionSlot};

	const T0: i64 = 1_797_242_400;
	const U42: &str = "7d4f0c1e-3b52-4a0e-9a53-0c4b1f5f2a42";
	const U7: &str = "7d4f0c1e-3b52-4a0e-9a53-0c4b1f5f2a07";

	fn now() -> Timestamp {
		Timestamp::from_epoch_secs(T0)
	}

	fn account(sub: &str, email: &str, acr: Acr, authenticated_ago: i64) -> BrowserAccount {
		BrowserAccount {
			session: SessionView {
				sid: SessionId::generate().unwrap(),
				sub: Subject::restore(sub).unwrap(),
				browser: BrowserId::generate().unwrap().hash(),
				slot: SessionSlot::new(0).unwrap(),
				auth_time: Timestamp::from_epoch_secs(T0 - authenticated_ago),
				acr,
				remember: false,
				created_at: Timestamp::from_epoch_secs(T0 - authenticated_ago),
				last_seen_at: Timestamp::from_epoch_secs(T0 - authenticated_ago),
				expires_at: Timestamp::from_epoch_secs(T0 + 1_000),
			},
			email: EmailAddress::parse(email).unwrap(),
		}
	}

	fn ana(acr: Acr, ago: i64) -> BrowserAccount {
		account(U42, "ana@yimall.co", acr, ago)
	}

	fn luis() -> BrowserAccount {
		account(U7, "luis@yimall.co", Acr::Pwd, 10)
	}

	fn request(prompt: &str) -> PendingRequest {
		PendingRequest {
			id: PendingRequestId::parse("req-1").unwrap(),
			prompt: PromptSet::parse(prompt),
			max_age: None,
			acr_values: Vec::new(),
			login_hint: None,
			id_token_hint_sub: None,
			client_id: None,
		}
	}

	fn sub(raw: &str) -> Subject {
		Subject::restore(raw).unwrap()
	}

	fn email(raw: &str) -> EmailAddress {
		EmailAddress::parse(raw).unwrap()
	}

	// FR-006, BR-023: id_token_hint > login_hint > the only session
	#[test]
	fn the_id_token_hint_wins_over_the_login_hint() {
		let accounts = [ana(Acr::Pwd, 10), luis()];
		let mut req = request("");
		req.id_token_hint_sub = Some(sub(U7));
		req.login_hint = Some("ana@yimall.co".into());
		assert_eq!(
			decide(&req, &accounts, now()),
			Decision::Complete(accounts[1].clone())
		);
	}

	#[test]
	fn the_login_hint_picks_the_session_of_that_account() {
		let accounts = [ana(Acr::Pwd, 10), luis()];
		let mut req = request("");
		req.login_hint = Some("ANA@yimall.co".into());
		assert_eq!(
			decide(&req, &accounts, now()),
			Decision::Complete(accounts[0].clone())
		);
	}

	#[test]
	fn the_only_session_of_the_browser_is_the_account() {
		let accounts = [ana(Acr::Pwd, 10)];
		assert_eq!(
			decide(&request(""), &accounts, now()),
			Decision::Complete(accounts[0].clone())
		);
	}

	// FR-007
	#[test]
	fn a_valid_enough_session_is_reused_without_screens() {
		let accounts = [ana(Acr::Pwd, 120)];
		let mut req = request("");
		req.max_age = Some(300);
		req.acr_values = vec![Acr::Pwd];
		assert_eq!(
			decide(&req, &accounts, now()),
			Decision::Complete(accounts[0].clone())
		);
	}

	// FR-008
	#[test]
	fn prompt_login_forces_the_login_screen_even_with_a_session() {
		let accounts = [ana(Acr::Pwd, 60)];
		assert_eq!(
			decide(&request("login"), &accounts, now()),
			Decision::Login(Prefill::Email(email("ana@yimall.co")))
		);
	}

	// FR-009
	#[test]
	fn max_age_is_exceeded_only_when_strictly_greater_and_zero_always_is() {
		for (ago, max_age, reauthenticates) in [
			(301, 300, true),
			(300, 300, false),
			(299, 300, false),
			(1, 0, true),
			(0, 0, true),
		] {
			let accounts = [ana(Acr::Pwd, ago)];
			let mut req = request("");
			req.max_age = Some(max_age);
			let expected = if reauthenticates {
				Decision::Login(Prefill::Email(email("ana@yimall.co")))
			} else {
				Decision::Complete(accounts[0].clone())
			};
			assert_eq!(decide(&req, &accounts, now()), expected, "{ago}/{max_age}");
		}
	}

	// FR-010
	#[test]
	fn prompt_select_account_shows_the_selection_even_with_one_session_or_hints() {
		let accounts = [ana(Acr::Pwd, 10)];
		assert_eq!(
			decide(&request("select_account"), &accounts, now()),
			Decision::SelectAccount
		);
		let mut hinted = request("select_account");
		hinted.id_token_hint_sub = Some(sub(U42));
		assert_eq!(decide(&hinted, &accounts, now()), Decision::SelectAccount);
	}

	// FR-011
	#[test]
	fn several_sessions_without_hint_show_the_selection_but_a_hint_avoids_it() {
		let accounts = [ana(Acr::Pwd, 10), luis()];
		assert_eq!(
			decide(&request(""), &accounts, now()),
			Decision::SelectAccount
		);
		let mut hinted = request("");
		hinted.login_hint = Some("luis@yimall.co".into());
		assert!(matches!(
			decide(&hinted, &accounts, now()),
			Decision::Complete(_)
		));
	}

	// FR-014
	#[test]
	fn a_login_hint_without_session_prefills_the_login() {
		let mut req = request("");
		req.login_hint = Some("ana@yimall.co".into());
		assert_eq!(
			decide(&req, &[], now()),
			Decision::Login(Prefill::Email(email("ana@yimall.co")))
		);
		// the hint also wins over the sessions of other accounts
		assert_eq!(
			decide(&req, &[luis()], now()),
			Decision::Login(Prefill::Email(email("ana@yimall.co")))
		);
	}

	// FR-015
	#[test]
	fn a_login_hint_without_email_shape_is_ignored() {
		for hint in ["%%no-es-un-correo%%", "+573001234567", ""] {
			let mut req = request("");
			req.login_hint = Some(hint.into());
			assert_eq!(
				decide(&req, &[], now()),
				Decision::Login(Prefill::Nothing),
				"{hint:?}"
			);
			// ignored also when it would otherwise pick a session
			let accounts = [ana(Acr::Pwd, 10), luis()];
			assert_eq!(decide(&req, &accounts, now()), Decision::SelectAccount);
		}
	}

	// FR-016
	#[test]
	fn an_id_token_hint_without_session_prefills_that_account() {
		let mut req = request("");
		req.id_token_hint_sub = Some(sub(U42));
		assert_eq!(
			decide(&req, &[luis()], now()),
			Decision::Login(Prefill::Account(sub(U42)))
		);
	}

	// FR-018
	#[test]
	fn prompt_none_without_a_usable_session_is_login_required() {
		let mut req = request("none");
		req.login_hint = Some("ana@yimall.co".into());
		req.max_age = Some(300);
		assert_eq!(
			decide(&req, &[], now()),
			Decision::Fail(NoUserResult::LoginRequired)
		);
		assert_eq!(
			decide(&req, &[ana(Acr::Pwd, 301)], now()),
			Decision::Fail(NoUserResult::LoginRequired)
		);
		assert_eq!(
			decide(&request("none"), &[], now()),
			Decision::Fail(NoUserResult::LoginRequired)
		);
		// prompt=none beats prompt=login
		assert_eq!(
			decide(&request("none login"), &[ana(Acr::Pwd, 1)], now()),
			Decision::Fail(NoUserResult::LoginRequired)
		);
	}

	// FR-019
	#[test]
	fn prompt_none_with_an_id_token_hint_without_session_is_login_required() {
		let mut req = request("none");
		req.id_token_hint_sub = Some(sub(U42));
		assert_eq!(
			decide(&req, &[luis()], now()),
			Decision::Fail(NoUserResult::LoginRequired)
		);
	}

	// FR-020
	#[test]
	fn prompt_none_with_several_sessions_and_no_hint_needs_account_selection() {
		let accounts = [ana(Acr::Pwd, 10), luis()];
		assert_eq!(
			decide(&request("none"), &accounts, now()),
			Decision::Fail(NoUserResult::AccountSelectionRequired)
		);
		assert_eq!(
			decide(&request("none select_account"), &[ana(Acr::Pwd, 1)], now()),
			Decision::Fail(NoUserResult::AccountSelectionRequired)
		);
	}

	// FR-021, FR-017, FR-092, BR-029
	#[test]
	fn a_pwd_session_that_lacks_the_requested_mfa_raises_the_acr_or_fails_with_none() {
		let accounts = [ana(Acr::Pwd, 10)];
		let mut req = request("");
		req.acr_values = vec![Acr::Mfa];
		assert_eq!(
			decide(&req, &accounts, now()),
			Decision::RaiseAcr(accounts[0].clone())
		);
		req.prompt = PromptSet::parse("none");
		assert_eq!(
			decide(&req, &accounts, now()),
			Decision::Fail(NoUserResult::InteractionRequired)
		);
	}

	// BR-029
	#[test]
	fn an_mfa_session_serves_any_request_and_a_pwd_one_serves_a_pwd_request() {
		let mfa = [ana(Acr::Mfa, 10)];
		for acr_values in [
			vec![],
			vec![Acr::Pwd],
			vec![Acr::Mfa],
			vec![Acr::Pwd, Acr::Mfa],
		] {
			let mut req = request("");
			req.acr_values = acr_values;
			assert!(matches!(decide(&req, &mfa, now()), Decision::Complete(_)));
		}
		let pwd = [ana(Acr::Pwd, 10)];
		let mut req = request("");
		req.acr_values = vec![Acr::Pwd, Acr::Mfa];
		assert!(matches!(decide(&req, &pwd, now()), Decision::Complete(_)));
	}

	// FR-094
	#[test]
	fn prompt_create_hands_over_to_the_self_registration_even_with_a_session() {
		assert_eq!(
			decide(&request("create"), &[ana(Acr::Pwd, 1)], now()),
			Decision::SelfRegistration
		);
	}

	// FR-012: choosing an account applies the SSO rules to its session
	#[test]
	fn a_chosen_account_follows_the_sso_rules() {
		let mut req = request("select_account");
		req.max_age = Some(300);
		assert!(matches!(
			decide_for_account(&req, &ana(Acr::Pwd, 100), now()),
			Decision::Complete(_)
		));
		assert_eq!(
			decide_for_account(&req, &ana(Acr::Pwd, 400), now()),
			Decision::Login(Prefill::Email(email("ana@yimall.co")))
		);
	}
}
