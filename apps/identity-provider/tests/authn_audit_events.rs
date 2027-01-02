//! Audit events of `authentication` (US-013: FR-085, FR-086, FR-106, BR-034,
//! decision 3): the real use cases over memory and, with `TEST_DATABASE_URL`,
//! over PostgreSQL. Each fact leaves its event in the local trail and, if it is
//! one of the published ones, in the outbox, all in the transaction of the
//! change; refused TOTP and password stay local (identity publishes them).

#[allow(dead_code)]
#[path = "authn_storage_contract/backends.rs"]
mod backends;
#[allow(dead_code)]
#[path = "authn_storage_contract/harness.rs"]
mod harness;

use std::sync::Arc;
use std::sync::atomic::{AtomicU8, AtomicUsize, Ordering};
use std::time::Duration;

use async_trait::async_trait;
use backends::{MemoryBackend, PgBackend, Stores};
use harness::{ANA, ANA_PASSWORD, ENROLL_CODE, FakeState, FlowHarness, IP, T0, TOTP_CODE};
use identity_provider::authentication::application::ports::{
	AUDIT_PAGE_SIZE, AuditEventFilter, FactorKind, Transaction, UnitOfWork,
};
use identity_provider::authentication::application::{
	CodeCommand, LoginError, LoginOutcome, NextStep, PasswordCommand, RecoveryRequest,
	SecondFactorKind, StepError,
};
use identity_provider::authentication::domain::{
	Acr, AuditKind, AuditRepository, AuthnAuditEvent, BrowserId, EmailCodeRepository,
	KnownBrowserRepository, LoginAttemptRepository, PendingLoginRepository, RecoveryRepository,
	RequestContext, SecretText, SessionRepository, SourceIp,
};
use identity_provider::outbox::{OutboxWriter, PendingMessage};
use identity_provider::shared_kernel::DomainError;

const EVA: &str = "eva@yimall.co";
const EVA_PASSWORD: &str = "Ruta#2026x";

macro_rules! flow_tests {
	($($name:ident),+ $(,)?) => {
		mod memory {
			use super::*;
			$(
				#[tokio::test(flavor = "multi_thread")]
				async fn $name() {
					let backend = MemoryBackend::new();
					super::$name(FlowHarness::new(backend.stores())).await;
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
					super::$name(FlowHarness::new(backend.stores())).await;
				}
			)+
		}
	};
}

flow_tests!(
	a_login_leaves_a_published_event_with_the_fields_of_fr_086,
	a_refused_password_stays_local_and_the_tenth_blocks_and_publishes,
	a_refused_totp_stays_local_but_email_and_backup_codes_are_published,
	a_logout_leaves_a_published_closing_with_its_cause,
	an_overflowing_session_limit_closes_with_its_cause,
	nothing_secret_reaches_the_trail_or_the_outbox,
	the_query_pages_by_one_hundred_newest_first_and_filters,
	a_step_up_leaves_a_published_login,
	an_enrollment_publishes_the_factor_and_the_backup_codes,
	a_password_recovery_publishes_the_password_change,
);

fn browser() -> BrowserId {
	BrowserId::generate().expect("randomness")
}

fn next() -> usize {
	static NEXT: AtomicUsize = AtomicUsize::new(0);
	NEXT.fetch_add(1, Ordering::SeqCst)
}

async fn all(h: &FlowHarness) -> Vec<AuthnAuditEvent> {
	let mut out = Vec::new();
	for page in 1.. {
		let found = h
			.stores
			.audit
			.search(&AuditEventFilter::default(), page)
			.await
			.expect("search");
		out.extend(found.events);
		if !found.has_more {
			break;
		}
	}
	out
}

async fn of_kind(h: &FlowHarness, kind: AuditKind) -> Vec<AuthnAuditEvent> {
	all(h)
		.await
		.into_iter()
		.filter(|event| event.kind() == kind)
		.collect()
}

async fn outbox(h: &FlowHarness) -> Vec<PendingMessage> {
	h.stores.outbox.pending().await.expect("pending")
}

fn published(messages: &[PendingMessage], event_type: &str) -> Vec<PendingMessage> {
	messages
		.iter()
		.filter(|m| m.message.event_type == event_type)
		.cloned()
		.collect()
}

fn eva(h: &FlowHarness, factors: &[FactorKind]) {
	h.identity.add(EVA, EVA_PASSWORD, FakeState::Active, false);
	h.identity.set_factors(EVA, factors);
}

