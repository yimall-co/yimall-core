//! `id_token_hint` (FR-030, FR-099): an ID token signed by the Identity
//! Provider, possibly expired.

use std::sync::Arc;

use serde_json::{Map, Value};
use thiserror::Error;

use super::ports::{IssuerKeys, Jose, SigningAlg};
use crate::authorization::domain::Subject;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum IdTokenHintError {
	#[error("not an ID token of this issuer")]
	Invalid,
	#[error("temporarily_unavailable")]
	Unavailable,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IdTokenHint {
	pub sub: Subject,
	pub audience: Vec<String>,
}

pub struct IdTokenHints {
	jose: Arc<dyn Jose>,
	keys: Arc<dyn IssuerKeys>,
	issuer: String,
}

impl IdTokenHints {
	pub fn new(jose: Arc<dyn Jose>, keys: Arc<dyn IssuerKeys>, issuer: String) -> Self {
		Self { jose, keys, issuer }
	}

	/// Expiry is deliberately not checked. Other tokens that this issuer
	/// signs are told apart by their `typ` and claims.
	pub async fn verify(&self, token: &str) -> Result<IdTokenHint, IdTokenHintError> {
		use IdTokenHintError::{Invalid, Unavailable};

		let keys = self.keys.published().await.map_err(|_| Unavailable)?;
		let jws = self
			.jose
			.verify(token, &keys, &SigningAlg::ALL)
			.map_err(|_| Invalid)?;
		if jws.typ.is_some_and(|typ| !typ.eq_ignore_ascii_case("JWT")) {
			return Err(Invalid);
		}
		let claims: Map<String, Value> =
			serde_json::from_slice(&jws.payload).map_err(|_| Invalid)?;
		let text = |name: &str| claims.get(name).and_then(Value::as_str);
		let dated = ["exp", "iat"]
			.iter()
			.all(|name| claims.get(*name).is_some_and(Value::is_number));
		if text("iss") != Some(&self.issuer) || !dated {
			return Err(Invalid);
		}
		let audience: Vec<String> = match claims.get("aud") {
			Some(Value::String(aud)) => vec![aud.clone()],
			Some(Value::Array(values)) => values
				.iter()
				.map(|v| v.as_str().map(str::to_owned).ok_or(Invalid))
				.collect::<Result<_, _>>()?,
			_ => return Err(Invalid),
		};
		if audience.is_empty() {
			return Err(Invalid);
		}
		Ok(IdTokenHint {
			sub: Subject::parse(text("sub").ok_or(Invalid)?).map_err(|_| Invalid)?,
			audience,
		})
	}
}
