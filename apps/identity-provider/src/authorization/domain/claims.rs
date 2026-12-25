//! The claims asked with the `claims` parameter (OpenID Connect Core 5.5),
//! already parsed. Only names and constraints: claim values are never stored.

use super::Acr;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RequestedClaim {
	pub name: String,
	pub essential: bool,
	/// The string values of `value` / `values`; empty without constraint.
	pub values: Vec<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RequestedClaims {
	pub userinfo: Vec<RequestedClaim>,
	pub id_token: Vec<RequestedClaim>,
}

impl RequestedClaims {
	fn essential_acr(&self) -> Option<&RequestedClaim> {
		self.id_token
			.iter()
			.find(|claim| claim.name == "acr" && claim.essential)
	}

	/// FR-041: does `acr` satisfy an essential `acr` request? Values that are
	/// not admitted cannot be satisfied (OpenID Connect Core 5.5.1.1).
	pub fn accepts_acr(&self, acr: Acr) -> bool {
		self.essential_acr().is_none_or(|claim| {
			claim.values.is_empty() || claim.values.iter().any(|v| v == acr.as_str())
		})
	}

	/// The admitted essential `acr` values, to ask `authentication` for them
	/// (decision D-09).
	pub fn essential_acr_values(&self) -> Vec<Acr> {
		self.essential_acr().map_or_else(Vec::new, |claim| {
			claim.values.iter().filter_map(|v| Acr::parse(v)).collect()
		})
	}
}
