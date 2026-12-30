//! Domain rules of `consent-and-grants`.

use std::collections::BTreeSet;

use identity_provider::consent_and_grants::domain::{
	Actor, AuditEvent, AuditKind, Cause, ClaimName, ClientId, ConsentOutcome, ConsentRecord, Grant,
	GrantKey, Permissions, RequestContext, RequestId, RevocationCause, Scope, Subject, UserAgent,
};
use identity_provider::shared_kernel::Timestamp;

const SUB: &str = "7d4f0c1e-3b52-4a0e-9a53-0c4b1f5f2a10";

fn at(offset: i64) -> Timestamp {
	Timestamp::from_epoch_secs(1_800_000_000 + offset)
}

fn key() -> GrantKey {
	GrantKey::new(
		Subject::parse(SUB).unwrap(),
		ClientId::parse("app-a").unwrap(),
	)
}

fn scopes(raw: &str) -> BTreeSet<Scope> {
	raw.split_whitespace()
		.map(|s| Scope::parse(s).unwrap())
		.collect()
}

fn asked(scope: &str, claims: &str) -> Permissions {
	Permissions::new(
		scopes(scope),
		claims
			.split_whitespace()
			.map(|c| ClaimName::parse(c).unwrap())
			.collect(),
	)
}

fn grant(scope: &str, claims: &str) -> Grant {
	let mut grant = Grant::open(key(), asked(scope, claims), at(0)).unwrap();
	grant.pull_events();
	grant
}

fn audited(grant: &mut Grant, actor: Actor) -> Vec<AuditEvent> {
	let context = RequestContext::default();
	grant
		.pull_events()
		.into_iter()
		.map(|event| AuditEvent::of_grant(event, actor.clone(), &context))
		.collect()
}

// FR-006, FR-016, BR-005
#[test]
fn offline_access_is_only_asked_with_prompt_consent() {
	let requested = asked("openid offline_access", "phone_number");
	assert_eq!(
		requested.asked_by_third_party(false),
		asked("openid", "phone_number")
	);
	assert_eq!(requested.asked_by_third_party(true), requested);
}

// FR-003, FR-004, FR-015, BR-010: scopes and claims count the same
#[test]
fn what_is_missing_from_a_grant_is_told_apart() {
	let granted = asked("openid profile", "email");
	assert!(granted.covers(&asked("openid", "email")));
	assert!(!granted.covers(&asked("openid email", "")));
	assert!(!granted.covers(&asked("openid", "email birthdate")));
	assert_eq!(
		asked("openid email", "email birthdate").missing_from(&granted),
		asked("email", "birthdate")
	);
}

// FR-018, FR-048
#[test]
fn a_new_grant_keeps_both_dates_equal_and_says_it_was_created() {
	let mut grant = Grant::open(key(), asked("openid", "email"), at(5)).unwrap();
	assert_eq!(grant.first_granted_at(), at(5));
	assert_eq!(grant.last_extended_at(), at(5));
	let user = Actor::User(Subject::parse(SUB).unwrap());
	let events = audited(&mut grant, user.clone());
	assert_eq!(events.len(), 1);
	assert_eq!(events[0].kind(), AuditKind::GrantCreated);
	assert_eq!(events[0].permissions(), &asked("openid", "email"));
	assert_eq!(events[0].cause(), None);
	assert_eq!(events[0].actor(), &user);
	assert_eq!(events[0].occurred_at(), at(5));
	assert!(grant.pull_events().is_empty());
}

// Section 12: never empty when created
#[test]
fn a_grant_without_scopes_cannot_be_created() {
	assert!(Grant::open(key(), asked("", "email"), at(0)).is_err());
	assert!(Grant::restore(key(), asked("", "email"), at(0), at(0)).is_err());
	assert!(Grant::restore(key(), asked("openid", ""), at(1), at(0)).is_err());
}

// FR-018, FR-048: the union, and only the new part in the event
#[test]
fn accepting_more_extends_the_grant_and_reports_only_what_is_new() {
	let mut grant = grant("openid", "email");
	grant.extend(&asked("openid profile", "birthdate"), at(60));
	assert_eq!(
		grant.permissions(),
		&asked("openid profile", "birthdate email")
	);
	assert_eq!(grant.first_granted_at(), at(0));
	assert_eq!(grant.last_extended_at(), at(60));
	let events = audited(&mut grant, Actor::User(Subject::parse(SUB).unwrap()));
	assert_eq!(events.len(), 1);
	assert_eq!(events[0].kind(), AuditKind::GrantExtended);
	assert_eq!(events[0].permissions(), &asked("profile", "birthdate"));
}

