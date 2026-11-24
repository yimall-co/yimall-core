//! Scopes OAuth 2.0 y conjuntos de scopes.

use std::fmt;

use crate::shared_kernel::DomainError;

/// Un scope válido según RFC 6749 sección 3.3: caracteres ASCII visibles
/// salvo comillas dobles y barra invertida.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Scope(String);

impl Scope {
	pub fn parse(raw: &str) -> Result<Self, DomainError> {
		let is_scope_char =
			|c: char| matches!(c, '\u{21}' | '\u{23}'..='\u{5B}' | '\u{5D}'..='\u{7E}');
		if raw.is_empty() || !raw.chars().all(is_scope_char) {
			return Err(DomainError::invalid_client_metadata(format!(
				"scope inválido: {raw:?}"
			)));
		}
		Ok(Self(raw.to_owned()))
	}

	pub fn as_str(&self) -> &str {
		&self.0
	}
}

impl fmt::Display for Scope {
	fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
		f.write_str(&self.0)
	}
}

/// Conjunto de scopes sin duplicados que conserva el orden de primera
/// aparición (el orden se refleja en el campo `scope` de la respuesta).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ScopeSet(Vec<Scope>);

impl ScopeSet {
	pub fn empty() -> Self {
		Self::default()
	}

	pub fn new(scopes: impl IntoIterator<Item = Scope>) -> Self {
		let mut unique: Vec<Scope> = Vec::new();
		for scope in scopes {
			if !unique.contains(&scope) {
				unique.push(scope);
			}
		}
		Self(unique)
	}

	/// Interpreta el valor `scope` de OAuth: tokens separados por espacios.
	/// Un texto en blanco produce el conjunto vacío.
	pub fn parse(raw: &str) -> Result<Self, DomainError> {
		let scopes = raw
			.split_whitespace()
			.map(Scope::parse)
			.collect::<Result<Vec<_>, _>>()?;
		Ok(Self::new(scopes))
	}

	pub fn contains(&self, scope: &Scope) -> bool {
		self.0.contains(scope)
	}

	pub fn iter(&self) -> std::slice::Iter<'_, Scope> {
		self.0.iter()
	}

	pub fn len(&self) -> usize {
		self.0.len()
	}

	pub fn is_empty(&self) -> bool {
		self.0.is_empty()
	}

	/// Scopes de `self` que también están en `other`, en el orden de `self`.
	pub fn intersect(&self, other: &Self) -> Self {
		Self(
			self.0
				.iter()
				.filter(|scope| other.contains(scope))
				.cloned()
				.collect(),
		)
	}

	/// Forma del campo `scope`: scopes separados por un espacio.
	pub fn to_space_delimited(&self) -> String {
		self.0
			.iter()
			.map(Scope::as_str)
			.collect::<Vec<_>>()
			.join(" ")
	}
}

#[cfg(test)]
mod tests {
	use super::*;
	use crate::shared_kernel::ArgumentKind;

	#[test]
	fn scope_accepts_rfc6749_scope_tokens() {
		for ok in [
			"openid",
			"profile",
			"email",
			"orders:read",
			"https://api.trucker.co/read",
			"a.b-c_d",
		] {
			assert_eq!(Scope::parse(ok).unwrap().as_str(), ok);
		}
	}

	#[test]
	fn scope_rejects_empty_whitespace_quotes_backslash_and_non_ascii() {
		for bad in ["", " ", "a b", "a\tb", "a\"b", "a\\b", "ñandú", "a\u{7f}"] {
			let error = Scope::parse(bad).expect_err(bad);
			assert_eq!(
				error.argument_kind(),
				Some(ArgumentKind::InvalidClientMetadata)
			);
		}
	}

	#[test]
	fn set_parses_a_space_delimited_string_in_order_without_duplicates() {
		let set = ScopeSet::parse("openid email  openid\tprofile").unwrap();
		assert_eq!(set.to_space_delimited(), "openid email profile");
		assert_eq!(set.len(), 3);
	}

	#[test]
	fn set_parse_of_blank_text_is_the_empty_set() {
		assert!(ScopeSet::parse("").unwrap().is_empty());
		assert!(ScopeSet::parse("   ").unwrap().is_empty());
		assert_eq!(ScopeSet::empty().to_space_delimited(), "");
	}

	#[test]
	fn set_rejects_invalid_tokens() {
		let error = ScopeSet::parse("openid a\"b").expect_err("comillas");
		assert_eq!(
			error.argument_kind(),
			Some(ArgumentKind::InvalidClientMetadata)
		);
	}

	#[test]
	fn set_membership_and_iteration() {
		let set = ScopeSet::parse("openid email").unwrap();
		assert!(set.contains(&Scope::parse("email").unwrap()));
		assert!(!set.contains(&Scope::parse("profile").unwrap()));
		let listed: Vec<&str> = set.iter().map(Scope::as_str).collect();
		assert_eq!(listed, ["openid", "email"]);
	}

	#[test]
	fn set_equality_ignores_nothing_but_duplicates() {
		assert_eq!(
			ScopeSet::parse("a a b").unwrap(),
			ScopeSet::parse("a b").unwrap()
		);
	}

	#[test]
	fn intersect_keeps_only_shared_scopes_in_the_order_of_the_receiver() {
		let requested = ScopeSet::parse("email admin openid").unwrap();
		let allowed = ScopeSet::parse("openid profile email").unwrap();
		assert_eq!(
			requested.intersect(&allowed).to_space_delimited(),
			"email openid"
		);
		assert!(requested.intersect(&ScopeSet::empty()).is_empty());
	}
}
