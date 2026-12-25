//! Scopes (RFC 6749, section 3.3) and their trimming (BR-009).

use std::fmt;

use super::{InvalidValue, ProtocolError};

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Scope(String);

impl Scope {
	pub const OPENID: &'static str = "openid";
	pub const PROFILE: &'static str = "profile";
	pub const EMAIL: &'static str = "email";
	pub const OFFLINE_ACCESS: &'static str = "offline_access";

	pub fn parse(raw: &str) -> Result<Self, InvalidValue> {
		let valid = !raw.is_empty()
			&& raw.len() <= 128
			&& raw
				.bytes()
				.all(|b| b.is_ascii_graphic() && b != b'"' && b != b'\\');
		valid
			.then(|| Self(raw.to_owned()))
			.ok_or(InvalidValue("scope"))
	}

	pub fn as_str(&self) -> &str {
		&self.0
	}
}

/// Scopes without repetitions, in the order they were first given.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ScopeSet(Vec<Scope>);

impl ScopeSet {
	pub fn new(scopes: impl IntoIterator<Item = Scope>) -> Self {
		let mut set = Vec::new();
		for scope in scopes {
			if !set.contains(&scope) {
				set.push(scope);
			}
		}
		Self(set)
	}

	/// A space-delimited `scope` value.
	pub fn parse(raw: &str) -> Result<Self, InvalidValue> {
		raw.split(' ')
			.filter(|part| !part.is_empty())
			.map(Scope::parse)
			.collect::<Result<Vec<_>, _>>()
			.map(Self::new)
	}

	/// FR-017 to FR-019: the requested scopes the client has registered, or
	/// all the registered ones without `scope`; an empty result is
	/// `invalid_scope`.
	pub fn resolve(requested: Option<&Self>, registered: &Self) -> Result<Self, ProtocolError> {
		let resolved = match requested {
			Some(requested) => requested.intersection(registered),
			None => registered.clone(),
		};
		if resolved.is_empty() {
			Err(ProtocolError::InvalidScope)
		} else {
			Ok(resolved)
		}
	}

	/// The scopes of `self` that are also in `other`, in the order of `self`.
	pub fn intersection(&self, other: &Self) -> Self {
		Self(
			self.0
				.iter()
				.filter(|scope| other.0.contains(scope))
				.cloned()
				.collect(),
		)
	}

	pub fn is_subset_of(&self, other: &Self) -> bool {
		self.0.iter().all(|scope| other.0.contains(scope))
	}

	pub fn contains(&self, scope: &str) -> bool {
		self.0.iter().any(|own| own.as_str() == scope)
	}

	pub fn is_empty(&self) -> bool {
		self.0.is_empty()
	}

	pub fn iter(&self) -> impl Iterator<Item = &Scope> {
		self.0.iter()
	}
}

impl fmt::Display for ScopeSet {
	fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
		for (index, scope) in self.0.iter().enumerate() {
			if index > 0 {
				f.write_str(" ")?;
			}
			f.write_str(scope.as_str())?;
		}
		Ok(())
	}
}
