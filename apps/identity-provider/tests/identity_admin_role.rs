//! The `admin` role of an account and the first administrator (US-018: FR-065
//! to FR-068, FR-103, FR-104; FR-091, FR-092, BR-022, BR-023, BR-030; audit
//! and outbox, FR-073 and FR-107). Run always against memory and, with
//! `TEST_DATABASE_URL`, against PostgreSQL.

#[allow(dead_code)]
#[path = "identity_storage_contract/backends.rs"]
mod backends;
#[path = "identity_storage_contract/harness.rs"]
mod harness;

use std::sync::Arc;

use async_trait::async_trait;
use axum::body::Body;
use axum::http::{Method, Request, StatusCode, header};
use backends::{MemoryBackend, PgBackend};
use harness::{Harness, PASSWORD};
use http_body_util::BodyExt;
use identity_provider::identity_and_accounts::application::FirstAdministratorError;
use identity_provider::identity_and_accounts::application::ports::{
	AdminAuthError, AdminAuthenticator, AdminIdentity, AuditEventFilter,
};
use identity_provider::identity_and_accounts::domain::{
	AccountAuditEvent, AccountId, AccountState, AdminRole, AdministratorId, AuditActor,
};
use identity_provider::identity_and_accounts::interface::http::build_router;
use serde_json::Value;
use tower::ServiceExt;

const A1: &str = "a1@yimall.co";
const A2: &str = "a2@yimall.co";
const U42: &str = "u42@yimall.co";

/// `Bearer <sub>` authenticates as that administrator.
struct BySub;

#[async_trait]
impl AdminAuthenticator for BySub {
	async fn authenticate(
		&self,
		authorization: Option<&str>,
	) -> Result<AdminIdentity, AdminAuthError> {
		match authorization.and_then(|value| value.strip_prefix("Bearer ")) {
			None => Err(AdminAuthError::Unauthenticated),
			Some("pwd") => Err(AdminAuthError::InsufficientUserAuthentication),
			Some("user") => Err(AdminAuthError::Forbidden),
			Some(sub) => Ok(AdminIdentity::new(AdministratorId::parse(sub).unwrap())),
		}
	}
}

async fn seed(h: &Harness, email: &str, state: AccountState, role: AdminRole) -> AccountId {
	h.seed_credentials(email, PASSWORD, state, role)
		.await
		.id()
		.clone()
}

async fn admin(h: &Harness, email: &str) -> AccountId {
	seed(h, email, AccountState::Active, AdminRole::Granted).await
}

async fn user(h: &Harness, email: &str) -> AccountId {
	seed(h, email, AccountState::Active, AdminRole::NotGranted).await
}

async fn has_role(h: &Harness, email: &str) -> bool {
	h.account(email).await.unwrap().admin_role().is_granted()
}

/// Status and `error` of the answer. An empty `token` sends no credential.
async fn call(h: &Harness, method: Method, token: &str, sub: &str) -> (StatusCode, String) {
	let mut request = Request::builder()
		.method(method)
		.uri(format!("/admin/accounts/{sub}/admin-role"));
	if !token.is_empty() {
		request = request.header(header::AUTHORIZATION, format!("Bearer {token}"));
	}
	let request = request.body(Body::empty()).unwrap();
	let response = build_router(h.adapters.http_state())
		.oneshot(request)
		.await
		.unwrap();
	let status = response.status();
	assert_eq!(response.headers()[header::CACHE_CONTROL], "no-store");
	let bytes = response.into_body().collect().await.unwrap().to_bytes();
	let body: Value = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
	(status, body["error"].as_str().unwrap_or("").to_owned())
}

async fn grant(h: &Harness, by: &AccountId, to: &AccountId) -> (StatusCode, String) {
	call(h, Method::PUT, by.as_str(), to.as_str()).await
}

async fn revoke(h: &Harness, by: &AccountId, to: &AccountId) -> (StatusCode, String) {
	call(h, Method::DELETE, by.as_str(), to.as_str()).await
}

fn done() -> (StatusCode, String) {
	(StatusCode::NO_CONTENT, String::new())
}

fn conflict(error: &str) -> (StatusCode, String) {
	(StatusCode::CONFLICT, error.to_owned())
}

/// The role events of the audit, the oldest first.
async fn audit(h: &Harness) -> Vec<AccountAuditEvent> {
	let mut events: Vec<_> = h
		.adapters
		.audit_queries
		.search(&AuditEventFilter::default(), 1)
		.await
		.unwrap()
		.events
		.into_iter()
		.filter(|event| event.kind().as_str().starts_with("admin_role_"))
		.collect();
	events.reverse();
	events
}

mod flows {
	use super::*;