#[test]
fn accepting_what_was_already_granted_changes_nothing() {
	let mut grant = grant("openid profile", "email");
	grant.extend(&asked("openid", "email"), at(60));
	assert_eq!(grant.last_extended_at(), at(0));
	assert!(grant.pull_events().is_empty());
}

// FR-035, FR-049
#[test]
fn a_revocation_carries_everything_and_its_cause() {
	for (cause, expected) in [
		(RevocationCause::User, Cause::User),
		(RevocationCause::Administrator, Cause::Administrator),
		(RevocationCause::ClientRevoked, Cause::ClientRevoked),
	] {
		let mut grant = grant("openid", "email");
		grant.revoke(cause, at(9));
		let events = audited(&mut grant, Actor::ClientRegistry);
		assert_eq!(events[0].kind(), AuditKind::GrantRevoked);
		assert_eq!(events[0].cause(), Some(expected));
		assert_eq!(events[0].permissions(), &asked("openid", "email"));
		assert!(events[0].is_published());
	}
}

// FR-042, FR-052: scopes only; the dates stay
#[test]
fn a_trim_removes_only_the_scopes_no_longer_registered() {
	let mut trimmed = grant("openid profile email", "email");
	assert!(trimmed.trim(&scopes("openid address"), at(70)));
	assert_eq!(trimmed.permissions(), &asked("openid", "email"));
	assert_eq!(trimmed.last_extended_at(), at(0));
	let events = audited(&mut trimmed, Actor::ClientRegistry);
	assert_eq!(events[0].kind(), AuditKind::GrantTrimmed);
	assert_eq!(events[0].cause(), Some(Cause::TrustLevelChange));
	assert_eq!(events[0].permissions(), &asked("email profile", ""));

	let mut same = grant("openid", "email");
	assert!(same.trim(&scopes("openid"), at(70)));
	assert!(same.pull_events().is_empty());

	let mut emptied = grant("profile", "email");
	assert!(!emptied.trim(&scopes("openid"), at(70)));
}

// FR-038, FR-048
#[test]
fn a_deleted_account_leaves_a_deletion_event() {
	let mut grant = grant("openid", "email");
	grant.delete_with_account(at(3));
	let events = audited(&mut grant, Actor::IdentityAndAccounts);
	assert_eq!(events[0].kind(), AuditKind::GrantDeleted);
	assert_eq!(events[0].cause(), Some(Cause::AccountDeleted));
	assert!(events[0].is_published());
}

// FR-054, BR-017: only these three are published
#[test]
fn only_revocations_trims_and_deletions_are_published() {
	let published: Vec<&str> = AuditKind::ALL
		.into_iter()
		.filter(AuditKind::is_published)
		.map(|kind| kind.as_str())
		.collect();
	assert_eq!(
		published,
		["grant_revoked", "grant_trimmed", "grant_deleted"]
	);
	for kind in AuditKind::ALL {
		assert_eq!(AuditKind::parse(kind.as_str()), Some(kind));
	}
}

// FR-021, BR-015
#[test]
fn a_result_lives_until_its_request_expires() {
	let id = RequestId::parse(&"a".repeat(43)).unwrap();
	let record = ConsentRecord::new(id.hash(), key().sub, ConsentOutcome::Rejected, at(600));
	assert!(record.is_alive_at(at(599)));
	assert!(!record.is_alive_at(at(600)));
}

// NFR-010
#[test]
fn the_identifier_of_a_request_is_never_printed() {
	let raw = "b".repeat(43);
	let id = RequestId::parse(&raw).unwrap();
	assert!(!format!("{id:?}").contains(&raw));
	assert!(!format!("{:?}", id.hash()).contains(id.hash().as_str()));
	for bad in ["", "short", &"/".repeat(43), &"b".repeat(44)] {
		assert!(RequestId::parse(bad).is_none(), "{bad}");
	}
}

#[test]
fn malformed_names_are_not_accepted() {
	for bad in ["", "a\nb", "a\0b", &"x".repeat(257)] {
		assert!(ClaimName::parse(bad).is_err());
	}
	assert!(ClaimName::parse("https://yimall.co/claims/rol").is_ok());
	for bad in ["", "a b", "a\"b", "ñ"] {
		assert!(Scope::parse(bad).is_err());
	}
	assert!(Subject::parse("not-a-uuid").is_err());
	assert!(ClientId::parse("a b").is_err());
}

#[test]
fn a_user_agent_is_bounded_and_clean() {
	let agent = UserAgent::new(&format!("a\r\nb{}", "x".repeat(2_000))).unwrap();
	assert_eq!(agent.as_str().chars().count(), 512);
	assert!(agent.as_str().starts_with("abx"));
	assert!(UserAgent::new("\n").is_none());
}