// FR-085, FR-086, FR-106
async fn a_login_leaves_a_published_event_with_the_fields_of_fr_086(h: FlowHarness) {
	let browser = browser();
	let sid = h.sign_in(ANA, ANA_PASSWORD, &browser).await;
	let events = of_kind(&h, AuditKind::LoginSucceeded).await;
	let [event] = events.as_slice() else {
		panic!("one login, one event: {events:?}");
	};
	assert_eq!(event.subject(), Some(&h.sub(ANA)));
	assert_eq!(event.sid(), Some(&sid));
	assert_eq!(event.client_id(), Some("app-web"));
	assert_eq!(event.ip().map(|ip| ip.to_string()).as_deref(), Some(IP));
	assert!(event.user_agent().is_some());
	assert_eq!(event.occurred_at().epoch_secs(), T0);
	// BR-034: the same fact, in the outbox, under the id of the event
	let messages = published(&outbox(&h).await, "login_succeeded");
	let [message] = messages.as_slice() else {
		panic!("one message: {messages:?}");
	};
	assert_eq!(
		event.source_event_id(),
		Some(message.message.event_id.as_str())
	);
	assert_eq!(message.message.payload["sub"], h.sub(ANA).as_str());
	assert_eq!(message.message.payload["sid"], sid.as_str());
	assert_eq!(message.message.payload["client_id"], "app-web");
}

// decision 3: `credentials_rejected` is identity's; the lockout is ours
async fn a_refused_password_stays_local_and_the_tenth_blocks_and_publishes(h: FlowHarness) {
	let browser = browser();
	for _ in 0..10 {
		let request = h.request(&format!("req-{}", next()), "");
		let outcome = h.login(&request, ANA, "wrong", &browser).await;
		assert!(matches!(
			outcome,
			Err(LoginError::InvalidCredentials | LoginError::Blocked { .. })
		));
	}
	let rejected = of_kind(&h, AuditKind::CredentialsRejected).await;
	assert_eq!(rejected.len(), 10);
	assert!(rejected.iter().all(|e| e.source_event_id().is_none()));
	let messages = outbox(&h).await;
	assert!(published(&messages, "credentials_rejected").is_empty());
	let blocked = of_kind(&h, AuditKind::LoginBlocked).await;
	assert_eq!(blocked.len(), 1, "one lockout, one event");
	assert_eq!(published(&messages, "login_blocked").len(), 1);
}

// FR-106: a refused email or backup code is published, a TOTP is not
async fn a_refused_totp_stays_local_but_email_and_backup_codes_are_published(h: FlowHarness) {
	eva(&h, &[FactorKind::Totp, FactorKind::Email]);
	h.identity.set_backup_codes(EVA, &["respaldo-01"]);
	let browser = browser();
	let request = h.request(&format!("req-{}", next()), "");
	let handle = h.password_step(&request, EVA, EVA_PASSWORD, &browser).await;
	let ctx = h.step(&request, &handle, &browser);
	let wrong = SecretText::new("000000");
	for kind in [
		SecondFactorKind::Totp,
		SecondFactorKind::EmailCode,
		SecondFactorKind::BackupCode,
	] {
		assert_eq!(
			h.second_factor
				.verify(&ctx, kind, &wrong)
				.await
				.unwrap_err(),
			StepError::InvalidCode
		);
	}
	let totp = of_kind(&h, AuditKind::TotpRejected).await;
	assert_eq!(totp.len(), 1);
	assert_eq!(totp[0].cause(), Some("second_factor"));
	assert!(totp[0].source_event_id().is_none());
	let email = of_kind(&h, AuditKind::EmailCodeRejected).await;
	let backup = of_kind(&h, AuditKind::BackupCodeRejected).await;
	assert_eq!((email.len(), backup.len()), (1, 1));
	let messages = outbox(&h).await;
	assert!(published(&messages, "totp_rejected").is_empty());
	assert_eq!(published(&messages, "email_code_rejected").len(), 1);
	assert_eq!(published(&messages, "backup_code_rejected").len(), 1);
	// the right code still completes, and the second factor login is audited
	h.second_factor
		.verify(&ctx, SecondFactorKind::Totp, &SecretText::new(TOTP_CODE))
		.await
		.expect("the right code");
	assert_eq!(of_kind(&h, AuditKind::LoginSucceeded).await.len(), 1);
}

