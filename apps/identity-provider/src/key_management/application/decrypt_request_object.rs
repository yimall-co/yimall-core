//! Descifrado de request objects JWE para `authorization` (US-005,
//! FR-023, FR-024, FR-025, BR-013).
//!
//! JWE compacto (RFC 7516): `cabecera.clave_cifrada.iv.texto_cifrado.tag`.
//! Admite `alg` RSA-OAEP y RSA-OAEP-256 con `enc` A128CBC-HS256 y A256GCM
//! (BR-002). El `kid` es obligatorio y elige la clave de cifrado entre las
//! siguiente, activa y retirada.

use std::sync::Arc;

use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use serde_json::{Map, Value};

use super::KeyOperationError;
use super::custody::Custody;
use super::ports::{JoseCrypto, KeyMaterialQueries};
use crate::key_management::domain::{Algorithm, ContentEncryption, KeyStatus, KeyUse, Kid};

/// Caso de uso de descifrado.
pub struct DecryptRequestObject {
	material: Arc<dyn KeyMaterialQueries>,
	custody: Custody,
	crypto: Arc<dyn JoseCrypto>,
}

/// Un JWE compacto ya separado y comprobado en su forma.
struct ParsedJwe<'a> {
	protected: &'a str,
	algorithm: Algorithm,
	enc: ContentEncryption,
	kid: Kid,
	encrypted_key: Vec<u8>,
	iv: Vec<u8>,
	ciphertext: Vec<u8>,
	tag: Vec<u8>,
}

impl DecryptRequestObject {
	pub fn new(
		material: Arc<dyn KeyMaterialQueries>,
		custody: Custody,
		crypto: Arc<dyn JoseCrypto>,
	) -> Self {
		Self {
			material,
			custody,
			crypto,
		}
	}

	/// Descifra el JWE compacto y devuelve su contenido en claro.
	pub async fn decrypt(&self, jwe: &str) -> Result<Vec<u8>, KeyOperationError> {
		let Custody::Available(cipher) = &self.custody else {
			return Err(KeyOperationError::CustodyUnavailable);
		};
		let jwe = parse(jwe)?;
		let stored = self
			.material
			.material_by_kid(&jwe.kid)
			.await
			.map_err(|_| KeyOperationError::StorageUnavailable)?
			.ok_or(KeyOperationError::UnknownKey)?;
		let usable = matches!(
			stored.status,
			KeyStatus::Next | KeyStatus::Active | KeyStatus::Retired
		) && stored.algorithm.key_use() == KeyUse::Encryption
			&& stored.algorithm == jwe.algorithm;
		if !usable {
			return Err(KeyOperationError::UnknownKey);
		}
		let private_key = cipher
			.decrypt(&stored.kid, &stored.encrypted)
			.map_err(|_| KeyOperationError::KeyUnusable)?;
		let cek = self
			.crypto
			.unwrap_cek(jwe.algorithm, &private_key, &jwe.encrypted_key)
			.map_err(|_| KeyOperationError::DecryptionFailed)?;
		if cek.len() != jwe.enc.cek_len() {
			return Err(KeyOperationError::DecryptionFailed);
		}
		self.crypto
			.decrypt_content(
				jwe.enc,
				&cek,
				&jwe.iv,
				jwe.protected.as_bytes(),
				&jwe.ciphertext,
				&jwe.tag,
			)
			.map_err(|_| KeyOperationError::DecryptionFailed)
	}
}

fn parse(jwe: &str) -> Result<ParsedJwe<'_>, KeyOperationError> {
	let malformed = KeyOperationError::MalformedJwe;
	let parts: Vec<&str> = jwe.split('.').collect();
	let [protected, encrypted_key, iv, ciphertext, tag] = parts[..] else {
		return Err(malformed);
	};
	let header: Map<String, Value> =
		serde_json::from_slice(&URL_SAFE_NO_PAD.decode(protected).map_err(|_| malformed)?)
			.map_err(|_| malformed)?;
	// Sin compresión ni extensiones críticas: no se admiten (RFC 7516).
	if header.contains_key("zip") || header.contains_key("crit") {
		return Err(malformed);
	}
	let text = |name: &str| -> Result<Option<&str>, KeyOperationError> {
		match header.get(name) {
			None => Ok(None),
			Some(Value::String(value)) => Ok(Some(value.as_str())),
			Some(_) => Err(malformed),
		}
	};
	let algorithm = text("alg")?
		.and_then(|raw| Algorithm::parse(raw).ok())
		.filter(|alg| alg.key_use() == KeyUse::Encryption)
		.ok_or(KeyOperationError::UnsupportedAlgorithm)?;
	let enc = text("enc")?
		.and_then(|raw| ContentEncryption::parse(raw).ok())
		.ok_or(KeyOperationError::UnsupportedContentEncryption)?;
	// FR-025: el `kid` es obligatorio; sin él no se prueban claves.
	let kid = text("kid")?.ok_or(KeyOperationError::MissingKeyId)?;
	let kid = Kid::parse(kid).map_err(|_| KeyOperationError::UnknownKey)?;
	let decode = |part: &str| URL_SAFE_NO_PAD.decode(part).map_err(|_| malformed);
	let (iv, tag) = (decode(iv)?, decode(tag)?);
	if iv.len() != enc.iv_len() || tag.len() != enc.tag_len() {
		return Err(malformed);
	}
	Ok(ParsedJwe {
		protected,
		algorithm,
		enc,
		kid,
		encrypted_key: decode(encrypted_key)?,
		iv,
		ciphertext: decode(ciphertext)?,
		tag,
	})
}

