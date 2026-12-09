//! Primitivas de JOSE con RustCrypto (RFC 7515, 7516, 7518, 8037). Sin
//! OpenSSL ni código inseguro. Las claves privadas llegan como PKCS#8 DER.

use aes::Aes128;
use aes_gcm::aead::{Aead, KeyInit, Payload};
use aes_gcm::{Aes256Gcm, Nonce};
use cbc::cipher::block_padding::Pkcs7;
use cbc::cipher::{BlockModeDecrypt, KeyIvInit};
use ed25519_dalek::SigningKey as Ed25519SigningKey;
use ed25519_dalek::pkcs8::DecodePrivateKey as _;
use hmac::{Hmac, Mac};
use p256::ecdsa::SigningKey as P256SigningKey;
use p256::ecdsa::signature::Signer as _;
use sha2::Sha256;
use zeroize::Zeroizing;

use crate::key_management::application::ports::{JoseCrypto, JoseCryptoError};
use crate::key_management::domain::{Algorithm, ContentEncryption, PrivateKeyDer};

type HmacSha256 = Hmac<Sha256>;
type Aes128CbcDec = cbc::Decryptor<Aes128>;

/// Implementación de [`JoseCrypto`] sobre RustCrypto.
#[derive(Debug, Clone, Copy, Default)]
pub struct RustCryptoJose;

impl JoseCrypto for RustCryptoJose {
	fn sign(
		&self,
		algorithm: Algorithm,
		key: &PrivateKeyDer,
		signing_input: &[u8],
	) -> Result<Vec<u8>, JoseCryptoError> {
		match algorithm {
			Algorithm::Rs256 => {
				let key =
					rsa::PrivateKey::from_pkcs8_der(key.expose()).map_err(|_| JoseCryptoError)?;
				key.pkcs1v15_sign::<Sha256>(signing_input)
					.map_err(|_| JoseCryptoError)
			}
			Algorithm::Es256 => {
				let key =
					P256SigningKey::from_pkcs8_der(key.expose()).map_err(|_| JoseCryptoError)?;
				let signature: p256::ecdsa::Signature = key.sign(signing_input);
				// RFC 7518, 3.4: R || S de 32 bytes cada uno.
				Ok(signature.to_bytes().to_vec())
			}
			Algorithm::EdDsa => {
				let key =
					Ed25519SigningKey::from_pkcs8_der(key.expose()).map_err(|_| JoseCryptoError)?;
				Ok(ed25519_dalek::Signer::sign(&key, signing_input)
					.to_bytes()
					.to_vec())
			}
			Algorithm::RsaOaep | Algorithm::RsaOaep256 => Err(JoseCryptoError),
		}
	}

	fn unwrap_cek(
		&self,
		algorithm: Algorithm,
		key: &PrivateKeyDer,
		encrypted_key: &[u8],
	) -> Result<Zeroizing<Vec<u8>>, JoseCryptoError> {
		let key = rsa::PrivateKey::from_pkcs8_der(key.expose()).map_err(|_| JoseCryptoError)?;
		let cek = match algorithm {
			// RSA-OAEP usa SHA-1 (RFC 7518, 4.3); RSA-OAEP-256, SHA-256.
			Algorithm::RsaOaep => key.oaep_decrypt::<sha1::Sha1>(encrypted_key),
			Algorithm::RsaOaep256 => key.oaep_decrypt::<Sha256>(encrypted_key),
			_ => return Err(JoseCryptoError),
		};
		cek.map(Zeroizing::new).map_err(|_| JoseCryptoError)
	}

