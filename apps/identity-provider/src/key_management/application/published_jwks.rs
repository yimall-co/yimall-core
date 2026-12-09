//! Publicación del JWKS (US-002, FR-026, FR-032).

use std::sync::Arc;

use serde_json::{Map, Value, json};

use super::{KeyQueries, KeyView};
use crate::shared_kernel::DomainError;

/// Consulta del JWKS: la parte pública de toda clave siguiente, activa o
/// retirada, de firma y de cifrado. Es una consulta CQRS-lite (sin
/// transacción ni `FOR UPDATE`) y no autentica: la leen los verificadores.
pub struct PublishedJwks {
	queries: Arc<dyn KeyQueries>,
}

impl PublishedJwks {
	pub fn new(queries: Arc<dyn KeyQueries>) -> Self {
		Self { queries }
	}

	/// El JWKS como objeto JSON `{"keys": [...]}`, con `kid`, `kty`, `use`,
	/// `alg` y, en curva elíptica, `crv`. Las expiradas, revocadas y
	/// descartadas no se publican. Sin material privado: el JWK público no
	/// puede llevarlo (FR-032).
	pub async fn handle(&self) -> Result<Value, DomainError> {
		let keys = self
			.queries
			.list_keys()
			.await?
			.iter()
			.filter(|key| key.status.is_published())
			.map(jwk_of)
			.collect::<Vec<_>>();
		Ok(json!({ "keys": keys }))
	}
}

fn jwk_of(key: &KeyView) -> Value {
	let mut jwk = match key.public_jwk.to_json() {
		Value::Object(map) => map,
		_ => Map::new(),
	};
	jwk.insert("kid".to_owned(), key.kid.as_str().into());
	jwk.insert("use".to_owned(), key.key_use.as_str().into());
	jwk.insert("alg".to_owned(), key.algorithm.as_str().into());
	Value::Object(jwk)
}

#[cfg(test)]
mod tests {
	use super::*;
	use crate::key_management::application::test_support::Env;
	use crate::key_management::application::test_support::{StatusSeed, jwk_for};
	use crate::key_management::domain::{Algorithm, Kid};

	async fn jwks(env: &Env) -> Value {
		PublishedJwks::new(Arc::new(env.store.clone()))
			.handle()
			.await
			.unwrap()
	}

	fn keys(doc: &Value) -> &Vec<Value> {
		doc["keys"].as_array().unwrap()
	}

	fn entry<'a>(doc: &'a Value, alg: &str) -> &'a Value {
		keys(doc)
			.iter()
			.find(|k| k["alg"] == alg)
			.unwrap_or_else(|| panic!("falta {alg}"))
	}

	// FR-026: una clave activa por algoritmo con sus parámetros
	#[tokio::test]
	async fn fr026_each_published_key_carries_kid_kty_use_alg_and_crv() {
		let env = Env::new();
		for (seed, alg) in (1_u8..).zip(Algorithm::ALL) {
			env.seed_active(alg, seed).await;
		}
		let doc = jwks(&env).await;
		assert_eq!(keys(&doc).len(), 5);
		for (alg, kty, use_, crv) in [
			("RS256", "RSA", "sig", None),
			("ES256", "EC", "sig", Some("P-256")),
			("EdDSA", "OKP", "sig", Some("Ed25519")),
			("RSA-OAEP", "RSA", "enc", None),
			("RSA-OAEP-256", "RSA", "enc", None),
		] {
			let jwk = entry(&doc, alg);
			assert_eq!(jwk["kty"], kty, "{alg}");
			assert_eq!(jwk["use"], use_, "{alg}");
			assert!(jwk["kid"].as_str().is_some_and(|k| k.len() == 43), "{alg}");
			match crv {
				Some(crv) => assert_eq!(jwk["crv"], crv, "{alg}"),
				None => assert!(jwk.get("crv").is_none(), "{alg}"),
			}
		}
	}

	// FR-032, NFR-001: nunca parámetros privados
	#[tokio::test]
	async fn fr032_no_jwk_carries_private_parameters() {
		let env = Env::new();
		for (seed, alg) in (1_u8..).zip(Algorithm::ALL) {
			env.seed_active(alg, seed).await;
		}
		let doc = jwks(&env).await;
		for jwk in keys(&doc) {
			for private in ["d", "p", "q", "dp", "dq", "qi", "k"] {
				assert!(jwk.get(private).is_none(), "{jwk}");
			}
		}
	}

	// FR-026: siguiente y retirada se publican; expirada, revocada y
	// descartada no
	#[tokio::test]
	async fn fr026_next_and_retired_are_published_terminal_keys_are_not() {
		let env = Env::new();
		env.seed_active(Algorithm::Rs256, 1).await;
		env.seed_with_status(Algorithm::Rs256, 2, StatusSeed::Next)
			.await;
		env.seed_with_status(Algorithm::Es256, 3, StatusSeed::Retired)
			.await;
		env.seed_with_status(Algorithm::Es256, 4, StatusSeed::Expired)
			.await;
		env.seed_with_status(Algorithm::EdDsa, 5, StatusSeed::Revoked)
			.await;
		env.seed_with_status(Algorithm::EdDsa, 6, StatusSeed::Discarded)
			.await;
		let doc = jwks(&env).await;
		let kids: Vec<&str> = keys(&doc)
			.iter()
			.map(|k| k["kid"].as_str().unwrap())
			.collect();
		assert_eq!(kids.len(), 3, "{kids:?}");
		for (alg, seed, published) in [
			(Algorithm::Rs256, 2, true),
			(Algorithm::Es256, 3, true),
			(Algorithm::Es256, 4, false),
			(Algorithm::EdDsa, 5, false),
			(Algorithm::EdDsa, 6, false),
		] {
			let kid = Kid::from_public_jwk(&jwk_for(alg, seed));
			assert_eq!(kids.contains(&kid.as_str()), published, "{alg:?} {seed}");
		}
	}

	// Sin claves, un JWKS vacío (no un error)
	#[tokio::test]
	async fn an_empty_inventory_publishes_an_empty_key_set() {
		let env = Env::new();
		assert_eq!(jwks(&env).await, json!({"keys": []}));
	}
}
