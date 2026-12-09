//! Pruebas del agregado `Key`.

use super::aggregate::*;
use super::test_support::*;
use super::{KeyEvent, KeyEventKind};
use crate::key_management::domain::{Actor, Algorithm, KeyStatus, Kid};
use crate::shared_kernel::DomainError;

fn kinds(events: &[KeyEvent]) -> Vec<KeyEventKind> {
	events.iter().map(|e| e.kind).collect()
}

// FR-003: primer arranque, activa de inmediato sin pre-publicación
#[test]
fn fr003_a_registered_active_key_is_generated_and_activated_at_once() {
	let mut key = active_key(Algorithm::Es256, 1, 100);
	assert_eq!(key.status(), KeyStatus::Active);
	assert_eq!(key.generated_at(), ts(100));
	assert_eq!(key.activated_at(), Some(ts(100)));
	assert_eq!(
		kinds(&key.pull_events()),
		vec![KeyEventKind::Generated, KeyEventKind::Activated]
	);
	assert!(key.pull_events().is_empty());
	assert!(key.has_private_material());
}

// FR-006 / FR-015: la siguiente se genera y se publica
#[test]
fn a_registered_next_key_is_generated_and_published_but_not_active() {
	let mut key = next_key(Algorithm::RsaOaep, 2, 50);
	assert_eq!(key.status(), KeyStatus::Next);
	assert_eq!(key.published_at(), Some(ts(50)));
	assert_eq!(key.activated_at(), None);
	assert_eq!(
		kinds(&key.pull_events()),
		vec![KeyEventKind::Generated, KeyEventKind::Published]
	);
}

// FR-005 / decisión 4: el kid es la huella RFC 7638 del JWK público
#[test]
fn the_kid_is_the_thumbprint_of_the_public_jwk() {
	let key = active_key(Algorithm::EdDsa, 3, 0);
	assert_eq!(*key.kid(), Kid::from_public_jwk(key.public_jwk()));
	let other = active_key(Algorithm::EdDsa, 4, 0);
	assert_ne!(key.kid(), other.kid());
}

// BR-003: el JWK debe corresponder al algoritmo
#[test]
fn a_jwk_that_does_not_fit_the_algorithm_is_rejected() {
	let mut data = new_key(Algorithm::Rs256, 1, 0);
	data.public_jwk = jwk_for(Algorithm::EdDsa, 1);
	let error = Key::register_active(data, Actor::RotationScheduler).unwrap_err();
	assert!(matches!(error, DomainError::InvalidArgument { .. }));
}

// SPEC §11: siguiente -> activa
#[test]
fn a_next_key_activates() {
	let mut key = next_key(Algorithm::Es256, 1, 10);
	key.pull_events();
	key.activate(ts(90_000), Actor::RotationScheduler).unwrap();
	assert_eq!(key.status(), KeyStatus::Active);
	assert_eq!(key.activated_at(), Some(ts(90_000)));
	assert_eq!(kinds(&key.pull_events()), vec![KeyEventKind::Activated]);
}

// SPEC §11: activa -> retirada, conserva el material privado
#[test]
fn an_active_key_retires_and_keeps_its_material() {
	let mut key = active_key(Algorithm::Es256, 1, 10);
	key.pull_events();
	key.retire(ts(20), Actor::RotationScheduler).unwrap();
	assert_eq!(key.status(), KeyStatus::Retired);
	assert_eq!(key.retired_at(), Some(ts(20)));
	assert!(key.has_private_material());
	assert_eq!(kinds(&key.pull_events()), vec![KeyEventKind::Retired]);
}

// FR-009 / BR-010: expira y se destruye el material privado
#[test]
fn a_retired_key_expires_and_destroys_its_material() {
	let mut key = active_key(Algorithm::EdDsa, 1, 10);
	key.retire(ts(20), Actor::RotationScheduler).unwrap();
	key.pull_events();
	key.expire(ts(30), Actor::RotationScheduler).unwrap();
	assert_eq!(key.status(), KeyStatus::Expired);
	assert_eq!(key.expired_at(), Some(ts(30)));
	assert!(!key.has_private_material());
	assert_eq!(kinds(&key.pull_events()), vec![KeyEventKind::Expired]);
	// la parte pública se conserva (BR-010)
	assert_eq!(*key.kid(), Kid::from_public_jwk(key.public_jwk()));
}

// FR-017, FR-018, FR-019: se puede revocar siguiente, activa y retirada
#[test]
fn next_active_and_retired_keys_can_be_revoked_and_lose_their_material() {
	let mut next = next_key(Algorithm::Es256, 1, 0);
	let mut active = active_key(Algorithm::Es256, 2, 0);
	let mut retired = active_key(Algorithm::Es256, 3, 0);
	retired.retire(ts(5), Actor::RotationScheduler).unwrap();
	for key in [&mut next, &mut active, &mut retired] {
		key.pull_events();
		key.revoke(ts(100), admin()).unwrap();
		assert_eq!(key.status(), KeyStatus::Revoked);
		assert_eq!(key.revoked_at(), Some(ts(100)));
		assert!(!key.has_private_material());
		let events = key.pull_events();
		assert_eq!(kinds(&events), vec![KeyEventKind::Revoked]);
		assert_eq!(events[0].actor, admin());
	}
}

