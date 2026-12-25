//! A `client_assertion` that was already used (FR-050, SPEC section 12).

use super::{ClientId, InvalidValue};
use crate::shared_kernel::Timestamp;

/// Its `jti` cannot be used again by the client until it expires.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UsedAssertion {
	client_id: ClientId,
	jti: String,
	expires_at: Timestamp,
}

impl UsedAssertion {
	/// The client chooses the `jti`: any text from 1 to 256 bytes.
	pub fn new(
		client_id: ClientId,
		jti: &str,
		expires_at: Timestamp,
	) -> Result<Self, InvalidValue> {
		if jti.is_empty() || jti.len() > 256 {
			return Err(InvalidValue("jti"));
		}
		Ok(Self {
			client_id,
			jti: jti.to_owned(),
			expires_at,
		})
	}

	pub fn client_id(&self) -> &ClientId {
		&self.client_id
	}

	pub fn jti(&self) -> &str {
		&self.jti
	}

	pub fn expires_at(&self) -> Timestamp {
		self.expires_at
	}
}
