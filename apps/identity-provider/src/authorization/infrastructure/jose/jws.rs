//! Compact JWS (RFC 7515) with RS256, ES256 (RFC 7518) and EdDSA (RFC 8037).

use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use p256::ecdsa::signature::Verifier as _;
use serde_json::{Map, Value};
use sha2::Sha256;

use super::jwk::{self, Jwk};
use crate::authorization::application::ports::{
	JoseError, JwkSet, JwsHeader, MAX_JWS_BYTES, SigningAlg, VerifiedJws,
};

/// Most keys tried for one signature (a header without `kid`).
const MAX_CANDIDATES: usize = 10;

struct Compact<'a> {
	header: JwsHeader,
	/// `BASE64URL(header) "." BASE64URL(payload)`, what is signed.
	signing_input: &'a str,
	payload: Vec<u8>,
	signature: Vec<u8>,
}

fn decode(part: &str) -> Result<Vec<u8>, JoseError> {
	URL_SAFE_NO_PAD
		.decode(part)
		.map_err(|_| JoseError::Malformed)
}

fn parse(compact: &str) -> Result<Compact<'_>, JoseError> {
	if compact.len() > MAX_JWS_BYTES {
		return Err(JoseError::Malformed);
	}
	let (signing_input, signature) = compact.rsplit_once('.').ok_or(JoseError::Malformed)?;
	let (protected, payload) = signing_input.split_once('.').ok_or(JoseError::Malformed)?;
	if payload.contains('.') {
		return Err(JoseError::Malformed);
	}
	let header: Map<String, Value> =
		serde_json::from_slice(&decode(protected)?).map_err(|_| JoseError::Malformed)?;
	// No extension is understood (RFC 7515, 4.1.11), nor compression or an
	// unencoded payload (RFC 7797).
	if ["crit", "zip", "b64"]
		.iter()
		.any(|name| header.contains_key(*name))
	{
		return Err(JoseError::Malformed);
	}
	let member = |name: &str| match header.get(name) {
		None => Ok(None),
		Some(Value::String(value)) => Ok(Some(value.clone())),
		Some(_) => Err(JoseError::Malformed),
	};
	Ok(Compact {
		header: JwsHeader {
			alg: member("alg")?.ok_or(JoseError::Malformed)?,
			kid: member("kid")?,
			typ: member("typ")?,
		},
		signing_input,
		payload: decode(payload)?,
		signature: decode(signature)?,
	})
}

pub(super) fn header(compact: &str) -> Result<JwsHeader, JoseError> {
	parse(compact).map(|jws| jws.header)
}

/// Whether the key is of the type of `alg`; then whether it signed.
fn check(alg: SigningAlg, key: &Jwk, input: &[u8], signature: &[u8]) -> Option<bool> {
	match alg {
		SigningAlg::Rs256 => {
			jwk::rsa_key(key).map(|key| key.pkcs1v15_verify::<Sha256>(input, signature).is_ok())
		}
		SigningAlg::Es256 => jwk::p256_key(key).map(|key| {
			p256::ecdsa::Signature::from_slice(signature)
				.is_ok_and(|signature| key.verify(input, &signature).is_ok())
		}),
		SigningAlg::EdDsa => jwk::ed25519_key(key).map(|key| {
			ed25519_dalek::Signature::from_slice(signature)
				.is_ok_and(|signature| key.verify_strict(input, &signature).is_ok())
		}),
	}
}

pub(super) fn verify(
	compact: &str,
	keys: &JwkSet,
	allowed: &[SigningAlg],
) -> Result<VerifiedJws, JoseError> {
	let jws = parse(compact)?;
	let alg = SigningAlg::parse(&jws.header.alg)
		.filter(|alg| allowed.contains(alg))
		.ok_or(JoseError::Algorithm)?;
	let candidates = jwk::keys(keys)
		.filter(|key| {
			jws.header
				.kid
				.as_deref()
				.is_none_or(|kid| jwk::text(key, "kid") == Some(kid))
		})
		.filter(|key| jwk::permits(key, "sig", &["verify"], alg.as_str()));
	let mut tried = 0;
	for key in candidates {
		let Some(valid) = check(alg, key, jws.signing_input.as_bytes(), &jws.signature) else {
			continue;
		};
		if valid {
			return Ok(VerifiedJws {
				alg,
				typ: jws.header.typ,
				payload: jws.payload,
			});
		}
		tried += 1;
		if tried == MAX_CANDIDATES {
			break;
		}
	}
	Err(if tried == 0 {
		JoseError::UnknownKey
	} else {
		JoseError::Signature
	})
}

pub(super) fn unsigned(compact: &str) -> Result<Vec<u8>, JoseError> {
	let jws = parse(compact)?;
	if jws.header.alg != "none" {
		return Err(JoseError::Algorithm);
	}
	if !jws.signature.is_empty() {
		return Err(JoseError::Malformed);
	}
	Ok(jws.payload)
}
