//! Firma de contenidos para `authorization` y `audit-and-security`
//! (US-004, FR-021, FR-022, FR-013, FR-040).
//!
//! Es el puerto de entrada en proceso: el llamador entrega la carga ya
//! serializada y el algoritmo; el gestor la firma con la clave activa de ese
//! algoritmo y devuelve un JWS compacto (RFC 7515). Nunca expone la clave.

use std::sync::Arc;

use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use serde_json::{Map, Value};

use super::custody::Custody;
use super::ports::{JoseCrypto, KeyMaterialQueries};
use super::{KeyOperationError, KeyQueries};
use crate::key_management::domain::{Algorithm, AuditEventType, KeyUse};

/// `typ` del JWS de un SET (RFC 8417, sección 2.3; FR-040).
pub const SET_TYP: &str = "secevent+jwt";

/// Solicitud de firma.
#[derive(Debug, Clone, Copy)]
pub struct SignRequest<'a> {
	/// `alg` pedido: `RS256`, `ES256` o `EdDSA` (BR-001). Cualquier otro
	/// valor, incluido `none`, se rechaza (FR-022).
	pub algorithm: &'a str,
	/// Carga ya serializada (p. ej. los claims del JWT en JSON).
	pub payload: &'a [u8],
	/// `typ` opcional de la cabecera (p. ej. [`SET_TYP`]).
	pub typ: Option<&'a str>,
}

/// Caso de uso de firma.
pub struct SignPayload {
	material: Arc<dyn KeyMaterialQueries>,
	/// Solo para distinguir, cuando no hay clave activa, el límite de 97
	/// días de la ausencia de clave (FR-012, FR-013).
	queries: Arc<dyn KeyQueries>,
	custody: Custody,
	crypto: Arc<dyn JoseCrypto>,
}

impl SignPayload {
	pub fn new(
		material: Arc<dyn KeyMaterialQueries>,
		queries: Arc<dyn KeyQueries>,
		custody: Custody,
		crypto: Arc<dyn JoseCrypto>,
	) -> Self {
		Self {
			material,
			queries,
			custody,
			crypto,
		}
	}

	/// Firma con la clave activa del algoritmo y devuelve el JWS compacto
	/// cuya cabecera lleva `alg`, el `kid` de esa clave que firmó y, si se
	/// pidió, `typ` (FR-021, FR-040).
	pub async fn sign(&self, request: SignRequest<'_>) -> Result<String, KeyOperationError> {
		let algorithm = Algorithm::parse(request.algorithm)
			.ok()
			.filter(|alg| alg.key_use() == KeyUse::Signature)
			.ok_or(KeyOperationError::UnsupportedAlgorithm)?;
		let Custody::Available(cipher) = &self.custody else {
			return Err(KeyOperationError::CustodyUnavailable);
		};
		let stored = match self
			.material
			.active_material(algorithm)
			.await
			.map_err(|_| KeyOperationError::StorageUnavailable)?
		{
			Some(stored) => stored,
			None => return Err(self.no_active_key(algorithm).await),
		};
		let private_key = cipher
			.decrypt(&stored.kid, &stored.encrypted)
			.map_err(|_| KeyOperationError::KeyUnusable)?;

		let mut header = Map::new();
		header.insert("alg".to_owned(), algorithm.as_str().into());
		header.insert("kid".to_owned(), stored.kid.as_str().into());
		if let Some(typ) = request.typ {
			header.insert("typ".to_owned(), typ.into());
		}
		let header = serde_json::to_vec(&Value::Object(header))
			.map_err(|_| KeyOperationError::KeyUnusable)?;
		let signing_input = format!(
			"{}.{}",
			URL_SAFE_NO_PAD.encode(header),
			URL_SAFE_NO_PAD.encode(request.payload)
		);
		let signature = self
			.crypto
			.sign(algorithm, &private_key, signing_input.as_bytes())
			.map_err(|_| KeyOperationError::KeyUnusable)?;
		Ok(format!(
			"{signing_input}.{}",
			URL_SAFE_NO_PAD.encode(signature)
		))
	}
}

impl SignPayload {
	/// Por qué no hay clave activa: el algoritmo quedó deshabilitado por el
	/// límite de 97 días (FR-012) si su último evento de deshabilitación es
	/// posterior a su última activación; en otro caso, no hay clave.
	///
	/// Solo se consulta la auditoría cuando la firma ya se rechaza, así que
	/// el costo no recae en el camino feliz.
	async fn no_active_key(&self, algorithm: Algorithm) -> KeyOperationError {
		let Ok(events) = self.queries.list_audit_events().await else {
			return KeyOperationError::StorageUnavailable;
		};
		let last_relevant = events.iter().rev().find(|event| {
			event.algorithm() == algorithm
				&& matches!(
					event.event_type(),
					AuditEventType::LimitDisable | AuditEventType::Activation
				)
		});
		match last_relevant {
			Some(event) if event.event_type() == AuditEventType::LimitDisable => {
				KeyOperationError::SigningDisabledByLimit
			}
			_ => KeyOperationError::NoActiveKey,
		}
	}
}