	// @FR-066 @FR-073 @FR-107
	pub async fn an_administrator_grants_and_revokes_the_role_of_another_account(h: Harness) {
		let (a1, a2) = (admin(&h, A1).await, admin(&h, A2).await);
		let u42 = user(&h, U42).await;
		assert_eq!(grant(&h, &a1, &u42).await, done());
		assert!(has_role(&h, U42).await);
		assert_eq!(revoke(&h, &a1, &a2).await, done());
		assert!(!has_role(&h, A2).await);

		let by_a1 = AuditActor::Administrator(AdministratorId::parse(a1.as_str()).unwrap());
		let events = audit(&h).await;
		let seen: Vec<_> = events
			.iter()
			.map(|event| {
				(
					event.kind().as_str(),
					event.subject().unwrap(),
					event.actor(),
				)
			})
			.collect();
		assert_eq!(
			seen,
			[
				("admin_role_granted", &u42, &by_a1),
				("admin_role_revoked", &a2, &by_a1),
			]
		);
		let published: Vec<_> = h
			.adapters
			.outbox
			.pending()
			.await
			.unwrap()
			.into_iter()
			.map(|pending| (pending.message.event_type, pending.message.aggregate_id))
			.collect();
		assert_eq!(
			published,
			[
				("admin_role_granted".to_owned(), u42.as_str().to_owned()),
				("admin_role_revoked".to_owned(), a2.as_str().to_owned()),
			]
		);
		assert!(events.iter().all(|event| event.source_event_id().is_some()));
	}

	// Repeating an operation answers the same and leaves no second event
	pub async fn a_repeated_operation_changes_nothing(h: Harness) {
		let a1 = admin(&h, A1).await;
		let u42 = user(&h, U42).await;
		assert_eq!(revoke(&h, &a1, &u42).await, done());
		assert!(audit(&h).await.is_empty());
		for _ in 0..2 {
			assert_eq!(grant(&h, &a1, &u42).await, done());
		}
		assert_eq!(audit(&h).await.len(), 1);
	}

	// @FR-103: and a role an inactive account keeps (FR-104) stays as it is
	pub async fn the_role_of_an_account_that_is_not_active_does_not_change(h: Harness) {
		let a1 = admin(&h, A1).await;
		for (email, state) in [
			("pendiente@yimall.co", AccountState::Pending),
			("desactivada@yimall.co", AccountState::Deactivated),
			("borrado@yimall.co", AccountState::PendingDeletion),
		] {
			let sub = seed(&h, email, state, AdminRole::NotGranted).await;
			assert_eq!(
				grant(&h, &a1, &sub).await,
				conflict("invalid_state_transition"),
				"{email}"
			);
			assert!(!has_role(&h, email).await, "{email}");
		}
		let kept = seed(&h, A2, AccountState::Deactivated, AdminRole::Granted).await;
		assert_eq!(
			revoke(&h, &a1, &kept).await,
			conflict("invalid_state_transition")
		);
		assert!(has_role(&h, A2).await);
		assert!(audit(&h).await.is_empty());
	}

	// @FR-068
	pub async fn nobody_revokes_their_own_role(h: Harness) {
		let a1 = admin(&h, A1).await;
		admin(&h, A2).await;
		assert_eq!(revoke(&h, &a1, &a1).await, conflict("conflict"));
		assert!(has_role(&h, A1).await);
		assert!(audit(&h).await.is_empty());
	}

	// @FR-067 @FR-104: simultaneous mutual revocation; the deactivated one
	// keeps the role and does not count
	pub async fn of_two_mutual_revocations_only_one_applies(h: Harness) {
		let (a1, a2) = (admin(&h, A1).await, admin(&h, A2).await);
		seed(
			&h,
			"a3@yimall.co",
			AccountState::Deactivated,
			AdminRole::Granted,
		)
		.await;
		let (first, second) = tokio::join!(revoke(&h, &a1, &a2), revoke(&h, &a2, &a1));
		let mut answers = [first, second];
		answers.sort_by_key(|(status, _)| *status);
		assert_eq!(answers, [done(), conflict("conflict")]);
		assert!(
			has_role(&h, A1).await ^ has_role(&h, A2).await,
			"one active administrator remains"
		);
		assert_eq!(audit(&h).await.len(), 1);
	}

	// @FR-091 @FR-092
	pub async fn a_malformed_or_missing_account_is_told_apart(h: Harness) {
		let a1 = admin(&h, A1).await;
		let deleted = seed(
			&h,
			"borrada@yimall.co",
			AccountState::Deleted,
			AdminRole::NotGranted,
		)
		.await;
		let unknown = AccountId::generate().unwrap();
		for method in [Method::PUT, Method::DELETE] {
			for sub in [&deleted, &unknown] {
				assert_eq!(
					call(&h, method.clone(), a1.as_str(), sub.as_str()).await,
					(StatusCode::NOT_FOUND, "not_found".to_owned())
				);
			}
			assert_eq!(
				call(&h, method, a1.as_str(), "not-a-sub").await,
				(StatusCode::BAD_REQUEST, "invalid_request".to_owned())
			);
		}
	}

