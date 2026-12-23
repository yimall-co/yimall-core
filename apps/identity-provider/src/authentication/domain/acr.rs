//! Authentication context class and methods (BR-005, RFC 8176).
//!
//! Password only gives `acr` `pwd` with `amr` `["pwd"]`; password plus a second
//! factor gives `acr` `mfa` with `amr` `["pwd","otp","mfa"]`. The `amr` is
//! always derived from the `acr`, so the two can never disagree.

/// Authentication Methods Reference value (RFC 8176) allowed by BR-005.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Amr {
	Pwd,
	Otp,
	Mfa,
}

impl Amr {
	pub fn as_str(self) -> &'static str {
		match self {
			Self::Pwd => "pwd",
			Self::Otp => "otp",
			Self::Mfa => "mfa",
		}
	}
}

/// Authentication Context Class Reference (BR-016 of `authorization`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Acr {
	/// Password only.
	Pwd,
	/// Password and second factor.
	Mfa,
}

impl Acr {
	pub fn as_str(self) -> &'static str {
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

	/// The `amr` list that goes with this `acr` (BR-005).
	pub fn amr(self) -> &'static [Amr] {
		match self {
			Self::Pwd => &[Amr::Pwd],
			Self::Mfa => &[Amr::Pwd, Amr::Otp, Amr::Mfa],
		}
	}

	/// The `amr` as the strings that travel in the result and the ID token.
	pub fn amr_values(self) -> Vec<&'static str> {
		self.amr().iter().map(|amr| amr.as_str()).collect()
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	// BR-005
	#[test]
	fn each_acr_maps_to_its_amr_list() {
		assert_eq!(Acr::Pwd.amr_values(), ["pwd"]);
		assert_eq!(Acr::Mfa.amr_values(), ["pwd", "otp", "mfa"]);
	}

	#[test]
	fn acr_round_trips_through_its_literal_and_rejects_others() {
		for acr in [Acr::Pwd, Acr::Mfa] {
			assert_eq!(Acr::parse(acr.as_str()), Some(acr));
		}
		for bad in ["", "PWD", "mfa ", "otp", "aal2"] {
			assert_eq!(Acr::parse(bad), None, "{bad:?}");
		}
	}
}