#[cfg(test)]
mod tests {
	use base64::Engine;
	use base64::engine::general_purpose::URL_SAFE_NO_PAD as B64;
	use serde_json::Value;

	use super::*;
	use crate::key_management::application::DegradedReason;
	use crate::key_management::application::test_support::{Env, StatusSeed};
	use crate::key_management::domain::PublicJwk;
	use crate::key_management::infrastructure::crypto::RustCryptoJose;

	fn signer(env: &Env) -> SignPayload {
		SignPayload::new(
			Arc::new(env.store.clone()),
			Arc::new(env.store.clone()),
			env.custody.clone(),
			Arc::new(RustCryptoJose),
		)
	}

	fn request<'a>(algorithm: &'a str, typ: Option<&'a str>) -> SignRequest<'a> {
		SignRequest {
			algorithm,
			payload: br#"{"sub":"u-1"}"#,
			typ,
		}
	}

	fn header_of(jws: &str) -> Value {
		serde_json::from_slice(&B64.decode(jws.split('.').next().unwrap()).unwrap()).unwrap()
	}

	/// Verifica la firma de un JWS compacto con el JWK público.
	fn verifies(jws: &str, jwk: &PublicJwk) -> bool {
		let parts: Vec<&str> = jws.split('.').collect();
		let input = format!("{}.{}", parts[0], parts[1]);
		let signature = B64.decode(parts[2]).unwrap();
		let b = |s: &str| B64.decode(s).unwrap();
		match jwk {
			PublicJwk::Rsa { n, e } => {
				use rsa::BoxedUint;
				let public = rsa::PublicKey::new(
					BoxedUint::from_be_slice_vartime(&b(n)),
					BoxedUint::from_be_slice_vartime(&b(e)),
				)
				.unwrap();
				public
					.pkcs1v15_verify::<sha2::Sha256>(input.as_bytes(), &signature)
					.is_ok()
			}
			PublicJwk::EcP256 { x, y } => {
				let mut sec1 = vec![0x04];
				sec1.extend(b(x));
				sec1.extend(b(y));
				let key = p256::ecdsa::VerifyingKey::from_sec1_bytes(&sec1).unwrap();
				let sig = p256::ecdsa::Signature::from_slice(&signature).unwrap();
				p256::ecdsa::signature::Verifier::verify(&key, input.as_bytes(), &sig).is_ok()
			}
			PublicJwk::OkpEd25519 { x } => {
				let key =
					ed25519_dalek::VerifyingKey::from_bytes(&b(x).try_into().unwrap()).unwrap();
				let sig = ed25519_dalek::Signature::from_slice(&signature).unwrap();
				ed25519_dalek::Verifier::verify(&key, input.as_bytes(), &sig).is_ok()
			}
		}
	}

	// FR-021: firma con la clave activa; cabecera con alg y kid; la firma
	// verifica con la clave pública publicada
	#[tokio::test]
	async fn fr021_signs_with_the_active_key_and_puts_alg_and_kid_in_the_header() {
		for alg in Algorithm::SIGNING {
			let env = Env::new();
			let (kid, jwk, _) = env.seed_real(alg, StatusSeed::Active).await;
			let jws = signer(&env)
				.sign(request(alg.as_str(), None))
				.await
				.unwrap();
			let header = header_of(&jws);
			assert_eq!(header["alg"], alg.as_str());
			assert_eq!(header["kid"], kid.as_str());
			assert!(header.get("typ").is_none());
			assert_eq!(jws.split('.').count(), 3);
			assert_eq!(
				B64.decode(jws.split('.').nth(1).unwrap()).unwrap(),
				br#"{"sub":"u-1"}"#
			);
			assert!(verifies(&jws, &jwk), "{alg:?}");
		}
	}

	// FR-021: durante una rotación se firma con la que es activa en ese instante
	#[tokio::test]
	async fn fr021_signs_with_the_current_active_not_the_retired_one() {
		let env = Env::new();
		let (old, _, _) = env.seed_real(Algorithm::Rs256, StatusSeed::Retired).await;
		let (new, _, _) = env.seed_real(Algorithm::Rs256, StatusSeed::Active).await;
		let jws = signer(&env).sign(request("RS256", None)).await.unwrap();
		assert_eq!(header_of(&jws)["kid"], new.as_str());
		assert_ne!(old, new);
	}

	// FR-040: typ de un SET
	#[tokio::test]
	async fn fr040_a_set_carries_the_secevent_typ_header() {
		let env = Env::new();
		let (kid, jwk, _) = env.seed_real(Algorithm::Rs256, StatusSeed::Active).await;
		let jws = signer(&env)
			.sign(request("RS256", Some(SET_TYP)))
			.await
			.unwrap();
		let header = header_of(&jws);
		assert_eq!(header["typ"], "secevent+jwt");
		assert_eq!(header["alg"], "RS256");
		assert_eq!(header["kid"], kid.as_str());
		assert!(verifies(&jws, &jwk));
	}

