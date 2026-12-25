//! Compact JWE (RFC 7516) for a key of a client: RSA-OAEP or RSA-OAEP-256
//! with A128CBC-HS256 or A256GCM (RFC 7518).

use aes::Aes128;
use aes_gcm::aead::{Aead, KeyInit, Payload};
use aes_gcm::{Aes256Gcm, Nonce};
use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use cbc::cipher::block_padding::Pkcs7;
use cbc::cipher::{BlockModeEncrypt, KeyIvInit};
use hmac::{Hmac, Mac};
use serde_json::{Map, Value};
use sha2::Sha256;
use zeroize::Zeroizing;

use super::jwk;
use crate::authorization::application::ports::{
	ContentEnc, Encryption, Entropy, JoseError, JwkSet, KeyWrapAlg,
};

/// Both `enc` values use a 256-bit content encryption key.
const CEK_LEN: usize = 32;
const TAG_LEN: usize = 16;

type Sealed = (Vec<u8>, Vec<u8>);

/// Content encryption of RFC 7518, 5.2: returns the ciphertext and the tag.
/// `cek` is `MAC_KEY` (16) followed by `ENC_KEY` (16). The IV must be fresh
/// and random for every message.
pub fn a128cbc_hs256_encrypt(
	cek: &[u8],
	iv: &[u8],
	aad: &[u8],
	plaintext: &[u8],
) -> Result<Sealed, JoseError> {
	if cek.len() != CEK_LEN {
		return Err(JoseError::Encryption);
	}
	let (mac_key, enc_key) = cek.split_at(16);
	let ciphertext = cbc::Encryptor::<Aes128>::new_from_slices(enc_key, iv)
		.map_err(|_| JoseError::Encryption)?
		.encrypt_padded_vec::<Pkcs7>(plaintext);
	let mut mac = Hmac::<Sha256>::new_from_slice(mac_key).map_err(|_| JoseError::Encryption)?;
	mac.update(aad);
	mac.update(iv);
	mac.update(&ciphertext);
	// AL: length of the AAD in bits, 64-bit big-endian.
	let aad_bits = u64::try_from(aad.len())
		.ok()
		.and_then(|len| len.checked_mul(8))
		.ok_or(JoseError::Encryption)?;
	mac.update(&aad_bits.to_be_bytes());
	let tag = mac.finalize().into_bytes()[..TAG_LEN].to_vec();
	Ok((ciphertext, tag))
}

fn a256gcm_encrypt(
	cek: &[u8],
	iv: &[u8],
	aad: &[u8],
	plaintext: &[u8],
) -> Result<Sealed, JoseError> {
	let cipher = Aes256Gcm::new_from_slice(cek).map_err(|_| JoseError::Encryption)?;
	let nonce = Nonce::try_from(iv).map_err(|_| JoseError::Encryption)?;
	let mut ciphertext = cipher
		.encrypt(
			&nonce,
			Payload {
				msg: plaintext,
				aad,
			},
		)
		.map_err(|_| JoseError::Encryption)?;
	let tag = ciphertext.split_off(ciphertext.len() - TAG_LEN);
	Ok((ciphertext, tag))
}

/// The first RSA key of the set that may wrap keys, preferring the ones that
/// say `use` `enc`.
fn recipient(keys: &JwkSet, alg: KeyWrapAlg) -> Option<(rsa::PublicKey, Option<&str>)> {
	let mut candidates: Vec<_> = jwk::keys(keys)
		.filter(|key| jwk::permits(key, "enc", &["wrapKey", "encrypt"], alg.as_str()))
		.collect();
	candidates.sort_by_key(|key| jwk::text(key, "use") != Some("enc"));
	candidates
		.into_iter()
		.find_map(|key| Some((jwk::rsa_key(key)?, jwk::text(key, "kid"))))
}

pub(super) fn encrypt(
	entropy: &dyn Entropy,
	payload: &[u8],
	cty: Option<&str>,
	with: Encryption,
	keys: &JwkSet,
) -> Result<String, JoseError> {
	let (key, kid) = recipient(keys, with.alg).ok_or(JoseError::NoEncryptionKey)?;
	let mut cek = Zeroizing::new([0_u8; CEK_LEN]);
	entropy
		.fill(cek.as_mut())
		.map_err(|_| JoseError::Encryption)?;
	let mut iv = vec![
		0_u8;
		match with.enc {
			ContentEnc::A128CbcHs256 => 16,
			ContentEnc::A256Gcm => 12,
		}
	];
	entropy.fill(&mut iv).map_err(|_| JoseError::Encryption)?;
	let encrypted_key = match with.alg {
		// RSA-OAEP is defined with SHA-1 (RFC 7518, 4.3).
		KeyWrapAlg::RsaOaep => key.oaep_encrypt::<sha1::Sha1>(cek.as_ref()),
		KeyWrapAlg::RsaOaep256 => key.oaep_encrypt::<Sha256>(cek.as_ref()),
	}
	.map_err(|_| JoseError::Encryption)?;

	let mut header = Map::new();
	header.insert("alg".to_owned(), with.alg.as_str().into());
	header.insert("enc".to_owned(), with.enc.as_str().into());
	if let Some(kid) = kid {
		header.insert("kid".to_owned(), kid.into());
	}
	if let Some(cty) = cty {
		header.insert("cty".to_owned(), cty.into());
	}
	let protected = URL_SAFE_NO_PAD.encode(Value::Object(header).to_string());
	let (ciphertext, tag) = match with.enc {
		ContentEnc::A128CbcHs256 => {
			a128cbc_hs256_encrypt(cek.as_ref(), &iv, protected.as_bytes(), payload)?
		}
		ContentEnc::A256Gcm => a256gcm_encrypt(cek.as_ref(), &iv, protected.as_bytes(), payload)?,
	};
	Ok([
		protected,
		URL_SAFE_NO_PAD.encode(encrypted_key),
		URL_SAFE_NO_PAD.encode(iv),
		URL_SAFE_NO_PAD.encode(ciphertext),
		URL_SAFE_NO_PAD.encode(tag),
	]
	.join("."))
}
