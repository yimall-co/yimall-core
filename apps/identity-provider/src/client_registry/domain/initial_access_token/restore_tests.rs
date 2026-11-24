//! Pruebas de la rehidratación del `InitialAccessToken` (D-36).

use super::{InitialAccessToken, InitialAccessTokenId, InitialAccessTokenSnapshot};
use crate::client_registry::domain::client::Actor;
use crate::client_registry::domain::client::test_support::{token_hash, ts};

fn issued() -> InitialAccessToken {
	InitialAccessToken::issue(
		InitialAccessTokenId::parse("iat-0042").unwrap(),
		token_hash(9),
		ts(1000),
	)
}

fn assert_round_trip(token: &InitialAccessToken) {
	let snapshot = token.snapshot();
	let mut restored = InitialAccessToken::restore(snapshot.clone()).expect("restaurar");
	assert_eq!(restored.snapshot(), snapshot);
	assert_eq!(restored.id(), token.id());
	assert_eq!(restored.token_hash(), token.token_hash());
	assert_eq!(restored.issued_at(), token.issued_at());
	assert_eq!(restored.expires_at(), token.expires_at());
	assert_eq!(restored.used_at(), token.used_at());
	assert_eq!(restored.revoked_at(), token.revoked_at());
	assert!(restored.pull_events().is_empty(), "sin eventos pendientes");
}

// D-36: ida y vuelta en cada estado alcanzable
#[test]
fn round_trips_when_fresh_used_and_revoked() {
	assert_round_trip(&issued());

	let mut used = issued();
	used.consume(ts(2000)).unwrap();
	assert_round_trip(&used);

	let mut revoked = issued();
	revoked.revoke(ts(2000), Actor::Administrator).unwrap();
	assert_round_trip(&revoked);
}

// D-36: restaurar no reaplica el tiempo: un token ya expirado se restaura
#[test]
fn restores_an_expired_token_without_checking_the_clock() {
	let snapshot = InitialAccessTokenSnapshot {
		issued_at: ts(0),
		expires_at: ts(10),
		..issued().snapshot()
	};
	let mut restored = InitialAccessToken::restore(snapshot).expect("restaurar expirado");
	assert!(restored.consume(ts(5000)).is_err());
}

#[test]
fn a_restored_token_can_be_consumed_once() {
	let mut restored = InitialAccessToken::restore(issued().snapshot()).unwrap();
	restored.consume(ts(2000)).unwrap();
	assert!(restored.consume(ts(2001)).is_err());
	assert_eq!(restored.pull_events().len(), 1);
}

#[test]
fn restore_rejects_a_token_both_used_and_revoked() {
	let snapshot = InitialAccessTokenSnapshot {
		used_at: Some(ts(2000)),
		revoked_at: Some(ts(2001)),
		..issued().snapshot()
	};
	assert!(InitialAccessToken::restore(snapshot).is_err());
}

#[test]
fn restore_rejects_an_expiry_not_after_the_issue_instant() {
	let snapshot = InitialAccessTokenSnapshot {
		expires_at: ts(1000),
		..issued().snapshot()
	};
	assert!(InitialAccessToken::restore(snapshot).is_err());
}
