//! Lifecycle of an account run by an administrator (US-021: FR-075 to FR-079,
//! FR-092 to FR-094), its rules about administrators (US-018: FR-067, FR-068,
//! FR-104) and the erasure of the personal data (US-010: FR-034, FR-035,
//! FR-087). Run always against memory and, with `TEST_DATABASE_URL`, against
//! PostgreSQL.

#[allow(dead_code)]
#[path = "identity_storage_contract/backends.rs"]
mod backends;
#[path = "identity_storage_contract/harness.rs"]
mod harness;

use std::sync::Arc;
use std::sync::atomic::Ordering;

use async_trait::async_trait;
use axum::body::Body;
use axum::http::{Method, Request, StatusCode, header};
use backends::{MemoryBackend, PgBackend};
use harness::{Harness, PASSWORD, T0};
use http_body_util::BodyExt;
use identity_provider::identity_and_accounts::application::CredentialsOutcome;
use identity_provider::identity_and_accounts::application::ports::{
	AdminAuthError, AdminAuthenticator, AdminIdentity, AuditEventFilter, EmailContent,
};
use identity_provider::identity_and_accounts::domain::{
	AccountId, AccountOrigin, AccountState, AdminRole, AdministratorId, FactorKind, SecretText,
};
use identity_provider::identity_and_accounts::interface::http::build_router;
use serde_json::Value;
use tower::ServiceExt;

const ADMIN: &str = "a1@yimall.co";
const ANA: &str = "ana@yimall.co";
const DAY: i64 = 86_400;

/// `Bearer <sub>` authenticates as that administrator.
struct BySub;

#[async_trait]
impl AdminAuthenticator for BySub {
	async fn authenticate(
		&self,
		authorization: Option<&str>,
	) -> Result<AdminIdentity, AdminAuthError> {
		match authorization.and_then(|value| value.strip_prefix("Bearer ")) {
			Some(sub) => Ok(AdminIdentity::new(AdministratorId::parse(sub).unwrap())),
			None => Err(AdminAuthError::Unauthenticated),
		}
	}
}

async fn seed(h: &Harness, email: &str, state: AccountState, role: AdminRole) -> AccountId {
	h.seed_credentials(email, PASSWORD, state, role)
		.await
		.id()
		.clone()
}

async fn admin(h: &Harness) -> AccountId {
	seed(h, ADMIN, AccountState::Active, AdminRole::Granted).await
}

async fn ana(h: &Harness, state: AccountState) -> AccountId {
	seed(h, ANA, state, AdminRole::NotGranted).await
}

async fn call(h: &Harness, by: &str, method: Method, path: &str) -> (StatusCode, Value) {
	let mut request = Request::builder()
		.method(method)
		.uri(format!("/admin/accounts/{path}"));
	if !by.is_empty() {
		request = request.header(header::AUTHORIZATION, format!("Bearer {by}"));
	}
	let response = build_router(h.adapters.http_state())
		.oneshot(request.body(Body::empty()).unwrap())
		.await
		.unwrap();
	let status = response.status();
	let bytes = response.into_body().collect().await.unwrap().to_bytes();
	(
		status,
		serde_json::from_slice(&bytes).unwrap_or(Value::Null),
	)
}

#[derive(Clone, Copy, Debug)]
enum Do {
	Deactivate,
	Reactivate,
	Delete,
	Cancel,
}

async fn act(h: &Harness, by: &AccountId, sub: &AccountId, what: Do) -> (StatusCode, Value) {
	let (method, path) = match what {
		Do::Deactivate => (Method::POST, format!("{}/deactivate", sub.as_str())),
		Do::Reactivate => (Method::POST, format!("{}/reactivate", sub.as_str())),
		Do::Cancel => (Method::POST, format!("{}/cancel-deletion", sub.as_str())),
		Do::Delete => (Method::DELETE, sub.as_str().to_owned()),
	};
	call(h, by.as_str(), method, &path).await
}

/// The action is accepted and the answer tells the new state.
async fn done(h: &Harness, by: &AccountId, sub: &AccountId, what: Do, state: &str) -> Value {
	let (status, body) = act(h, by, sub, what).await;
	assert_eq!(status, StatusCode::OK, "{what:?}: {body}");
	assert_eq!(body["sub"], sub.as_str());
	assert_eq!(body["state"], state, "{what:?}");
	body
}

async fn refused(
	h: &Harness,
	by: &AccountId,
	sub: &AccountId,
	what: Do,
	status: StatusCode,
	error: &str,
) {
	let (found, body) = act(h, by, sub, what).await;
	assert_eq!(
		(found, body["error"].as_str()),
		(status, Some(error)),
		"{what:?}"
	);
}

