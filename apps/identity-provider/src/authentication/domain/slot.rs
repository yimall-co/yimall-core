//! Slot of a session inside its browser (BR-007, decision 12 of the feature
//! document). A browser holds at most 5 open sessions and each one lives in
//! its own slot, `0..=4`, with its own cookie (`__Host-idp_session_<n>`).
//!
//! A slot is free when the browser has no open, valid session in it. The slot
//! of a session never changes: a re-authentication keeps it and only rotates
//! the cookie value (FR-047).

use super::policy::MAX_SESSIONS_PER_BROWSER;
use super::session::Session;
use super::session_token::SessionCookieHash;

/// Number of slots of a browser: the limit of BR-007.
pub const SLOT_COUNT: usize = MAX_SESSIONS_PER_BROWSER;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct SessionSlot(u8);

impl SessionSlot {
	/// Every slot, in allocation order (the first free one is taken).
	pub const ALL: [Self; SLOT_COUNT] = [Self(0), Self(1), Self(2), Self(3), Self(4)];

	/// A slot from its number; `None` outside `0..=4`.
	pub fn new(index: u8) -> Option<Self> {
		Self::ALL.into_iter().find(|slot| slot.0 == index)
	}

	pub fn index(self) -> u8 {
		self.0
	}

	/// The first slot that is not in `taken`; `None` when all 5 are.
	pub fn first_free(taken: impl IntoIterator<Item = Self>) -> Option<Self> {
		let taken: Vec<Self> = taken.into_iter().collect();
		Self::ALL.into_iter().find(|slot| !taken.contains(slot))
	}
}

/// A session cookie as the browser presents it: the value of the cookie of one
/// slot, already hashed. It opens a session only if the hash **and** the slot
/// match, so a value copied into the cookie of another slot opens nothing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SlotCookie {
	pub slot: SessionSlot,
	pub hash: SessionCookieHash,
}

impl SlotCookie {
	pub fn new(slot: SessionSlot, hash: SessionCookieHash) -> Self {
		Self { slot, hash }
	}

	/// Does this cookie belong to `session`? Says nothing about validity.
	pub fn opens(&self, session: &Session) -> bool {
		self.slot == session.slot() && self.hash.matches(session.cookie_hash())
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn there_are_exactly_five_slots_numbered_from_zero() {
		assert_eq!(SLOT_COUNT, 5);
		let numbers: Vec<u8> = SessionSlot::ALL.iter().map(|slot| slot.index()).collect();
		assert_eq!(numbers, [0, 1, 2, 3, 4]);
		assert!(SessionSlot::new(4).is_some());
		assert!(SessionSlot::new(5).is_none());
		assert!(SessionSlot::new(255).is_none());
	}

	// BR-007: the first free slot is taken
	#[test]
	fn the_first_free_slot_is_the_lowest_one_not_taken() {
		let slot = |n| SessionSlot::new(n).unwrap();
		assert_eq!(SessionSlot::first_free([]), Some(slot(0)));
		assert_eq!(SessionSlot::first_free([slot(0), slot(1)]), Some(slot(2)));
		assert_eq!(SessionSlot::first_free([slot(0), slot(2)]), Some(slot(1)));
		assert_eq!(SessionSlot::first_free([slot(1), slot(3)]), Some(slot(0)));
		assert_eq!(SessionSlot::first_free(SessionSlot::ALL), None);
	}
}