// FR-085: closing with cause
async fn a_logout_leaves_a_published_closing_with_its_cause(h: FlowHarness) {
	let browser = browser();
	let sid = h.sign_in(ANA, ANA_PASSWORD, &browser).await;
	h.flow
		.confirm_logout(&h.cookies(&browser), &sid)
		.await
		.expect("logout");
	let closed = of_kind(&h, AuditKind::SessionClosed).await;
	let [event] = closed.as_slice() else {
		panic!("one closing: {closed:?}");
	};
	assert_eq!(event.cause(), Some("logout"));
	assert_eq!(event.sid(), Some(&sid));
	assert_eq!(event.subject(), Some(&h.sub(ANA)));
	assert_eq!(published(&outbox(&h).await, "session_closed").len(), 1);
}

async fn an_overflowing_session_limit_closes_with_its_cause(h: FlowHarness) {
	// an expired session found when a new one takes its slot is audited as
	// an expiration, in the same transaction as the new login
	let browser = browser();
	let sub = h.sub(ANA);
	h.seed_session(&browser, &sub, 0, false, 40 * 86_400, 40 * 86_400)
		.await;
	h.sign_in(ANA, ANA_PASSWORD, &browser).await;
	let closed = of_kind(&h, AuditKind::SessionClosed).await;
	assert!(closed.iter().all(|e| e.cause().is_some()));
	assert_eq!(of_kind(&h, AuditKind::LoginSucceeded).await.len(), 1);
}

// NFR-007
async fn nothing_secret_reaches_the_trail_or_the_outbox(h: FlowHarness) {
	let browser = browser();
	let request = h.request("req-secret", "");
	let _ = h.login(&request, ANA, "Wrong#Secret99", &browser).await;
	h.sign_in(ANA, ANA_PASSWORD, &browser).await;
	let mut dump = format!("{:?}", all(&h).await);
	for message in outbox(&h).await {
		dump.push_str(&message.message.payload.to_string());
	}
	for secret in ["Wrong#Secret99", ANA_PASSWORD, TOTP_CODE] {
		assert!(!dump.contains(secret), "leaked {secret}");
	}
}

// FR-087, BR-028
async fn the_query_pages_by_one_hundred_newest_first_and_filters(h: FlowHarness) {
	let browser = browser();
	for _ in 0..101 {
		h.advance(1);
		let request = h.request(&format!("req-{}", next()), "");
		let _ = h.login(&request, "nobody@yimall.co", "x", &browser).await;
		// stay below the lockout: a new address each time would be heavy, so
		// move the clock past the window
		h.advance(1_000);
	}
	let first = h
		.stores
		.audit
		.search(&AuditEventFilter::default(), 1)
		.await
		.unwrap();
	assert_eq!(first.events.len(), AUDIT_PAGE_SIZE);
	assert!(first.has_more);
	let times: Vec<_> = first.events.iter().map(|e| e.occurred_at()).collect();
	assert!(times.windows(2).all(|w| w[0] >= w[1]), "newest first");
	let second = h
		.stores
		.audit
		.search(&AuditEventFilter::default(), 2)
		.await
		.unwrap();
	assert_eq!(second.events.len(), 1);
	assert!(!second.has_more);
	let none = h
		.stores
		.audit
		.search(
			&AuditEventFilter {
				kind: Some(AuditKind::SessionClosed),
				..AuditEventFilter::default()
			},
			1,
		)
		.await
		.unwrap();
	assert!(none.events.is_empty());
}

/// Exactly one event of `kind`, also in the outbox under the same id.
async fn one_published(h: &FlowHarness, kind: AuditKind) -> AuthnAuditEvent {
	let events = of_kind(h, kind).await;
	let [event] = events.as_slice() else {
		panic!("one {kind:?}: {events:?}");
	};
	let messages = published(&outbox(h).await, kind.as_str());
	let [message] = messages.as_slice() else {
		panic!("one message of {kind:?}: {messages:?}");
	};
	assert_eq!(
		event.source_event_id(),
		Some(message.message.event_id.as_str())
	);
	event.clone()
}