async fn state_of(h: &Harness, email: &str) -> Option<AccountState> {
	h.account(email).await.map(|account| account.state())
}

/// The kinds of the audit about the lifecycle, the oldest first.
async fn audited(h: &Harness, sub: &AccountId) -> Vec<(String, String)> {
	let mut events: Vec<_> = h
		.adapters
		.audit_queries
		.search(
			&AuditEventFilter {
				subject: Some(sub.clone()),
				..AuditEventFilter::default()
			},
			1,
		)
		.await
		.unwrap()
		.events
		.into_iter()
		.map(|event| {
			(
				event.kind().as_str().to_owned(),
				event.actor().kind_name().to_owned(),
			)
		})
		.filter(|(kind, _)| kind != "credentials_rejected" && kind != "credentials_verified")
		.collect();
	events.reverse();
	events
}

async fn published(h: &Harness) -> Vec<String> {
	h.adapters
		.outbox
		.pending()
		.await
		.unwrap()
		.into_iter()
		.map(|pending| pending.message.event_type)
		.collect()
}

fn kinds(events: &[(String, String)]) -> Vec<&str> {
	events.iter().map(|(kind, _)| kind.as_str()).collect()
}

/// What was emailed to Ana.
fn notices(h: &Harness) -> Vec<&'static str> {
	h.mail
		.sent()
		.into_iter()
		.filter(|message| message.recipient.as_str() == ANA)
		.map(|message| match message.content {
			EmailContent::AccountDeactivatedNotice => "deactivated",
			EmailContent::AccountReactivatedNotice => "reactivated",
			EmailContent::AccountDeletionNotice { .. } => "deletion",
			_ => "other",
		})
		.collect()
}

mod flows {
	use super::*;

	// @FR-075 @FR-076 @FR-079 @FR-073 @FR-107
	pub async fn an_account_is_deactivated_and_reactivated(h: Harness) {
		let by = admin(&h).await;
		let sub = ana(&h, AccountState::Active).await;
		done(&h, &by, &sub, Do::Deactivate, "deactivated").await;
		assert_eq!(state_of(&h, ANA).await, Some(AccountState::Deactivated));
		done(&h, &by, &sub, Do::Reactivate, "active").await;
		assert_eq!(state_of(&h, ANA).await, Some(AccountState::Active));
		assert_eq!(notices(&h), ["deactivated", "reactivated"]);
		let events = audited(&h, &sub).await;
		assert_eq!(
			kinds(&events),
			["account_deactivated", "account_reactivated"]
		);
		assert!(events.iter().all(|(_, actor)| actor == "administrator"));
		assert_eq!(published(&h).await, kinds(&events));
	}

	// @FR-077 @FR-078 @FR-079 @BR-014: 30 days, a notice without a link and
	// back to the state before
	pub async fn a_deletion_is_canceled_back_to_the_previous_state(h: Harness) {
		let by = admin(&h).await;
		let sub = ana(&h, AccountState::Active).await;
		for (previous, name) in [
			(AccountState::Active, "active"),
			(AccountState::Deactivated, "deactivated"),
		] {
			if previous == AccountState::Deactivated {
				done(&h, &by, &sub, Do::Deactivate, "deactivated").await;
			}
			let body = done(&h, &by, &sub, Do::Delete, "pending_deletion").await;
			assert_eq!(body["deletion_due_at"], T0 + 30 * DAY);
			assert_eq!(state_of(&h, ANA).await, Some(AccountState::PendingDeletion));
			let body = done(&h, &by, &sub, Do::Cancel, name).await;
			assert_eq!(body["deletion_due_at"], Value::Null);
			assert_eq!(state_of(&h, ANA).await, Some(previous));
		}
		// @FR-107: the event tells what the account went back to
		let told: Vec<_> = h
			.adapters
			.outbox
			.pending()
			.await
			.unwrap()
			.into_iter()
			.filter(|pending| pending.message.event_type == "account_deletion_canceled")
			.map(|pending| pending.message.payload["account_state"].clone())
			.collect();
		assert_eq!(told, ["activa", "desactivada"]);
		assert_eq!(notices(&h), ["deletion", "deactivated", "deletion"]);
		assert_eq!(
			kinds(&audited(&h, &sub).await),
			[
				"account_deletion_requested",
				"account_deletion_canceled",
				"account_deactivated",
				"account_deletion_requested",
				"account_deletion_canceled",
			]
		);
	}

