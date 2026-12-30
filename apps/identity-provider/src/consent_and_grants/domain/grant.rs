//! The grant: everything a user accepted for one third party client. It never
//! expires (BR-003): it ends when it is revoked or deleted.

use std::collections::BTreeSet;

use super::{ClientId, InvalidValue, Permissions, Scope, Subject};
use crate::shared_kernel::Timestamp;

/// Identity of a grant: at most one per user and client (FR-024).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct GrantKey {
	pub sub: Subject,
	pub client_id: ClientId,
}

impl GrantKey {
	pub fn new(sub: Subject, client_id: ClientId) -> Self {
		Self { sub, client_id }
	}
}

/// Who or what ended a grant (FR-035).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RevocationCause {
	User,
	Administrator,
	ClientRevoked,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GrantChange {
	Created,
	Extended,
	Revoked(RevocationCause),
	/// Scopes the client no longer has registered were removed (FR-042).
	Trimmed,
	/// The account was deleted (FR-038).
	DeletedWithAccount,
}

/// What happened to a grant.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GrantEvent {
	pub key: GrantKey,
	pub change: GrantChange,
	/// The scopes and claims the change added or removed.
	pub affected: Permissions,
	pub at: Timestamp,
}

/// Aggregate root. A revoked or deleted grant is removed from the storage by
/// whoever called the operation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Grant {
	key: GrantKey,
	permissions: Permissions,
	first_granted_at: Timestamp,
	last_extended_at: Timestamp,
	events: Vec<GrantEvent>,
}

impl Grant {
	/// The first acceptance of the pair.
	pub fn open(
		key: GrantKey,
		permissions: Permissions,
		now: Timestamp,
	) -> Result<Self, InvalidValue> {
		let mut grant = Self::restore(key, permissions, now, now)?;
		grant.record(GrantChange::Created, grant.permissions.clone(), now);
		Ok(grant)
	}

	/// Rehydration: structural invariants only.
	pub fn restore(
		key: GrantKey,
		permissions: Permissions,
		first_granted_at: Timestamp,
		last_extended_at: Timestamp,
	) -> Result<Self, InvalidValue> {
		if permissions.scopes().is_empty() {
			return Err(InvalidValue("grant without scopes"));
		}
		if last_extended_at.is_before(first_granted_at) {
			return Err(InvalidValue("grant dates"));
		}
		Ok(Self {
			key,
			permissions,
			first_granted_at,
			last_extended_at,
			events: Vec::new(),
		})
	}

	pub fn key(&self) -> &GrantKey {
		&self.key
	}

	pub fn permissions(&self) -> &Permissions {
		&self.permissions
	}

	pub fn first_granted_at(&self) -> Timestamp {
		self.first_granted_at
	}

	pub fn last_extended_at(&self) -> Timestamp {
		self.last_extended_at
	}

	/// BR-004: joins what was accepted with what was already granted.
	pub fn extend(&mut self, accepted: &Permissions, now: Timestamp) {
		let added = accepted.missing_from(&self.permissions);
		if added.is_empty() {
			return;
		}
		self.permissions.add(&added);
		// The clocks of two instances may differ by some seconds.
		if now.is_after(self.last_extended_at) {
			self.last_extended_at = now;
		}
		self.record(GrantChange::Extended, added, now);
	}

	pub fn revoke(&mut self, cause: RevocationCause, now: Timestamp) {
		self.record(GrantChange::Revoked(cause), self.permissions.clone(), now);
	}

	/// FR-042: claims are never trimmed. `false`: no scope is left and the
	/// grant must be deleted (FR-052).
	#[must_use]
	pub fn trim(&mut self, registered: &BTreeSet<Scope>, now: Timestamp) -> bool {
		let removed = self.permissions.retain_scopes(registered);
		if !removed.is_empty() {
			let affected = Permissions::new(removed, BTreeSet::new());
			self.record(GrantChange::Trimmed, affected, now);
		}
		!self.permissions.scopes().is_empty()
	}

	pub fn delete_with_account(&mut self, now: Timestamp) {
		self.record(
			GrantChange::DeletedWithAccount,
			self.permissions.clone(),
			now,
		);
	}

	pub fn pull_events(&mut self) -> Vec<GrantEvent> {
		std::mem::take(&mut self.events)
	}

	fn record(&mut self, change: GrantChange, affected: Permissions, at: Timestamp) {
		self.events.push(GrantEvent {
			key: self.key.clone(),
			change,
			affected,
			at,
		});
	}
}
