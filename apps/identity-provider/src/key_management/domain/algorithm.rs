//! Algoritmos admitidos y su uso (BR-001, BR-002, BR-003).

use crate::shared_kernel::DomainError;

/// Uso de una clave publicada (`use` de la RFC 7517).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum KeyUse {
	/// `sig`: firma de tokens.
	Signature,
	/// `enc`: cifrado de request objects.
	Encryption,
}

impl KeyUse {
	pub fn as_str(&self) -> &'static str {
		match self {
			Self::Signature => "sig",
			Self::Encryption => "enc",
		}
	}

	pub fn parse(raw: &str) -> Result<Self, DomainError> {
		match raw {
			"sig" => Ok(Self::Signature),
			"enc" => Ok(Self::Encryption),
			_ => Err(DomainError::invalid_key("`use` debe ser sig o enc")),
		}
	}
}

/// Tipo de clave (`kty`) de un JWK.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum KeyType {
	Rsa,
	Ec,
	Okp,
}

impl KeyType {
	pub fn as_str(&self) -> &'static str {
		match self {
			Self::Rsa => "RSA",
			Self::Ec => "EC",
			Self::Okp => "OKP",
		}
	}
}

/// Algoritmo `alg` de una clave del Identity Provider: tres de firma (BR-001)
/// y dos de cifrado de clave (BR-002). Cada uno fija el tipo de clave y su
/// tamaño o curva (BR-003): no hay otras combinaciones válidas.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Algorithm {
	Rs256,
	Es256,
	EdDsa,
	RsaOaep,
	RsaOaep256,
}

impl Algorithm {
	/// Todos los algoritmos, en un orden estable.
	pub const ALL: [Algorithm; 5] = [
		Self::Rs256,
		Self::Es256,
		Self::EdDsa,
		Self::RsaOaep,
		Self::RsaOaep256,
	];
	/// Algoritmos de firma (BR-001).
	pub const SIGNING: [Algorithm; 3] = [Self::Rs256, Self::Es256, Self::EdDsa];
	/// Algoritmos de cifrado `alg` (BR-002).
	pub const ENCRYPTION: [Algorithm; 2] = [Self::RsaOaep, Self::RsaOaep256];

	/// Nombre tal como lo define la RFC (`RS256`, `RSA-OAEP`…).
	pub fn as_str(&self) -> &'static str {
		match self {
			Self::Rs256 => "RS256",
			Self::Es256 => "ES256",
			Self::EdDsa => "EdDSA",
			Self::RsaOaep => "RSA-OAEP",
			Self::RsaOaep256 => "RSA-OAEP-256",
		}
	}

	/// Interpreta el nombre exacto de un algoritmo admitido; cualquier otro
	/// (incluido `none`) se rechaza.
	pub fn parse(raw: &str) -> Result<Self, DomainError> {
		Self::ALL
			.into_iter()
			.find(|alg| alg.as_str() == raw)
			.ok_or_else(|| DomainError::invalid_key("algoritmo no admitido"))
	}

	pub fn key_use(&self) -> KeyUse {
		match self {
			Self::Rs256 | Self::Es256 | Self::EdDsa => KeyUse::Signature,
			Self::RsaOaep | Self::RsaOaep256 => KeyUse::Encryption,
		}
	}

	/// `kty` de las claves de este algoritmo (FR-004).
	pub fn key_type(&self) -> KeyType {
		match self {
			Self::Rs256 | Self::RsaOaep | Self::RsaOaep256 => KeyType::Rsa,
			Self::Es256 => KeyType::Ec,
			Self::EdDsa => KeyType::Okp,
		}
	}

	/// `crv` de las claves de este algoritmo, si es de curva elíptica.
	pub fn curve(&self) -> Option<&'static str> {
		match self {
			Self::Es256 => Some("P-256"),
			Self::EdDsa => Some("Ed25519"),
			_ => None,
		}
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	// BR-001 / BR-002: el catálogo son exactamente cinco algoritmos
	#[test]
	fn the_catalog_has_three_signing_and_two_encryption_algorithms() {
		assert_eq!(Algorithm::ALL.len(), 5);
		for alg in Algorithm::SIGNING {
			assert_eq!(alg.key_use(), KeyUse::Signature);
		}
		for alg in Algorithm::ENCRYPTION {
			assert_eq!(alg.key_use(), KeyUse::Encryption);
		}
	}

	#[test]
	fn names_round_trip_and_unknown_ones_are_rejected() {
		for alg in Algorithm::ALL {
			assert_eq!(Algorithm::parse(alg.as_str()).unwrap(), alg);
		}
		for bad in ["none", "HS256", "rs256", "", "RSA-OAEP-512", "ES384"] {
			assert!(Algorithm::parse(bad).is_err(), "{bad}");
		}
	}

	// BR-003 / FR-004: tipo de clave y curva por algoritmo
	#[test]
	fn each_algorithm_fixes_its_key_type_and_curve() {
		assert_eq!(Algorithm::Rs256.key_type(), KeyType::Rsa);
		assert_eq!(Algorithm::RsaOaep.key_type(), KeyType::Rsa);
		assert_eq!(Algorithm::RsaOaep256.key_type(), KeyType::Rsa);
		assert_eq!(Algorithm::Es256.key_type(), KeyType::Ec);
		assert_eq!(Algorithm::Es256.curve(), Some("P-256"));
		assert_eq!(Algorithm::EdDsa.key_type(), KeyType::Okp);
		assert_eq!(Algorithm::EdDsa.curve(), Some("Ed25519"));
		assert_eq!(Algorithm::Rs256.curve(), None);
	}

	#[test]
	fn key_use_round_trips() {
		assert_eq!(KeyUse::parse("sig").unwrap(), KeyUse::Signature);
		assert_eq!(KeyUse::parse("enc").unwrap(), KeyUse::Encryption);
		assert!(KeyUse::parse("other").is_err());
		assert_eq!(KeyType::Okp.as_str(), "OKP");
	}
}
