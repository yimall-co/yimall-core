//! ACL hacia `key-management`: firma RS256 de los SETs (FR-049, BR-014).

use std::sync::Arc;

use async_trait::async_trait;

use crate::audit_and_security::application::ports::{SetSignError, SetSigner};
use crate::key_management::application::{SET_TYP, SignPayload, SignRequest};

/// Pide la firma al caso de uso en proceso de `key-management`
/// ([`SignPayload`]) con `RS256` y la cabecera `typ` `secevent+jwt`. Todo
/// fallo (sin clave activa, límite de 97 días, custodia o almacenamiento
/// caídos) se traduce a [`SetSignError`] sin detalle: el SET queda pendiente
/// y se reintenta (BR-025).
pub struct KeyManagementSetSigner {
	sign: Arc<SignPayload>,
}

impl KeyManagementSetSigner {
	pub fn new(sign: Arc<SignPayload>) -> Self {
		Self { sign }
	}
}

#[async_trait]
impl SetSigner for KeyManagementSetSigner {
	async fn sign(&self, claims: &[u8]) -> Result<String, SetSignError> {
		self.sign
			.sign(SignRequest {
				algorithm: "RS256",
				payload: claims,
				typ: Some(SET_TYP),
			})
			.await
			.map_err(|_| SetSignError)
	}
}

#[cfg(test)]
mod tests {
	use base64::Engine;
	use base64::engine::general_purpose::URL_SAFE_NO_PAD as B64;
	use serde_json::Value;

	use super::*;
	use crate::audit_and_security::domain::SET_TYP as DOMAIN_SET_TYP;
	use crate::key_management::application::test_support::{Env, StatusSeed};
	use crate::key_management::domain::Algorithm;
	use crate::key_management::infrastructure::crypto::RustCryptoJose;

	fn signer(env: &Env) -> KeyManagementSetSigner {
		KeyManagementSetSigner::new(Arc::new(SignPayload::new(
			Arc::new(env.store.clone()),
			Arc::new(env.store.clone()),
			env.custody.clone(),
			Arc::new(RustCryptoJose),
		)))
	}

	fn part(jws: &str, index: usize) -> Value {
		serde_json::from_slice(&B64.decode(jws.split('.').nth(index).unwrap()).unwrap()).unwrap()
	}

	// El `typ` del dominio y el de `key-management` son el mismo
	#[test]
	fn the_domain_typ_is_the_one_key_management_puts_in_the_header() {
		assert_eq!(DOMAIN_SET_TYP, SET_TYP);
	}

	// FR-049: RS256, typ secevent+jwt y los claims tal cual
	#[tokio::test]
	async fn fr049_signs_the_claims_with_rs256_and_the_secevent_typ() {
		let env = Env::new();
		let (kid, _, _) = env.seed_real(Algorithm::Rs256, StatusSeed::Active).await;
		let claims = br#"{"iss":"https://idp.yimall.co","jti":"j-1"}"#;
		let jws = signer(&env).sign(claims).await.unwrap();
		let header = part(&jws, 0);
		assert_eq!(header["alg"], "RS256");
		assert_eq!(header["typ"], "secevent+jwt");
		assert_eq!(header["kid"], kid.as_str());
		assert_eq!(part(&jws, 1)["jti"], "j-1");
	}

	// BR-025: sin clave activa el fallo es genérico y retriable
	#[tokio::test]
	async fn br025_without_an_active_key_the_failure_is_generic() {
		let env = Env::new();
		let error = signer(&env).sign(b"{}").await.unwrap_err();
		assert_eq!(error, SetSignError);
		assert!(!error.to_string().contains("kid"));
	}
}