// FR-085, FR-092: the second factor of a step-up completes an authentication
async fn a_step_up_leaves_a_published_login(h: FlowHarness) {
	let browser = browser();
	let sid = h.sign_in(ANA, ANA_PASSWORD, &browser).await;
	h.identity.set_factors(ANA, &[FactorKind::Totp]);
	h.advance(60);
	let id = h.request_with("req-step-up", |request| {
		request.acr_values = vec![Acr::Mfa];
		request.login_hint = Some(ANA.to_owned());
	});
	let Ok(NextStep::SecondFactor { pending }) = h.flow.resolve(&id, &h.cookies(&browser)).await
	else {
		panic!("a step-up");
	};
	let ctx = h.step(&id, &pending, &browser);
	h.second_factor
		.verify(&ctx, SecondFactorKind::Totp, &SecretText::new(TOTP_CODE))
		.await
		.expect("the factor steps the session up");
	let logins = of_kind(&h, AuditKind::LoginSucceeded).await;
	assert_eq!(logins.len(), 2, "the password login and the step-up");
	assert!(logins.iter().all(|e| e.sid() == Some(&sid)));
	assert_eq!(published(&outbox(&h).await, "login_succeeded").len(), 2);
}

// FR-085, FR-106: factor enrolled and backup codes issued
async fn an_enrollment_publishes_the_factor_and_the_backup_codes(h: FlowHarness) {
	let browser = browser();
	let request = h.request_with("req-enroll", |r| r.acr_values = vec![Acr::Mfa]);
	let Ok(LoginOutcome::EnrollmentRequired { pending }) =
		h.login(&request, ANA, ANA_PASSWORD, &browser).await
	else {
		panic!("an enrollment");
	};
	let ctx = h.step(&request, &pending, &browser);
	h.second_factor.begin_totp(&ctx).await.expect("begin");
	h.second_factor
		.confirm_enrollment(&ctx, FactorKind::Totp, &SecretText::new(ENROLL_CODE))
		.await
		.expect("enrolled");
	let factor = one_published(&h, AuditKind::FactorEnrolled).await;
	assert_eq!(factor.cause(), Some("totp"));
	assert_eq!(factor.subject(), Some(&h.sub(ANA)));
	let codes = one_published(&h, AuditKind::BackupCodesIssued).await;
	assert_eq!(codes.subject(), Some(&h.sub(ANA)));
}

// FR-085, FR-106: the recovery publishes the password change
async fn a_password_recovery_publishes_the_password_change(h: FlowHarness) {
	let browser = browser();
	let request = h.request("req-recovery", "");
	let context = RequestContext::none().with_ip(SourceIp::new(IP.parse().expect("ip")));
	h.recovery
		.request_code(RecoveryRequest {
			request_id: request.clone(),
			identifier: ANA.to_owned(),
			context: context.clone(),
		})
		.await
		.expect("code requested");
	h.recovery.finish_deliveries().await;
	let started = h
		.recovery
		.verify_code(CodeCommand {
			request_id: request.clone(),
			identifier: ANA.to_owned(),
			code: SecretText::new(h.last_code(ANA)),
			browser: browser.hash(),
			context,
		})
		.await
		.expect("the code is right");
	let ctx = h.recovery_step(&request, &started.handle, &browser);
	h.recovery
		.set_password(
			&ctx,
			PasswordCommand {
				password: SecretText::new("Camion#2027"),
				close_session: None,
			},
		)
		.await
		.expect("changed");
	let changed = one_published(&h, AuditKind::PasswordChanged).await;
	assert_eq!(changed.subject(), Some(&h.sub(ANA)));
}

const HEALTHY: u8 = 0;
const REJECT_AUDITED: u8 = 1;
const REJECT_UNAUDITED: u8 = 2;

/// A unit of work that rejects the commit of the transactions that did (or did
/// not) write in the audit trail, according to `mode`.
struct RejectingUnitOfWork {
	inner: Arc<dyn UnitOfWork>,
	mode: Arc<AtomicU8>,
}

struct RejectingTransaction<'a> {
	inner: Box<dyn Transaction + 'a>,
	mode: Arc<AtomicU8>,
	audited: bool,
}

#[async_trait]
impl UnitOfWork for RejectingUnitOfWork {
	async fn begin(&self) -> Result<Box<dyn Transaction + '_>, DomainError> {
		Ok(Box::new(RejectingTransaction {
			inner: self.inner.begin().await?,
			mode: Arc::clone(&self.mode),
			audited: false,
		}))
	}
}