	// FR-022, BR-011: none, HS256, PS256 y los de cifrado se rechazan
	#[tokio::test]
	async fn fr022_unsupported_algorithms_are_rejected() {
		let env = Env::new();
		for (seed, alg) in (1_u8..).zip(Algorithm::ALL) {
			env.seed_active(alg, seed).await;
		}
		for bad in ["none", "HS256", "PS256", "RSA-OAEP", "rs256", ""] {
			assert_eq!(
				signer(&env).sign(request(bad, None)).await.unwrap_err(),
				KeyOperationError::UnsupportedAlgorithm,
				"{bad:?}"
			);
		}
	}

	// FR-013: sin clave activa (p. ej. retirada por el límite) se rechaza
	#[tokio::test]
	async fn fr013_without_an_active_key_signing_is_rejected() {
		let env = Env::new();
		env.seed_real(Algorithm::Es256, StatusSeed::Retired).await;
		env.seed_real(Algorithm::Es256, StatusSeed::Next).await;
		assert_eq!(
			signer(&env).sign(request("ES256", None)).await.unwrap_err(),
			KeyOperationError::NoActiveKey
		);
		assert_eq!(
			signer(&Env::new())
				.sign(request("EdDSA", None))
				.await
				.unwrap_err(),
			KeyOperationError::NoActiveKey
		);
	}

	// FR-012 / FR-013 / decisión 20: tras el límite de 97 días la firma se
	// rechaza con su propia variante, hasta que una activación la restablece
	#[tokio::test]
	async fn fr013_a_limit_disabled_algorithm_has_its_own_rejection() {
		use crate::key_management::application::ports::{Clock as _, UnitOfWork as _};
		use crate::key_management::domain::{Actor, AuditEvent, AuditEventType, Kid};
		let env = Env::new();
		let (kid, _, _) = env.seed_real(Algorithm::Es256, StatusSeed::Retired).await;
		let append = |event_type: AuditEventType, kid: Kid| {
			let store = env.store.clone();
			let now = env.clock.now();
			async move {
				let mut tx = store.begin().await.unwrap();
				tx.audit()
					.append(AuditEvent::new(
						event_type,
						kid,
						Algorithm::Es256,
						now,
						Actor::RotationScheduler,
					))
					.await
					.unwrap();
				tx.commit().await.unwrap();
			}
		};
		append(AuditEventType::LimitDisable, kid.clone()).await;
		assert_eq!(
			signer(&env).sign(request("ES256", None)).await.unwrap_err(),
			KeyOperationError::SigningDisabledByLimit
		);
		// otro algoritmo sin clave activa sigue siendo «sin clave»
		assert_eq!(
			signer(&env).sign(request("EdDSA", None)).await.unwrap_err(),
			KeyOperationError::NoActiveKey
		);
		// una activación posterior levanta la deshabilitación del evento
		env.clock.advance_secs(10);
		append(AuditEventType::Activation, kid).await;
		assert_eq!(
			signer(&env).sign(request("ES256", None)).await.unwrap_err(),
			KeyOperationError::NoActiveKey
		);
	}

	// FR-033: en modo degradado no se firma, aunque haya clave activa
	#[tokio::test]
	async fn fr033_degraded_custody_rejects_signing() {
		let mut env = Env::new();
		env.seed_real(Algorithm::Rs256, StatusSeed::Active).await;
		env.custody = Custody::Unavailable(DegradedReason::MasterKeyMissing);
		assert_eq!(
			signer(&env).sign(request("RS256", None)).await.unwrap_err(),
			KeyOperationError::CustodyUnavailable
		);
	}

	// Una clave maestra distinta no descifra el material: clave inutilizable
	#[tokio::test]
	async fn a_wrong_master_key_makes_the_key_unusable() {
		let env = Env::new();
		env.seed_real(Algorithm::Rs256, StatusSeed::Active).await;
		let other = Env::with_store_and_master(env.store.clone(), 2);
		assert_eq!(
			signer(&other)
				.sign(request("RS256", None))
				.await
				.unwrap_err(),
			KeyOperationError::KeyUnusable
		);
	}

	// Un fallo del almacenamiento se reporta como tal
	#[tokio::test]
	async fn a_storage_failure_is_reported() {
		struct Broken;
		#[async_trait::async_trait]
		impl KeyMaterialQueries for Broken {
			async fn active_material(
				&self,
				_: Algorithm,
			) -> Result<
				Option<crate::key_management::application::ports::StoredKeyMaterial>,
				crate::shared_kernel::DomainError,
			> {
				Err(crate::shared_kernel::DomainError::unavailable("x"))
			}
			async fn material_by_kid(
				&self,
				_: &crate::key_management::domain::Kid,
			) -> Result<
				Option<crate::key_management::application::ports::StoredKeyMaterial>,
				crate::shared_kernel::DomainError,
			> {
				Err(crate::shared_kernel::DomainError::unavailable("x"))
			}
		}
		let env = Env::new();
		let signer = SignPayload::new(
			Arc::new(Broken),
			Arc::new(env.store.clone()),
			env.custody.clone(),
			Arc::new(RustCryptoJose),
		);
		assert_eq!(
			signer.sign(request("RS256", None)).await.unwrap_err(),
			KeyOperationError::StorageUnavailable
		);
	}
}