	// @FR-093 @BR-030: nothing changes, is audited or is emailed
	pub async fn a_transition_the_state_does_not_allow_is_refused(h: Harness) {
		let by = admin(&h).await;
		for (state, refusals) in [
			(AccountState::Active, vec![Do::Reactivate, Do::Cancel]),
			(AccountState::Deactivated, vec![Do::Deactivate, Do::Cancel]),
			(
				AccountState::Pending,
				vec![Do::Deactivate, Do::Reactivate, Do::Cancel],
			),
			(
				AccountState::PendingDeletion,
				vec![Do::Deactivate, Do::Reactivate, Do::Delete],
			),
		] {
			let email = format!("{}@yimall.co", state.as_str().replace('_', "-"));
			let sub = seed(&h, &email, state, AdminRole::NotGranted).await;
			for what in refusals {
				refused(
					&h,
					&by,
					&sub,
					what,
					StatusCode::CONFLICT,
					"invalid_state_transition",
				)
				.await;
			}
			assert_eq!(state_of(&h, &email).await, Some(state));
			assert!(audited(&h, &sub).await.is_empty());
		}
		assert!(published(&h).await.is_empty());
		assert!(h.mail.sent().is_empty());
	}

	// @FR-091 @FR-092 @FR-063
	pub async fn who_asks_and_about_whom_is_checked_first(h: Harness) {
		let by = admin(&h).await;
		let unknown = AccountId::generate().unwrap();
		for what in [Do::Deactivate, Do::Reactivate, Do::Delete, Do::Cancel] {
			refused(&h, &by, &unknown, what, StatusCode::NOT_FOUND, "not_found").await;
		}
		let (status, body) = call(&h, by.as_str(), Method::POST, "x/deactivate").await;
		assert_eq!(
			(status, body["error"].as_str()),
			(StatusCode::BAD_REQUEST, Some("invalid_request"))
		);
		let (status, body) = call(&h, "", Method::DELETE, "x").await;
		assert_eq!(
			(status, body["error"].as_str()),
			(StatusCode::UNAUTHORIZED, Some("unauthenticated"))
		);
	}

	// @FR-094 @FR-079 @BR-028: a pending account is erased at once, silently
	pub async fn a_pending_account_is_erased_at_once(h: Harness) {
		let by = admin(&h).await;
		h.register(ANA, Some("ana"), "203.0.113.5").await.unwrap();
		let sub = h.account(ANA).await.unwrap().id().clone();
		let sent = h.mail.sent().len();
		let body = done(&h, &by, &sub, Do::Delete, "deleted").await;
		assert_eq!(body["deletion_due_at"], Value::Null);
		assert_eq!(state_of(&h, ANA).await, None);
		assert_eq!(h.mail.sent().len(), sent, "no notice");
		assert_eq!(audited(&h, &sub).await.last().unwrap().0, "account_deleted");
		refused(
			&h,
			&by,
			&sub,
			Do::Reactivate,
			StatusCode::NOT_FOUND,
			"not_found",
		)
		.await;
		// @FR-087 @FR-035: the address and the alias are free, for another sub.
		h.register(ANA, Some("ana"), "203.0.113.5").await.unwrap();
		assert_ne!(h.account(ANA).await.unwrap().id(), &sub);
	}

	// @FR-034 @FR-087 @BR-023: when the grace ends, not before
	pub async fn the_data_are_erased_when_the_grace_ends(h: Harness) {
		let by = admin(&h).await;
		let account = h
			.seed(
				ANA,
				Some("ana.gomez"),
				AccountState::Active,
				AccountOrigin::SelfRegistration,
			)
			.await;
		let sub = account.id().clone();
		h.adapters.store_email_factor().execute(&sub).await.unwrap();
		h.adapters
			.generate_backup_codes()
			.execute(&sub)
			.await
			.unwrap();
		done(&h, &by, &sub, Do::Delete, "pending_deletion").await;
		let erase = h.adapters.erase_due_accounts();

		h.advance(30 * DAY - 1);
		assert_eq!(erase.run_once().await.unwrap(), 0);
		assert!(
			h.register("otra@yimall.co", Some("ana.gomez"), "203.0.113.5")
				.await
				.is_err(),
			"the alias stays taken during the grace"
		);

		h.advance(1);
		// The grace is over: too late to cancel, erased or not.
		refused(
			&h,
			&by,
			&sub,
			Do::Cancel,
			StatusCode::CONFLICT,
			"invalid_state_transition",
		)
		.await;
		assert_eq!(erase.run_once().await.unwrap(), 1);
		assert_eq!(erase.run_once().await.unwrap(), 0, "only once");

		assert_eq!(state_of(&h, ANA).await, None);
		assert!(
			h.adapters
				.query_account()
				.execute(&sub)
				.await
				.unwrap()
				.is_none()
		);
		let mut tx = h.unit_of_work.begin().await.unwrap();
		let kept = tx.accounts().find_erased(&sub).await.unwrap().unwrap();
		assert_eq!(kept.terms(), account.terms());
		assert!(
			tx.second_factors()
				.find(&sub, FactorKind::Email)
				.await
				.unwrap()
				.is_none()
		);
		assert!(tx.backup_codes().find(&sub).await.unwrap().is_none());
		drop(tx);
		assert_eq!(
			audited(&h, &sub).await.last().unwrap(),
			&("account_deleted".to_owned(), "system".to_owned())
		);
		assert!(published(&h).await.contains(&"account_deleted".to_owned()));
		assert!(matches!(
			h.credentials
				.execute(ANA, &SecretText::new(PASSWORD))
				.await
				.unwrap(),
			CredentialsOutcome::Rejected
		));
		h.register(ANA, Some("ana.gomez"), "203.0.113.5")
			.await
			.unwrap();
		assert_ne!(h.account(ANA).await.unwrap().id(), &sub);
	}

