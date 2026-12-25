//! Parses the `claims` parameter (OpenID Connect Core 5.5, FR-016).

use serde_json::{Map, Value};

use crate::authorization::domain::{ProtocolError, RequestedClaim, RequestedClaims};

/// Anything that is not the object of section 5.5 is `invalid_request`.
/// Unknown top-level members are ignored, as that section asks.
pub fn parse_claims(raw: &str) -> Result<RequestedClaims, ProtocolError> {
	let value: Value = serde_json::from_str(raw).map_err(|_| ProtocolError::InvalidRequest)?;
	let object = value.as_object().ok_or(ProtocolError::InvalidRequest)?;
	Ok(RequestedClaims {
		userinfo: member(object, "userinfo")?,
		id_token: member(object, "id_token")?,
	})
}

fn member(object: &Map<String, Value>, name: &str) -> Result<Vec<RequestedClaim>, ProtocolError> {
	let Some(value) = object.get(name) else {
		return Ok(Vec::new());
	};
	value
		.as_object()
		.ok_or(ProtocolError::InvalidRequest)?
		.iter()
		.map(|(name, constraint)| claim(name, constraint))
		.collect()
}

fn claim(name: &str, constraint: &Value) -> Result<RequestedClaim, ProtocolError> {
	let mut claim = RequestedClaim {
		name: name.to_owned(),
		essential: false,
		values: Vec::new(),
	};
	match constraint {
		Value::Null => return Ok(claim),
		Value::Object(members) => {
			if let Some(essential) = members.get("essential") {
				claim.essential = essential.as_bool().ok_or(ProtocolError::InvalidRequest)?;
			}
			let listed = match members.get("values") {
				Some(values) => values
					.as_array()
					.ok_or(ProtocolError::InvalidRequest)?
					.as_slice(),
				None => &[],
			};
			// A constraint that is not a string is kept as its JSON text, so
			// it still constrains and can never be met by accident.
			claim.values = members
				.get("value")
				.into_iter()
				.chain(listed)
				.map(|v| v.as_str().map_or_else(|| v.to_string(), str::to_owned))
				.collect();
		}
		_ => return Err(ProtocolError::InvalidRequest),
	}
	Ok(claim)
}
