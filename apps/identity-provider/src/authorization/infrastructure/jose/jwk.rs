//! Public keys of a JWK Set (RFC 7517) owned by others. A key that does not
//! fit is skipped, never adapted.

use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use rsa::BoxedUint;
use serde_json::{Map, Value};

use crate::authorization::application::ports::JwkSet;

/// RFC 7518, 3.3 and 4.3: 2048 bits or more. The upper bound keeps the cost
/// of a verification under control.
const MIN_RSA_BITS: usize = 2048;
const MAX_RSA_BITS: usize = 4096;

pub(super) type Jwk = Map<String, Value>;

pub(super) fn keys(set: &JwkSet) -> impl Iterator<Item = &Jwk> {
	set.0
		.get("keys")
		.and_then(Value::as_array)
		.into_iter()
		.flatten()
		.filter_map(Value::as_object)
}

pub(super) fn text<'a>(jwk: &'a Jwk, name: &str) -> Option<&'a str> {
	jwk.get(name).and_then(Value::as_str)
}

/// `use`, `key_ops` and `alg`, when present, must allow the operation.
pub(super) fn permits(jwk: &Jwk, usage: &str, operations: &[&str], alg: &str) -> bool {
	let admits = |name: &str, expected: &str| {
		jwk.get(name)
			.is_none_or(|value| value.as_str() == Some(expected))
	};
	let operation_allowed = jwk.get("key_ops").is_none_or(|ops| {
		ops.as_array().is_some_and(|ops| {
			ops.iter()
				.filter_map(Value::as_str)
				.any(|op| operations.contains(&op))
		})
	});
	admits("use", usage) && admits("alg", alg) && operation_allowed
}

fn bytes(jwk: &Jwk, name: &str) -> Option<Vec<u8>> {
	URL_SAFE_NO_PAD.decode(text(jwk, name)?).ok()
}

pub(super) fn rsa_key(jwk: &Jwk) -> Option<rsa::PublicKey> {
	if text(jwk, "kty") != Some("RSA") {
		return None;
	}
	let modulus = bytes(jwk, "n")?;
	let modulus = &modulus[modulus.iter().position(|b| *b != 0)?..];
	let bits = modulus.len() * 8 - modulus[0].leading_zeros() as usize;
	if !(MIN_RSA_BITS..=MAX_RSA_BITS).contains(&bits) {
		return None;
	}
	rsa::PublicKey::new(
		BoxedUint::from_be_slice_vartime(modulus),
		BoxedUint::from_be_slice_vartime(&bytes(jwk, "e")?),
	)
	.ok()
}

pub(super) fn p256_key(jwk: &Jwk) -> Option<p256::ecdsa::VerifyingKey> {
	if text(jwk, "kty") != Some("EC") || text(jwk, "crv") != Some("P-256") {
		return None;
	}
	let (x, y) = (bytes(jwk, "x")?, bytes(jwk, "y")?);
	if x.len() != 32 || y.len() != 32 {
		return None;
	}
	// Uncompressed SEC1 point; the constructor checks it is on the curve.
	let point = [&[0x04], x.as_slice(), y.as_slice()].concat();
	p256::ecdsa::VerifyingKey::from_sec1_bytes(&point).ok()
}

pub(super) fn ed25519_key(jwk: &Jwk) -> Option<ed25519_dalek::VerifyingKey> {
	if text(jwk, "kty") != Some("OKP") || text(jwk, "crv") != Some("Ed25519") {
		return None;
	}
	let x: [u8; 32] = bytes(jwk, "x")?.try_into().ok()?;
	ed25519_dalek::VerifyingKey::from_bytes(&x).ok()
}