#[cfg(test)]
mod tests {
	use aes_gcm::aead::{Aead, KeyInit, Payload};
	use aes_gcm::{Aes256Gcm, Nonce};
	use base64::Engine;
	use base64::engine::general_purpose::URL_SAFE_NO_PAD as B64;
	use cbc::cipher::block_padding::Pkcs7;
	use cbc::cipher::{BlockModeEncrypt, KeyIvInit};
	use hmac::{Hmac, Mac};
	use serde_json::json;
	use sha2::Sha256;

	use super::*;
	use crate::key_management::application::DegradedReason;
	use crate::key_management::application::test_support::{Env, StatusSeed};
	use crate::key_management::domain::{PrivateKeyDer, PublicJwk};
	use crate::key_management::infrastructure::crypto::RustCryptoJose;

	const PLAINTEXT: &[u8] = br#"{"response_type":"code","client_id":"c-1"}"#;

	fn decryptor(env: &Env) -> DecryptRequestObject {
		DecryptRequestObject::new(
			Arc::new(env.store.clone()),
			env.custody.clone(),
			Arc::new(RustCryptoJose),
		)
	}

	/// Un request object cifrado como lo haría un cliente con la clave pública.
	fn seal(
		header: serde_json::Value,
		jwk: &PublicJwk,
		private: &PrivateKeyDer,
		oaep_sha256: bool,
	) -> String {
		use rsa::pkcs8::DecodePrivateKey as _;
		let _ = jwk;
		let public = rsa::PrivateKey::from_pkcs8_der(private.expose())
			.unwrap()
			.to_public_key();
		let cek = [0x11_u8; 32];
		let encrypted_key = if oaep_sha256 {
			public.oaep_encrypt::<Sha256>(&cek).unwrap()
		} else {
			public.oaep_encrypt::<sha1::Sha1>(&cek).unwrap()
		};
		let protected = B64.encode(serde_json::to_vec(&header).unwrap());
		let aad = protected.as_bytes();
		let (iv, ciphertext, tag) = if header["enc"] == "A256GCM" {
			let iv = [0x22_u8; 12];
			let mut sealed = Aes256Gcm::new_from_slice(&cek)
				.unwrap()
				.encrypt(
					&Nonce::try_from(&iv[..]).unwrap(),
					Payload {
						msg: PLAINTEXT,
						aad,
					},
				)
				.unwrap();
			let tag = sealed.split_off(sealed.len() - 16);
			(iv.to_vec(), sealed, tag)
		} else {
			let iv = [0x33_u8; 16];
			let (mac_key, enc_key) = cek.split_at(16);
			let ciphertext = cbc::Encryptor::<aes::Aes128>::new_from_slices(enc_key, &iv)
				.unwrap()
				.encrypt_padded_vec::<Pkcs7>(PLAINTEXT);
			let mut mac = Hmac::<Sha256>::new_from_slice(mac_key).unwrap();
			mac.update(aad);
			mac.update(&iv);
			mac.update(&ciphertext);
			mac.update(&(u64::try_from(aad.len()).unwrap() * 8).to_be_bytes());
			let tag = mac.finalize().into_bytes()[..16].to_vec();
			(iv.to_vec(), ciphertext, tag)
		};
		format!(
			"{protected}.{}.{}.{}.{}",
			B64.encode(encrypted_key),
			B64.encode(iv),
			B64.encode(ciphertext),
			B64.encode(tag)
		)
	}

	fn header(alg: &str, enc: &str, kid: Option<&str>) -> serde_json::Value {
		match kid {
			Some(kid) => json!({"alg": alg, "enc": enc, "kid": kid}),
			None => json!({"alg": alg, "enc": enc}),
		}
	}