	// @FR-067 @FR-068 @FR-104
	pub async fn an_administrator_is_removed_only_by_another_one(h: Harness) {
		let a1 = admin(&h).await;
		let a2 = seed(&h, ANA, AccountState::Active, AdminRole::Granted).await;
		for what in [Do::Deactivate, Do::Delete] {
			refused(&h, &a1, &a1, what, StatusCode::CONFLICT, "conflict").await;
		}
		for (down, up, state) in [
			(Do::Deactivate, Do::Reactivate, "deactivated"),
			(Do::Delete, Do::Cancel, "pending_deletion"),
		] {
			done(&h, &a1, &a2, down, state).await;
			let account = h.account(ANA).await.unwrap();
			assert!(account.admin_role().is_granted(), "keeps the role");
			assert!(!account.administrator_standing().is_active_administrator());
			done(&h, &a1, &a2, up, "active").await;
			let account = h.account(ANA).await.unwrap();
			assert!(account.administrator_standing().is_active_administrator());
		}
	}

	// @FR-067: two administrators remove each other at once
	pub async fn of_two_mutual_removals_only_one_applies(h: Harness) {
		let a1 = admin(&h).await;
		let a2 = seed(&h, ANA, AccountState::Active, AdminRole::Granted).await;
		let (first, second) = tokio::join!(
			act(&h, &a1, &a2, Do::Deactivate),
			act(&h, &a2, &a1, Do::Delete)
		);
		let mut answers = [first.0, second.0];
		answers.sort();
		assert_eq!(answers, [StatusCode::OK, StatusCode::CONFLICT]);
		let active = [ADMIN, ANA].map(|email| state_of(&h, email));
		let [one, other] = active;
		assert!(
			(one.await == Some(AccountState::Active)) ^ (other.await == Some(AccountState::Active))
		);
	}

	// @FR-081 @BR-032: the change stays, the failure is audited
	pub async fn a_notice_that_fails_does_not_undo_the_change(h: Harness) {
		let by = admin(&h).await;
		let sub = ana(&h, AccountState::Active).await;
		h.fail_sends.store(true, Ordering::SeqCst);
		done(&h, &by, &sub, Do::Deactivate, "deactivated").await;
		assert_eq!(
			kinds(&audited(&h, &sub).await),
			["account_deactivated", "account_notice_failed"]
		);
		assert_eq!(published(&h).await, ["account_deactivated"]);
	}
}

fn harness(h: Harness) -> Harness {
	let uow = h.unit_of_work.clone();
	let mut adapters = h.adapters.clone();
	adapters.admin_authenticator = Arc::new(BySub);
	Harness::from_adapters(adapters, uow)
}

macro_rules! flow_tests {
	($($name:ident),+ $(,)?) => {
		mod memory {
			use super::*;
			$(
				#[tokio::test(flavor = "multi_thread")]
				async fn $name() {
					let backend = MemoryBackend::new();
					let h = Harness::from_adapters(backend.adapters(), backend.uow());
					flows::$name(harness(h)).await;
				}
			)+
		}

		mod postgres {
			use super::*;
			$(
				#[tokio::test(flavor = "multi_thread")]
				async fn $name() {
					let Some(backend) = PgBackend::connect_or_skip(stringify!($name)).await else {
						return;
					};
					let h = Harness::from_adapters(backend.adapters(), backend.uow());
					flows::$name(harness(h)).await;
				}
			)+
		}
	};
}

flow_tests!(
	an_account_is_deactivated_and_reactivated,
	a_deletion_is_canceled_back_to_the_previous_state,
	a_transition_the_state_does_not_allow_is_refused,
	who_asks_and_about_whom_is_checked_first,
	a_pending_account_is_erased_at_once,
	the_data_are_erased_when_the_grace_ends,
	an_administrator_is_removed_only_by_another_one,
	of_two_mutual_removals_only_one_applies,
	a_notice_that_fails_does_not_undo_the_change,
);