// FR-020: expirada, revocada o descartada no se revoca (409)
#[test]
fn terminal_keys_are_not_revocable() {
	let mut expired = active_key(Algorithm::Es256, 1, 0);
	expired.retire(ts(1), Actor::RotationScheduler).unwrap();
	expired.expire(ts(2), Actor::RotationScheduler).unwrap();
	let mut revoked = active_key(Algorithm::Es256, 2, 0);
	revoked.revoke(ts(1), admin()).unwrap();
	let mut discarded = next_key(Algorithm::Es256, 3, 0);
	discarded.discard(ts(1), Actor::RotationScheduler).unwrap();
	for key in [&mut expired, &mut revoked, &mut discarded] {
		key.pull_events();
		let before = key.snapshot();
		assert!(matches!(
			key.revoke(ts(500), admin()),
			Err(DomainError::Conflict { .. })
		));
		assert_eq!(key.snapshot(), before);
		assert!(key.pull_events().is_empty());
	}
}

// BR-008: la clave siguiente se descarta
#[test]
fn a_next_key_is_discarded_and_loses_its_material() {
	let mut key = next_key(Algorithm::RsaOaep256, 1, 0);
	key.pull_events();
	key.discard(ts(9), Actor::RotationScheduler).unwrap();
	assert_eq!(key.status(), KeyStatus::Discarded);
	assert_eq!(key.discarded_at(), Some(ts(9)));
	assert!(!key.has_private_material());
	assert_eq!(kinds(&key.pull_events()), vec![KeyEventKind::Discarded]);
}

// SPEC §11: no hay otras transiciones
#[test]
fn invalid_transitions_are_conflicts_and_change_nothing() {
	let conflict = |r: Result<(), DomainError>| matches!(r, Err(DomainError::Conflict { .. }));
	let mut active = active_key(Algorithm::Es256, 1, 0);
	assert!(conflict(active.activate(ts(1), Actor::RotationScheduler)));
	assert!(conflict(active.expire(ts(1), Actor::RotationScheduler)));
	assert!(conflict(active.discard(ts(1), Actor::RotationScheduler)));
	let mut next = next_key(Algorithm::Es256, 2, 0);
	assert!(conflict(next.retire(ts(1), Actor::RotationScheduler)));
	assert!(conflict(next.expire(ts(1), Actor::RotationScheduler)));
	let mut retired = active_key(Algorithm::Es256, 3, 0);
	retired.retire(ts(1), Actor::RotationScheduler).unwrap();
	assert!(conflict(retired.activate(ts(2), Actor::RotationScheduler)));
	assert!(conflict(retired.retire(ts(2), Actor::RotationScheduler)));
	assert!(conflict(retired.discard(ts(2), Actor::RotationScheduler)));
}

#[test]
fn a_transition_cannot_go_back_in_time() {
	let mut key = active_key(Algorithm::Es256, 1, 100);
	assert!(matches!(
		key.retire(ts(99), Actor::RotationScheduler),
		Err(DomainError::Conflict { .. })
	));
	assert_eq!(key.status(), KeyStatus::Active);
}

// separación register / restore
#[test]
fn restore_rebuilds_the_state_without_events_or_current_policy() {
	let mut key = active_key(Algorithm::Es256, 1, 100);
	key.retire(ts(200), Actor::RotationScheduler).unwrap();
	let snapshot = key.snapshot();
	let mut restored = Key::restore(snapshot.clone()).unwrap();
	assert_eq!(restored.snapshot(), snapshot);
	assert!(restored.pull_events().is_empty());
}

#[test]
fn restore_validates_structural_invariants() {
	let base = active_key(Algorithm::Es256, 1, 100).snapshot();
	let bad = |mutate: &dyn Fn(&mut KeySnapshot)| {
		let mut snapshot = base.clone();
		mutate(&mut snapshot);
		assert!(Key::restore(snapshot).is_err());
	};
	// kid que no es la huella del JWK
	bad(&|s| s.kid = Kid::from_public_jwk(&jwk_for(Algorithm::EdDsa, 9)));
	// JWK que no corresponde al algoritmo
	bad(&|s| s.algorithm = Algorithm::EdDsa);
	// activa sin material privado
	bad(&|s| s.private_key = None);
	// activa sin fecha de activación
	bad(&|s| s.activated_at = None);
	// revocada que conserva material privado
	bad(&|s| {
		s.status = KeyStatus::Revoked;
		s.revoked_at = Some(ts(150));
	});
	// retirada sin fecha de retirada
	bad(&|s| s.status = KeyStatus::Retired);
}

#[test]
fn restore_accepts_every_terminal_state_without_material() {
	for (build, status) in [
		(
			{
				let mut k = active_key(Algorithm::Es256, 1, 0);
				k.revoke(ts(1), admin()).unwrap();
				k
			},
			KeyStatus::Revoked,
		),
		(
			{
				let mut k = next_key(Algorithm::Es256, 2, 0);
				k.discard(ts(1), Actor::RotationScheduler).unwrap();
				k
			},
			KeyStatus::Discarded,
		),
		(
			{
				let mut k = active_key(Algorithm::Es256, 3, 0);
				k.retire(ts(1), Actor::RotationScheduler).unwrap();
				k.expire(ts(2), Actor::RotationScheduler).unwrap();
				k
			},
			KeyStatus::Expired,
		),
	] {
		let restored = Key::restore(build.snapshot()).unwrap();
		assert_eq!(restored.status(), status);
	}
}

// NFR-001: Debug no revela el material
#[test]
fn debug_of_the_aggregate_is_redacted() {
	let key = active_key(Algorithm::Es256, 7, 0);
	let rendered = format!("{key:?} {:?}", key.snapshot());
	assert!(rendered.contains("<redacted>"));
}
