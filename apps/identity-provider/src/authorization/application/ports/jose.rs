//! JOSE operations with keys of others: verifying JWS and encrypting JWE.
//! Signing and decrypting with the keys of the Identity Provider belong to
//! `key-management` (see [`super::TokenSigner`]).

use serde_json::Value;
use thiserror::Error;

/// Largest compact JWS that is examined (the limit of `request`, BR-028).
pub const MAX_JWS_BYTES: usize = 64 * 1024;

/// Signature algorithms of the catalog (BR-014 of `client-registry`). `none`
/// is deliberately not one of them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SigningAlg {
	Rs256,
	Es256,
	EdDsa,
}

impl SigningAlg {
	pub const ALL: [Self; 3] = [Self::Rs256, Self::Es256, Self::EdDsa];

	pub fn as_str(&self) -> &'static str {
		match self {
			Self::Rs256 => "RS256",
			Self::Es256 => "ES256",
			Self::EdDsa => "EdDSA",
		}
	}

	pub fn parse(raw: &str) -> Option<Self> {
		Self::ALL.into_iter().find(|alg| alg.as_str() == raw)
	}
}

/// Key management algorithms of a JWE (BR-002 of `key-management`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeyWrapAlg {
	RsaOaep,
	RsaOaep256,
}

impl KeyWrapAlg {
	pub fn as_str(&self) -> &'static str {
		match self {
			Self::RsaOaep => "RSA-OAEP",
			Self::RsaOaep256 => "RSA-OAEP-256",
		}
	}

	pub fn parse(raw: &str) -> Option<Self> {
		[Self::RsaOaep, Self::RsaOaep256]
			.into_iter()
			.find(|alg| alg.as_str() == raw)
	}
}

/// Content encryption algorithms of a JWE (BR-002 of `key-management`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ContentEnc {
	A128CbcHs256,
	A256Gcm,
}

impl ContentEnc {
	pub fn as_str(&self) -> &'static str {
		match self {
			Self::A128CbcHs256 => "A128CBC-HS256",
			Self::A256Gcm => "A256GCM",
		}
	}

	pub fn parse(raw: &str) -> Option<Self> {
		[Self::A128CbcHs256, Self::A256Gcm]
			.into_iter()
			.find(|enc| enc.as_str() == raw)
	}
}

/// The registered `*_encrypted_response_alg` and `_enc` of a client.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Encryption {
	pub alg: KeyWrapAlg,
	pub enc: ContentEnc,
}

/// A JWK Set with public keys.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JwkSet(pub Value);

/// The protected header of a compact JWS, **not verified**.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JwsHeader {
	pub alg: String,
	pub kid: Option<String>,
	pub typ: Option<String>,
}

/// A JWS whose signature was verified. The claims still have to be checked by
/// the use case.
#[derive(Clone, PartialEq, Eq)]
pub struct VerifiedJws {
	pub alg: SigningAlg,
	pub typ: Option<String>,
	pub payload: Vec<u8>,
}

impl std::fmt::Debug for VerifiedJws {
	fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
		f.debug_struct("VerifiedJws")
			.field("alg", &self.alg)
			.field("typ", &self.typ)
			.field("payload", &"<redacted>")
			.finish()
	}
}

/// Why a JOSE operation failed. It never carries token or key material.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum JoseError {
	#[error("malformed or unsupported JOSE object")]
	Malformed,
	#[error("algorithm not allowed")]
	Algorithm,
	/// No key of the set can be used with the `alg` and `kid` of the header.
	#[error("no usable verification key")]
	UnknownKey,
	#[error("invalid signature")]
	Signature,
	#[error("no usable encryption key")]
	NoEncryptionKey,
	#[error("encryption failed")]
	Encryption,
}

pub trait Jose: Send + Sync {
	/// The header of a compact JWS, to choose a policy. Nothing is trusted.
	fn header(&self, compact: &str) -> Result<JwsHeader, JoseError>;

	/// Verifies with a key of `keys` and only with an `alg` of `allowed`.
	/// Keys or certificates inside the header are ignored.
	fn verify(
		&self,
		compact: &str,
		keys: &JwkSet,
		allowed: &[SigningAlg],
	) -> Result<VerifiedJws, JoseError>;

	/// The payload of an unsecured JWS (`alg` `none`, empty signature). Only
	/// for request objects of a client that registered `none`.
	fn unsigned(&self, compact: &str) -> Result<Vec<u8>, JoseError>;

	/// A compact JWE for a key of `keys`. `cty` is `JWT` for a nested token.
	fn encrypt(
		&self,
		payload: &[u8],
		cty: Option<&str>,
		with: Encryption,
		keys: &JwkSet,
	) -> Result<String, JoseError>;
}