	fn decrypt_content(
		&self,
		enc: ContentEncryption,
		cek: &[u8],
		iv: &[u8],
		aad: &[u8],
		ciphertext: &[u8],
		tag: &[u8],
	) -> Result<Vec<u8>, JoseCryptoError> {
		if cek.len() != enc.cek_len() || iv.len() != enc.iv_len() || tag.len() != enc.tag_len() {
			return Err(JoseCryptoError);
		}
		match enc {
			ContentEncryption::A256Gcm => {
				let cipher = Aes256Gcm::new_from_slice(cek).map_err(|_| JoseCryptoError)?;
				let nonce = Nonce::try_from(iv).map_err(|_| JoseCryptoError)?;
				let mut sealed = Vec::with_capacity(ciphertext.len() + tag.len());
				sealed.extend_from_slice(ciphertext);
				sealed.extend_from_slice(tag);
				cipher
					.decrypt(&nonce, Payload { msg: &sealed, aad })
					.map_err(|_| JoseCryptoError)
			}
			ContentEncryption::A128CbcHs256 => {
				// RFC 7518, 5.2.2.2: CEK = MAC_KEY (16) || ENC_KEY (16).
				let (mac_key, enc_key) = cek.split_at(16);
				let mut mac = HmacSha256::new_from_slice(mac_key).map_err(|_| JoseCryptoError)?;
				mac.update(aad);
				mac.update(iv);
				mac.update(ciphertext);
				// AL: longitud de la AAD en bits, 64 bits big-endian.
				let aad_bits = u64::try_from(aad.len())
					.map_err(|_| JoseCryptoError)?
					.checked_mul(8)
					.ok_or(JoseCryptoError)?;
				mac.update(&aad_bits.to_be_bytes());
				// La etiqueta son los 16 primeros bytes; se compara en
				// tiempo constante y **antes** de descifrar.
				mac.verify_truncated_left(tag)
					.map_err(|_| JoseCryptoError)?;
				Aes128CbcDec::new_from_slices(enc_key, iv)
					.map_err(|_| JoseCryptoError)?
					.decrypt_padded_vec::<Pkcs7>(ciphertext)
					.map_err(|_| JoseCryptoError)
			}
		}
	}
}

#[cfg(test)]
mod tests {
	use base64::Engine;
	use base64::engine::general_purpose::URL_SAFE_NO_PAD as B64;
	use cbc::cipher::BlockModeEncrypt;
	use ed25519_dalek::Verifier as _;
	use ed25519_dalek::pkcs8::EncodePrivateKey as _;

	use super::*;
	use crate::key_management::application::ports::KeyGenerator as _;
	use crate::key_management::domain::PublicJwk;
	use crate::key_management::infrastructure::crypto::RustCryptoKeyGenerator;

	fn b64(raw: &str) -> Vec<u8> {
		B64.decode(raw).unwrap()
	}

	// RFC 8037, A.4: firma Ed25519 de un JWS (EdDSA es determinista)
	#[test]
	fn rfc8037_a4_ed25519_signature_matches_the_vector() {
		let seed: [u8; 32] = b64("nWGxne_9WmC6hEr0kuwsxERJxWl7MmkZcDusAxyuf2A")
			.try_into()
			.unwrap();
		let signing = Ed25519SigningKey::from_bytes(&seed);
		assert_eq!(
			signing.verifying_key().as_bytes().as_slice(),
			b64("11qYAYKxCrfVS_7TyWQHOg7hcvPapiMlrwIaaPcHURo")
		);
		let der = PrivateKeyDer::new(signing.to_pkcs8_der().unwrap().as_bytes().to_vec()).unwrap();
		let input = "eyJhbGciOiJFZERTQSJ9.RXhhbXBsZSBvZiBFZDI1NTE5IHNpZ25pbmc";
		let signature = RustCryptoJose
			.sign(Algorithm::EdDsa, &der, input.as_bytes())
			.unwrap();
		assert_eq!(
			B64.encode(signature),
			"hgyY0il_MGCjP0JzlnLWG1PPOt7-09PGcvMg3AIbQR6dWbhijcNR4ki4iylGjg5BhVsPt9g7sVvpAr_MuM0KAg"
		);
	}

	// RFC 7515, A.3: la firma ES256 del RFC se verifica con la clave
	// pública del RFC (ECDSA no determinista: no se compara byte a byte)
	#[test]
	fn rfc7515_a3_es256_vector_verifies_with_the_rfc_key() {
		use p256::ecdsa::signature::Verifier as _;
		use p256::ecdsa::{Signature, VerifyingKey};
		let mut sec1 = vec![0x04];
		sec1.extend(b64("f83OJ3D2xF1Bg8vub9tLe1gHMzV76e8Tus9uPHvRVEU"));
		sec1.extend(b64("x_FEzRu9m36HLN_tue659LNpXW6pCyStikYjKIWI5a0"));
		let verifying = VerifyingKey::from_sec1_bytes(&sec1).unwrap();
		let input = "eyJhbGciOiJFUzI1NiJ9.eyJpc3MiOiJqb2UiLA0KICJleHAiOjEzMDA4MTkzODAsDQogImh0dHA6Ly9leGFtcGxlLmNvbS9pc19yb290Ijp0cnVlfQ";
		let signature = Signature::from_slice(&b64(
			"DtEhU3ljbEg8L38VWAfUAqOyKAM6-Xx-F4GawxaepmXFCgfTjDxw5djxLa8ISlSApmWQxfKTUJqPP3-Kg6NU1Q",
		))
		.unwrap();
		assert!(verifying.verify(input.as_bytes(), &signature).is_ok());
	}

