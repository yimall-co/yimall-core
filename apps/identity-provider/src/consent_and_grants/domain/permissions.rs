//! What is asked, missing or granted: scopes and claims, treated alike
//! (BR-010).

use std::collections::BTreeSet;

use super::{ClaimName, InvalidValue, Scope};

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Permissions {
	scopes: BTreeSet<Scope>,
	claims: BTreeSet<ClaimName>,
}

impl Permissions {
	pub fn new(scopes: BTreeSet<Scope>, claims: BTreeSet<ClaimName>) -> Self {
		Self { scopes, claims }
	}

	/// From the names another context sends. A claim name the screen could not
	/// show is left out, so it is neither asked nor granted (decision C-12).
	pub fn from_names<'a>(
		scopes: impl IntoIterator<Item = &'a str>,
		claims: impl IntoIterator<Item = &'a str>,
	) -> Result<Self, InvalidValue> {
		Ok(Self {
			scopes: scopes
				.into_iter()
				.map(Scope::parse)
				.collect::<Result<_, _>>()?,
			claims: claims
				.into_iter()
				.filter_map(|name| ClaimName::parse(name).ok())
				.collect(),
		})
	}

	pub fn scopes(&self) -> &BTreeSet<Scope> {
		&self.scopes
	}

	pub fn claims(&self) -> &BTreeSet<ClaimName> {
		&self.claims
	}

	pub fn is_empty(&self) -> bool {
		self.scopes.is_empty() && self.claims.is_empty()
	}

	/// BR-005: a third party client only gets `offline_access` with
	/// `prompt=consent`; without it, it was never asked.
	pub fn asked_by_third_party(&self, prompt_consent: bool) -> Self {
		let mut asked = self.clone();
		if !prompt_consent {
			asked
				.scopes
				.retain(|scope| scope.as_str() != Scope::OFFLINE_ACCESS);
		}
		asked
	}

	pub fn covers(&self, asked: &Self) -> bool {
		asked.missing_from(self).is_empty()
	}

	pub fn missing_from(&self, granted: &Self) -> Self {
		Self {
			scopes: self.scopes.difference(&granted.scopes).cloned().collect(),
			claims: self.claims.difference(&granted.claims).cloned().collect(),
		}
	}

	pub(super) fn add(&mut self, other: &Self) {
		self.scopes.extend(other.scopes.iter().cloned());
		self.claims.extend(other.claims.iter().cloned());
	}

	/// Keeps only the scopes of `registered` and returns the removed ones.
	pub(super) fn retain_scopes(&mut self, registered: &BTreeSet<Scope>) -> BTreeSet<Scope> {
		let removed = self.scopes.difference(registered).cloned().collect();
		self.scopes.retain(|scope| registered.contains(scope));
		removed
	}
}