	// FR-023: siguiente, activa y retirada descifran, con ambos enc
	#[tokio::test]
	async fn fr023_decrypts_with_next_active_and_retired_keys() {
		for (status, enc) in [
			(StatusSeed::Active, "A256GCM"),
			(StatusSeed::Next, "A128CBC-HS256"),
			(StatusSeed::Retired, "A256GCM"),
		] {
			for (alg, sha256) in [("RSA-OAEP", false), ("RSA-OAEP-256", true)] {
				let env = Env::new();
				let algorithm = Algorithm::parse(alg).unwrap();
				let (kid, jwk, private) = env.seed_real(algorithm, status).await;
				let jwe = seal(header(alg, enc, Some(kid.as_str())), &jwk, &private, sha256);
				assert_eq!(
					decryptor(&env).decrypt(&jwe).await.unwrap(),
					PLAINTEXT,
					"{status:?} {alg} {enc}"
				);
			}
		}
	}

	// FR-024: kid expirado, revocado, descartado o desconocido
	#[tokio::test]
	async fn fr024_non_current_or_unknown_kids_are_rejected() {
		for status in [
			StatusSeed::Expired,
			StatusSeed::Revoked,
			StatusSeed::Discarded,
		] {
			let env = Env::new();
			let (kid, jwk, private) = env.seed_real(Algorithm::RsaOaep256, status).await;
			let jwe = seal(
				header("RSA-OAEP-256", "A256GCM", Some(kid.as_str())),
				&jwk,
				&private,
				true,
			);
			assert_eq!(
				decryptor(&env).decrypt(&jwe).await.unwrap_err(),
				KeyOperationError::UnknownKey,
				"{status:?}"
			);
		}
		let env = Env::new();
		let (_, jwk, private) = env
			.seed_real(Algorithm::RsaOaep256, StatusSeed::Active)
			.await;
		let unknown = "A".repeat(43);
		for kid in [unknown.as_str(), "desconocido"] {
			let jwe = seal(
				header("RSA-OAEP-256", "A256GCM", Some(kid)),
				&jwk,
				&private,
				true,
			);
			assert_eq!(
				decryptor(&env).decrypt(&jwe).await.unwrap_err(),
				KeyOperationError::UnknownKey,
				"{kid}"
			);
		}
	}

	// FR-024: alg o enc fuera de BR-002
	#[tokio::test]
	async fn fr024_unsupported_alg_or_enc_are_rejected() {
		let env = Env::new();
		let (kid, jwk, private) = env.seed_real(Algorithm::RsaOaep, StatusSeed::Active).await;
		for alg in ["RSA1_5", "dir", "A128KW", "RS256", "none"] {
			let jwe = seal(
				header(alg, "A256GCM", Some(kid.as_str())),
				&jwk,
				&private,
				false,
			);
			assert_eq!(
				decryptor(&env).decrypt(&jwe).await.unwrap_err(),
				KeyOperationError::UnsupportedAlgorithm,
				"{alg}"
			);
		}
		for enc in ["A192GCM", "A128GCM", "A256CBC-HS512"] {
			let jwe = seal(
				header("RSA-OAEP", enc, Some(kid.as_str())),
				&jwk,
				&private,
				false,
			);
			assert_eq!(
				decryptor(&env).decrypt(&jwe).await.unwrap_err(),
				KeyOperationError::UnsupportedContentEncryption,
				"{enc}"
			);
		}
	}

	// FR-024: el alg del JWE debe ser el de la clave del kid
	#[tokio::test]
	async fn fr024_the_alg_must_match_the_key_of_the_kid() {
		let env = Env::new();
		let (kid, jwk, private) = env.seed_real(Algorithm::RsaOaep, StatusSeed::Active).await;
		let jwe = seal(
			header("RSA-OAEP-256", "A256GCM", Some(kid.as_str())),
			&jwk,
			&private,
			true,
		);
		assert_eq!(
			decryptor(&env).decrypt(&jwe).await.unwrap_err(),
			KeyOperationError::UnknownKey
		);
	}

	// FR-024: una clave de firma no descifra aunque su kid exista
	#[tokio::test]
	async fn fr024_a_signing_key_never_decrypts() {
		let env = Env::new();
		let (kid, jwk, private) = env.seed_real(Algorithm::Rs256, StatusSeed::Active).await;
		let jwe = seal(
			header("RSA-OAEP", "A256GCM", Some(kid.as_str())),
			&jwk,
			&private,
			false,
		);
		assert_eq!(
			decryptor(&env).decrypt(&jwe).await.unwrap_err(),
			KeyOperationError::UnknownKey
		);
	}