	// FR-021: cada firma se verifica con la clave pública y con el formato
	// de JWS (RS256 PKCS#1 v1.5, ES256 R||S de 64 bytes, EdDSA de 64 bytes)
	#[tokio::test]
	async fn signatures_verify_with_the_public_key_in_jws_format() {
		let input = b"eyJhbGciOiJSUzI1NiJ9.eyJzdWIiOiJ1LTEifQ";
		let pair = RustCryptoKeyGenerator
			.generate(Algorithm::Rs256)
			.await
			.unwrap();
		let signature = RustCryptoJose
			.sign(Algorithm::Rs256, &pair.private_key, input)
			.unwrap();
		assert_eq!(signature.len(), 256);
		let key = rsa::PrivateKey::from_pkcs8_der(pair.private_key.expose()).unwrap();
		assert!(
			key.to_public_key()
				.pkcs1v15_verify::<Sha256>(input, &signature)
				.is_ok()
		);

		let pair = RustCryptoKeyGenerator
			.generate(Algorithm::Es256)
			.await
			.unwrap();
		let signature = RustCryptoJose
			.sign(Algorithm::Es256, &pair.private_key, input)
			.unwrap();
		assert_eq!(signature.len(), 64);
		let PublicJwk::EcP256 { x, y } = &pair.public_jwk else {
			panic!("EC")
		};
		let mut sec1 = vec![0x04];
		sec1.extend(b64(x));
		sec1.extend(b64(y));
		let verifying = p256::ecdsa::VerifyingKey::from_sec1_bytes(&sec1).unwrap();
		let parsed = p256::ecdsa::Signature::from_slice(&signature).unwrap();
		assert!(p256::ecdsa::signature::Verifier::verify(&verifying, input, &parsed).is_ok());

		let pair = RustCryptoKeyGenerator
			.generate(Algorithm::EdDsa)
			.await
			.unwrap();
		let signature = RustCryptoJose
			.sign(Algorithm::EdDsa, &pair.private_key, input)
			.unwrap();
		assert_eq!(signature.len(), 64);
		let PublicJwk::OkpEd25519 { x } = &pair.public_jwk else {
			panic!("OKP")
		};
		let verifying =
			ed25519_dalek::VerifyingKey::from_bytes(&b64(x).try_into().unwrap()).unwrap();
		let parsed = ed25519_dalek::Signature::from_slice(&signature).unwrap();
		assert!(verifying.verify(input, &parsed).is_ok());
	}

	// FR-022: una clave de cifrado no firma; material roto no firma
	#[tokio::test]
	async fn encryption_algorithms_and_broken_material_do_not_sign() {
		let pair = RustCryptoKeyGenerator
			.generate(Algorithm::RsaOaep)
			.await
			.unwrap();
		assert!(
			RustCryptoJose
				.sign(Algorithm::RsaOaep, &pair.private_key, b"x")
				.is_err()
		);
		let broken = PrivateKeyDer::new(vec![1, 2, 3]).unwrap();
		for alg in Algorithm::SIGNING {
			assert!(RustCryptoJose.sign(alg, &broken, b"x").is_err(), "{alg:?}");
		}
	}

	/// Cifra el contenido como lo haría un cliente (A128CBC-HS256).
	fn seal_cbc(cek: &[u8], iv: &[u8], aad: &[u8], plaintext: &[u8]) -> (Vec<u8>, Vec<u8>) {
		let (mac_key, enc_key) = cek.split_at(16);
		let ciphertext = cbc::Encryptor::<Aes128>::new_from_slices(enc_key, iv)
			.unwrap()
			.encrypt_padded_vec::<Pkcs7>(plaintext);
		let mut mac = HmacSha256::new_from_slice(mac_key).unwrap();
		mac.update(aad);
		mac.update(iv);
		mac.update(&ciphertext);
		mac.update(&(u64::try_from(aad.len()).unwrap() * 8).to_be_bytes());
		let tag = mac.finalize().into_bytes()[..16].to_vec();
		(ciphertext, tag)
	}

	fn seal_gcm(cek: &[u8], iv: &[u8], aad: &[u8], plaintext: &[u8]) -> (Vec<u8>, Vec<u8>) {
		let cipher = Aes256Gcm::new_from_slice(cek).unwrap();
		let mut sealed = cipher
			.encrypt(
				&Nonce::try_from(iv).unwrap(),
				Payload {
					msg: plaintext,
					aad,
				},
			)
			.unwrap();
		let tag = sealed.split_off(sealed.len() - 16);
		(sealed, tag)
	}

