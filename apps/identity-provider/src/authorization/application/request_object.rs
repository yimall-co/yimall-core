//! Request objects by value (US-004, FR-024 to FR-028, FR-122).

use std::sync::Arc;

use serde_json::{Map, Value};
use thiserror::Error;

use super::ClientCrypto;
use super::ports::{
	Clock, DecryptError, Jose, OptionalAlg, RegisteredClient, RequestObjectDecrypter, SigningAlg,
};
use crate::authorization::domain::MAX_REQUEST_OBJECT_BYTES;

/// Tolerated difference with the clock of the client for `nbf`.
const CLOCK_SKEW_SECS: f64 = 60.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum RequestObjectError {
	/// `invalid_request_object`.
	#[error("invalid_request_object")]
	Invalid,
	/// An internal dependency did not answer (FR-121).
	#[error("temporarily_unavailable")]
	Unavailable,
}

pub struct RequestObjects {
	crypto: ClientCrypto,
	jose: Arc<dyn Jose>,
	decrypter: Arc<dyn RequestObjectDecrypter>,
	clock: Arc<dyn Clock>,
	issuer: String,
}

impl RequestObjects {
	pub fn new(
		crypto: ClientCrypto,
		jose: Arc<dyn Jose>,
		decrypter: Arc<dyn RequestObjectDecrypter>,
		clock: Arc<dyn Clock>,
		issuer: String,
	) -> Self {
		Self {
			crypto,
			jose,
			decrypter,
			clock,
			issuer,
		}
	}

	/// The parameters of the `request` of `client` (FR-024 to FR-027). The
	/// caller lets them supersede those of the query (FR-028), whose
	/// `response_type` is given here; `client_id` is that of `client`.
	///
	/// `none` is admitted only for a client that registered it. The claims of
	/// RFC 9101 that are present (`iss`, `aud`, `exp`, `nbf`) are checked.
	pub async fn open(
		&self,
		client: &RegisteredClient,
		response_type: Option<&str>,
		request: &str,
	) -> Result<Map<String, Value>, RequestObjectError> {
		use RequestObjectError::{Invalid, Unavailable};

		if request.len() > MAX_REQUEST_OBJECT_BYTES {
			return Err(Invalid);
		}
		let decrypted;
		// Five parts is a compact JWE; the content must be a JWS.
		let jws = if request.split('.').count() == 5 {
			let clear = self
				.decrypter
				.decrypt(request)
				.await
				.map_err(|error| match error {
					DecryptError::Rejected => Invalid,
					DecryptError::Unavailable => Unavailable,
				})?;
			decrypted = String::from_utf8(clear).map_err(|_| Invalid)?;
			decrypted.as_str()
		} else {
			request
		};
		let header = self.jose.header(jws).map_err(|_| Invalid)?;
		let payload = if header.alg == "none" {
			if client.request_object_alg != Some(OptionalAlg::None) {
				return Err(Invalid);
			}
			self.jose.unsigned(jws).map_err(|_| Invalid)?
		} else {
			let allowed = match client.request_object_alg {
				Some(OptionalAlg::None) => return Err(Invalid),
				Some(OptionalAlg::Signed(alg)) => vec![alg],
				None => SigningAlg::ALL.to_vec(),
			};
			// Unreachable keys of the client are not an internal dependency
			// (decision D-06): the object cannot be verified.
			self.crypto
				.verify(jws, &client.keys, &allowed)
				.await
				.map_err(|_| Invalid)?
				.payload
		};
		let claims: Map<String, Value> = serde_json::from_slice(&payload).map_err(|_| Invalid)?;
		self.check(client, response_type, &claims)
			.then_some(claims)
			.ok_or(Invalid)
	}

	fn check(
		&self,
		client: &RegisteredClient,
		response_type: Option<&str>,
		claims: &Map<String, Value>,
	) -> bool {
		let client_id = client.client_id.as_str();
		let is = |name: &str, expected: &str| {
			claims
				.get(name)
				.is_none_or(|value| value.as_str() == Some(expected))
		};
		let audience_ok = claims.get("aud").is_none_or(|aud| {
			aud.as_str() == Some(&self.issuer)
				|| aud
					.as_array()
					.is_some_and(|values| values.iter().any(|v| v.as_str() == Some(&self.issuer)))
		});
		// `seconds`: NumericDate, which may carry a fraction.
		let now = self.clock.now().epoch_secs() as f64;
		let time = |name: &str, holds: fn(f64, f64) -> bool| {
			claims
				.get(name)
				.is_none_or(|value| value.as_f64().is_some_and(|at| holds(at, now)))
		};
		is("client_id", client_id)
			&& is("iss", client_id)
			&& response_type.is_none_or(|expected| is("response_type", expected))
			&& audience_ok
			&& time("exp", |exp, now| exp > now)
			&& time("nbf", |nbf, now| nbf <= now + CLOCK_SKEW_SECS)
			&& !claims.contains_key("request")
			&& !claims.contains_key("request_uri")
	}
}
