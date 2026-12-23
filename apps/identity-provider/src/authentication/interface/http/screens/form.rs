//! Bodies of the native form posts (`application/x-www-form-urlencoded`).

use std::collections::HashMap;

use axum::body::Bytes;
use axum::extract::rejection::BytesRejection;
use axum::http::{HeaderMap, StatusCode, header};
use url::form_urlencoded;
use zeroize::Zeroizing;

/// Longest value accepted, the same as in the JSON API.
const MAX_FIELD_CHARS: usize = 1_024;

/// The fields of a form. The values are wiped on drop (NFR-007); there is no
/// `Debug`, they may hold passwords and codes.
pub(super) struct Fields(HashMap<String, Zeroizing<String>>);

impl Fields {
	/// The value of a field; a missing one is empty.
	pub fn get(&self, name: &str) -> &str {
		self.0.get(name).map_or("", |value| value.as_str())
	}
}

/// The fields, or the status to answer: not a form, too large, a value too
/// long or a repeated field.
pub(super) fn read(
	headers: &HeaderMap,
	body: Result<Bytes, BytesRejection>,
) -> Result<Fields, StatusCode> {
	let is_form = headers
		.get(header::CONTENT_TYPE)
		.and_then(|value| value.to_str().ok())
		.and_then(|value| value.split(';').next())
		.is_some_and(|mime| {
			mime.trim()
				.eq_ignore_ascii_case("application/x-www-form-urlencoded")
		});
	if !is_form {
		return Err(StatusCode::UNSUPPORTED_MEDIA_TYPE);
	}
	let bytes = body.map_err(|_| StatusCode::PAYLOAD_TOO_LARGE)?;
	let mut fields = HashMap::new();
	for (name, value) in form_urlencoded::parse(&bytes) {
		let value = Zeroizing::new(value.into_owned());
		if value.chars().count() > MAX_FIELD_CHARS
			|| fields.insert(name.into_owned(), value).is_some()
		{
			return Err(StatusCode::BAD_REQUEST);
		}
	}
	Ok(Fields(fields))
}