	// FR-023: el contenido cifrado por un cliente se descifra con ambos enc
	#[test]
	fn content_round_trips_with_both_encs() {
		let cek = [7_u8; 32];
		let aad = b"eyJhbGciOiJSU0EtT0FFUCJ9";
		let plaintext = b"{\"response_type\":\"code\",\"client_id\":\"abc\"}";
		let (ct, tag) = seal_gcm(&cek, &[9; 12], aad, plaintext);
		assert_eq!(
			RustCryptoJose
				.decrypt_content(ContentEncryption::A256Gcm, &cek, &[9; 12], aad, &ct, &tag)
				.unwrap(),
			plaintext
		);
		let (ct, tag) = seal_cbc(&cek, &[3; 16], aad, plaintext);
		assert_eq!(
			RustCryptoJose
				.decrypt_content(
					ContentEncryption::A128CbcHs256,
					&cek,
					&[3; 16],
					aad,
					&ct,
					&tag
				)
				.unwrap(),
			plaintext
		);
	}

	// FR-024: texto, etiqueta, AAD o IV alterados se rechazan
	#[test]
	fn tampering_is_rejected_for_both_encs() {
		let cek = [7_u8; 32];
		let aad = b"cabecera";
		for (enc, iv_len) in [
			(ContentEncryption::A256Gcm, 12),
			(ContentEncryption::A128CbcHs256, 16),
		] {
			let iv = vec![5_u8; iv_len];
			let (ct, tag) = match enc {
				ContentEncryption::A256Gcm => seal_gcm(&cek, &iv, aad, b"secreto"),
				ContentEncryption::A128CbcHs256 => seal_cbc(&cek, &iv, aad, b"secreto"),
			};
			let open = |cek: &[u8], iv: &[u8], aad: &[u8], ct: &[u8], tag: &[u8]| {
				RustCryptoJose.decrypt_content(enc, cek, iv, aad, ct, tag)
			};
			assert!(open(&cek, &iv, aad, &ct, &tag).is_ok());
			let mut bad_ct = ct.clone();
			bad_ct[0] ^= 1;
			assert!(open(&cek, &iv, aad, &bad_ct, &tag).is_err(), "{enc:?} ct");
			let mut bad_tag = tag.clone();
			bad_tag[0] ^= 1;
			assert!(open(&cek, &iv, aad, &ct, &bad_tag).is_err(), "{enc:?} tag");
			assert!(open(&cek, &iv, b"otra", &ct, &tag).is_err(), "{enc:?} aad");
			let mut bad_iv = iv.clone();
			bad_iv[0] ^= 1;
			assert!(open(&cek, &bad_iv, aad, &ct, &tag).is_err(), "{enc:?} iv");
			assert!(open(&[8; 32], &iv, aad, &ct, &tag).is_err(), "{enc:?} cek");
			assert!(
				open(&cek[..16], &iv, aad, &ct, &tag).is_err(),
				"{enc:?} len"
			);
		}
	}

	// BR-002: RSA-OAEP (SHA-1) y RSA-OAEP-256 (SHA-256) recuperan la CEK y no
	// se confunden entre sí
	#[tokio::test]
	async fn rsa_oaep_variants_unwrap_the_cek_and_are_not_interchangeable() {
		let pair = RustCryptoKeyGenerator
			.generate(Algorithm::RsaOaep)
			.await
			.unwrap();
		let public = rsa::PrivateKey::from_pkcs8_der(pair.private_key.expose())
			.unwrap()
			.to_public_key();
		let cek = [0x42_u8; 32];
		let sha1 = public.oaep_encrypt::<sha1::Sha1>(&cek).unwrap();
		let sha256 = public.oaep_encrypt::<Sha256>(&cek).unwrap();
		let unwrap = |alg, ek: &[u8]| RustCryptoJose.unwrap_cek(alg, &pair.private_key, ek);
		assert_eq!(unwrap(Algorithm::RsaOaep, &sha1).unwrap().as_slice(), cek);
		assert_eq!(
			unwrap(Algorithm::RsaOaep256, &sha256).unwrap().as_slice(),
			cek
		);
		assert!(unwrap(Algorithm::RsaOaep256, &sha1).is_err());
		assert!(unwrap(Algorithm::RsaOaep, &sha256).is_err());
		assert!(unwrap(Algorithm::Rs256, &sha1).is_err());
		assert!(unwrap(Algorithm::RsaOaep, &sha1[..100]).is_err());
	}
}