	// @FR-063 @FR-064 @FR-090: refused before looking at anything else
	pub async fn without_an_administrator_nothing_runs(h: Harness) {
		let u42 = user(&h, U42).await;
		for (token, status, error) in [
			("", StatusCode::UNAUTHORIZED, "unauthenticated"),
			(
				"pwd",
				StatusCode::UNAUTHORIZED,
				"insufficient_user_authentication",
			),
			("user", StatusCode::FORBIDDEN, "forbidden"),
		] {
			for sub in [u42.as_str(), "not-a-sub"] {
				assert_eq!(
					call(&h, Method::PUT, token, sub).await,
					(status, error.to_owned())
				);
			}
		}
		assert!(!has_role(&h, U42).await);
	}

	// @FR-062: whoever lost the role after being authenticated, while the
	// request waited, neither recovers it nor changes the one of others
	pub async fn an_administrator_that_lost_the_role_changes_nothing(h: Harness) {
		admin(&h, A1).await;
		let a2 = admin(&h, A2).await;
		let former = user(&h, U42).await;
		let forbidden = (StatusCode::FORBIDDEN, "forbidden".to_owned());
		assert_eq!(grant(&h, &former, &former).await, forbidden);
		assert_eq!(revoke(&h, &former, &a2).await, forbidden);
		assert!(!has_role(&h, U42).await);
		assert!(has_role(&h, A2).await);
		assert!(audit(&h).await.is_empty());
	}

	// @FR-065 @BR-022
	pub async fn the_operator_defines_the_first_administrator(h: Harness) {
		let u42 = user(&h, U42).await;
		let define = h.adapters.define_first_administrator();
		assert_eq!(define.execute(" U42@Yimall.co ").await.unwrap(), u42);
		assert!(has_role(&h, U42).await);
		let events = audit(&h).await;
		assert_eq!(events.len(), 1);
		assert_eq!(events[0].kind().as_str(), "admin_role_granted");
		assert_eq!(events[0].actor(), &AuditActor::System);
		assert_eq!(h.adapters.outbox.pending().await.unwrap().len(), 1);
	}

	// Only without any administrator, also counting the ones that keep the
	// role while inactive
	pub async fn a_second_first_administrator_is_refused(h: Harness) {
		seed(&h, A1, AccountState::Deactivated, AdminRole::Granted).await;
		user(&h, U42).await;
		assert!(matches!(
			h.adapters.define_first_administrator().execute(U42).await,
			Err(FirstAdministratorError::AlreadyDefined)
		));
		assert!(!has_role(&h, U42).await);
		assert!(audit(&h).await.is_empty());
	}

	pub async fn the_first_administrator_needs_an_active_account(h: Harness) {
		seed(&h, U42, AccountState::Pending, AdminRole::NotGranted).await;
		let define = h.adapters.define_first_administrator();
		assert!(matches!(
			define.execute(U42).await,
			Err(FirstAdministratorError::NotActive)
		));
		for unknown in ["nadie@yimall.co", "not an address"] {
			assert!(matches!(
				define.execute(unknown).await,
				Err(FirstAdministratorError::NotFound)
			));
		}
		assert!(!has_role(&h, U42).await);
	}

	pub async fn two_operators_define_a_single_first_administrator(h: Harness) {
		user(&h, A1).await;
		user(&h, A2).await;
		let define = h.adapters.define_first_administrator();
		let (first, second) = tokio::join!(define.execute(A1), define.execute(A2));
		assert!(first.is_ok() ^ second.is_ok());
		assert!(has_role(&h, A1).await ^ has_role(&h, A2).await);
	}
}

fn harness(adapters: Harness) -> Harness {
	let uow = adapters.unit_of_work.clone();
	let mut with_admins = adapters.adapters.clone();
	with_admins.admin_authenticator = Arc::new(BySub);
	Harness::from_adapters(with_admins, uow)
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
	an_administrator_grants_and_revokes_the_role_of_another_account,
	a_repeated_operation_changes_nothing,
	the_role_of_an_account_that_is_not_active_does_not_change,
	nobody_revokes_their_own_role,
	of_two_mutual_revocations_only_one_applies,
	a_malformed_or_missing_account_is_told_apart,
	without_an_administrator_nothing_runs,
	an_administrator_that_lost_the_role_changes_nothing,
	the_operator_defines_the_first_administrator,
	a_second_first_administrator_is_refused,
	the_first_administrator_needs_an_active_account,
	two_operators_define_a_single_first_administrator,
);
