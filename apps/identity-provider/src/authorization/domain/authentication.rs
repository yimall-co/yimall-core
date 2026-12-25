//! What `authentication` says about the user (FR-044, BR-016, BR-029).

use super::{InvalidValue, SessionId, Subject};
use crate::shared_kernel::Timestamp;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Acr {
	Pwd,
	Mfa,
}

impl Acr {
	pub fn as_str(&self) -> &'static str {
		match self {
			Self::Pwd => "pwd",
			Self::Mfa => "mfa",
		}
	}

	pub fn parse(raw: &str) -> Option<Self> {
		match raw {
			"pwd" => Some(Self::Pwd),
			"mfa" => Some(Self::Mfa),
			_ => None,
		}
	}

	/// FR-031: the admitted values of `acr_values`; the others are dropped.
	pub fn filter_values(raw: &str) -> Vec<Self> {
		let mut values = Vec::new();
		for acr in raw.split(' ').filter_map(Self::parse) {
			if !values.contains(&acr) {
				values.push(acr);
			}
		}
		values
	}
}

/// `amr` (RFC 8176) exactly as `authentication` gives it (BR-029).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Amr(Vec<String>);

impl Amr {
	pub fn new(values: Vec<String>) -> Result<Self, InvalidValue> {
		let valid = !values.is_empty()
			&& values
				.iter()
				.all(|v| !v.is_empty() && v.bytes().all(|b| b.is_ascii_graphic()));
		valid.then_some(Self(values)).ok_or(InvalidValue("amr"))
	}

	pub fn values(&self) -> &[String] {
		&self.0
	}
}

/// An authenticated user, as received and as carried into the tokens.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UserAuthentication {
	pub sub: Subject,
	pub auth_time: Timestamp,
	pub acr: Acr,
	pub amr: Amr,
	pub sid: SessionId,
}

/// State reached by an account that lost access (BR-014, FR-140).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AccountState {
	Deactivated,
	PendingDeletion,
	Deleted,
}

impl AccountState {
	/// The literals `audit-and-security` reads (its BR-023).
	pub fn as_str(&self) -> &'static str {
		match self {
			Self::Deactivated => "desactivada",
			Self::PendingDeletion => "en borrado",
			Self::Deleted => "borrada",
		}
	}
}