	// FR-024: texto cifrado, etiqueta o cabecera alterados
	#[tokio::test]
	async fn fr024_tampered_jwe_is_rejected() {
		let env = Env::new();
		let (kid, jwk, private) = env
			.seed_real(Algorithm::RsaOaep256, StatusSeed::Active)
			.await;
		let jwe = seal(
			header("RSA-OAEP-256", "A128CBC-HS256", Some(kid.as_str())),
			&jwk,
			&private,
			true,
		);
		for index in [1_usize, 3, 4] {
			let mut parts: Vec<String> = jwe.split('.').map(str::to_owned).collect();
			let mut bytes = B64.decode(&parts[index]).unwrap();
			bytes[0] ^= 1;
			parts[index] = B64.encode(bytes);
			assert_eq!(
				decryptor(&env).decrypt(&parts.join(".")).await.unwrap_err(),
				KeyOperationError::DecryptionFailed,
				"parte {index}"
			);
		}
		// Cabecera distinta (mismo kid) => AAD distinta
		let mut parts: Vec<String> = jwe.split('.').map(str::to_owned).collect();
		parts[0] = B64.encode(
			serde_json::to_vec(&json!({
				"alg": "RSA-OAEP-256", "enc": "A128CBC-HS256", "kid": kid.as_str(), "x": 1
			}))
			.unwrap(),
		);
		assert_eq!(
			decryptor(&env).decrypt(&parts.join(".")).await.unwrap_err(),
			KeyOperationError::DecryptionFailed
		);
	}

	// FR-025, BR-013: sin kid se rechaza
	#[tokio::test]
	async fn fr025_a_jwe_without_kid_is_rejected() {
		let env = Env::new();
		let (_, jwk, private) = env.seed_real(Algorithm::RsaOaep, StatusSeed::Active).await;
		let jwe = seal(header("RSA-OAEP", "A256GCM", None), &jwk, &private, false);
		assert_eq!(
			decryptor(&env).decrypt(&jwe).await.unwrap_err(),
			KeyOperationError::MissingKeyId
		);
	}

	// FR-024: formas no admitidas
	#[tokio::test]
	async fn malformed_jwe_is_rejected() {
		let env = Env::new();
		let (kid, jwk, private) = env.seed_real(Algorithm::RsaOaep, StatusSeed::Active).await;
		for bad in [
			String::new(),
			"a.b.c".to_owned(),
			"a.b.c.d.e.f".to_owned(),
			"!!.b.c.d.e".to_owned(),
			format!("{}.b.c.d.e", B64.encode(b"no json")),
			format!("{}.b.c.d.e", B64.encode(b"[]")),
		] {
			assert_eq!(
				decryptor(&env).decrypt(&bad).await.unwrap_err(),
				KeyOperationError::MalformedJwe,
				"{bad}"
			);
		}
		for extra in [json!({"zip": "DEF"}), json!({"crit": ["exp"]})] {
			let mut h = header("RSA-OAEP", "A256GCM", Some(kid.as_str()));
			h.as_object_mut()
				.unwrap()
				.extend(extra.as_object().unwrap().clone());
			let jwe = seal(h, &jwk, &private, false);
			assert_eq!(
				decryptor(&env).decrypt(&jwe).await.unwrap_err(),
				KeyOperationError::MalformedJwe
			);
		}
		// IV de tamaño incorrecto
		let jwe = seal(
			header("RSA-OAEP", "A256GCM", Some(kid.as_str())),
			&jwk,
			&private,
			false,
		);
		let mut parts: Vec<String> = jwe.split('.').map(str::to_owned).collect();
		parts[2] = B64.encode([1_u8; 5]);
		assert_eq!(
			decryptor(&env).decrypt(&parts.join(".")).await.unwrap_err(),
			KeyOperationError::MalformedJwe
		);
	}

	// FR-033: en modo degradado no se descifra
	#[tokio::test]
	async fn fr033_degraded_custody_rejects_decryption() {
		let mut env = Env::new();
		let (kid, jwk, private) = env.seed_real(Algorithm::RsaOaep, StatusSeed::Active).await;
		let jwe = seal(
			header("RSA-OAEP", "A256GCM", Some(kid.as_str())),
			&jwk,
			&private,
			false,
		);
		env.custody = Custody::Unavailable(DegradedReason::MasterKeyRejected);
		assert_eq!(
			decryptor(&env).decrypt(&jwe).await.unwrap_err(),
			KeyOperationError::CustodyUnavailable
		);
	}
}