#[async_trait]
impl Transaction for RejectingTransaction<'_> {
	fn sessions(&mut self) -> &mut dyn SessionRepository {
		self.inner.sessions()
	}
	fn known_browsers(&mut self) -> &mut dyn KnownBrowserRepository {
		self.inner.known_browsers()
	}
	fn login_attempts(&mut self) -> &mut dyn LoginAttemptRepository {
		self.inner.login_attempts()
	}
	fn pending_logins(&mut self) -> &mut dyn PendingLoginRepository {
		self.inner.pending_logins()
	}
	fn recoveries(&mut self) -> &mut dyn RecoveryRepository {
		self.inner.recoveries()
	}
	fn email_codes(&mut self) -> &mut dyn EmailCodeRepository {
		self.inner.email_codes()
	}
	fn audit(&mut self) -> &mut dyn AuditRepository {
		self.audited = true;
		self.inner.audit()
	}
	fn outbox(&mut self) -> &mut dyn OutboxWriter {
		self.inner.outbox()
	}
	async fn commit(self: Box<Self>) -> Result<(), DomainError> {
		let rejected = match self.mode.load(Ordering::SeqCst) {
			REJECT_AUDITED => self.audited,
			REJECT_UNAUDITED => !self.audited,
			_ => false,
		};
		if rejected {
			return Err(DomainError::unavailable("commit rejected by the test"));
		}
		self.inner.commit().await
	}
}

/// Whatever commit fails, the session is closed if and only if its closing was
/// audited and published.
async fn a_logout_closes_and_audits_atomically(stores: Stores, rejected: u8) {
	let mode = Arc::new(AtomicU8::new(HEALTHY));
	let mut stores = stores;
	stores.uow = Arc::new(RejectingUnitOfWork {
		inner: Arc::clone(&stores.uow),
		mode: Arc::clone(&mode),
	});
	let h = FlowHarness::new(stores);
	let browser = browser();
	let sid = h.sign_in(ANA, ANA_PASSWORD, &browser).await;
	mode.store(rejected, Ordering::SeqCst);
	let cookies = h.cookies(&browser);
	let _ = tokio::time::timeout(
		Duration::from_secs(10),
		h.flow.confirm_logout(&cookies, &sid),
	)
	.await
	.expect("the logout must not wait for a second transaction");
	mode.store(HEALTHY, Ordering::SeqCst);
	let closed = h
		.stores
		.queries
		.valid_sessions_of_cookies(&cookies, h.now())
		.await
		.expect("sessions")
		.is_empty();
	let audited = of_kind(&h, AuditKind::SessionClosed).await.len();
	let sent = published(&outbox(&h).await, "session_closed").len();
	assert_eq!((audited, sent), (usize::from(closed), usize::from(closed)));
	assert_eq!(closed, rejected == REJECT_UNAUDITED);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_logout_is_atomic_with_its_audit_in_memory() {
	for rejected in [REJECT_AUDITED, REJECT_UNAUDITED] {
		a_logout_closes_and_audits_atomically(MemoryBackend::new().stores(), rejected).await;
	}
}

#[tokio::test(flavor = "multi_thread")]
async fn a_logout_is_atomic_with_its_audit_in_postgres() {
	for rejected in [REJECT_AUDITED, REJECT_UNAUDITED] {
		let Some(backend) = PgBackend::connect_or_skip("a_logout_is_atomic").await else {
			return;
		};
		a_logout_closes_and_audits_atomically(backend.stores(), rejected).await;
	}
}

// FR-106, BR-034: the audit and the outbox commit with the state, or not at all
#[tokio::test(flavor = "multi_thread")]
async fn a_failed_commit_leaves_no_session_no_audit_and_no_event() {
	let backend = MemoryBackend::new();
	let h = FlowHarness::new(backend.stores());
	let browser = browser();
	backend.store().fail_next_commit();
	let request = h.request("req-fail", "");
	let outcome = h.login(&request, ANA, ANA_PASSWORD, &browser).await;
	assert!(outcome.is_err());
	assert!(all(&h).await.is_empty());
	assert!(outbox(&h).await.is_empty());
}

// BR-034: the closing and its event commit with the session, or not at all
#[tokio::test(flavor = "multi_thread")]
async fn a_failed_logout_commit_leaves_no_closing_event() {
	let backend = MemoryBackend::new();
	let h = FlowHarness::new(backend.stores());
	let browser = browser();
	let sid = h.sign_in(ANA, ANA_PASSWORD, &browser).await;
	backend.store().fail_next_commit();
	assert!(
		h.flow
			.confirm_logout(&h.cookies(&browser), &sid)
			.await
			.is_err()
	);
	assert!(of_kind(&h, AuditKind::SessionClosed).await.is_empty());
	assert!(published(&outbox(&h).await, "session_closed").is_empty());
}
