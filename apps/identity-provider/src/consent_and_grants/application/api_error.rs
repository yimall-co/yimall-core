//! Why an API refused a request.

use thiserror::Error;

use super::ports::AccessError;
use crate::shared_kernel::DomainError;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum ApiError {
	#[error("unauthenticated")]
	Unauthenticated,
	#[error("insufficient_user_authentication")]
	MfaRequired,
	#[error("forbidden")]
	Forbidden,
	/// The token was issued to a third party client (FR-057).
	#[error("forbidden")]
	NotFirstParty,
	/// It names the parameter, never its value.
	#[error("invalid_request: {0}")]
	InvalidRequest(&'static str),
	#[error("not_found")]
	NotFound,
	#[error("temporarily_unavailable")]
	Unavailable,
}

impl From<AccessError> for ApiError {
	fn from(error: AccessError) -> Self {
		match error {
			AccessError::Unauthenticated => Self::Unauthenticated,
			AccessError::MfaRequired => Self::MfaRequired,
			AccessError::Forbidden => Self::Forbidden,
			AccessError::Unavailable => Self::Unavailable,
		}
	}
}

/// Failing closed: whatever went wrong inside, nothing was done.
impl From<DomainError> for ApiError {
	fn from(_: DomainError) -> Self {
		Self::Unavailable
	}
}

/// A page number of a query: 1 if absent.
pub(super) fn page_number(raw: Option<&str>) -> Result<u32, ApiError> {
	match raw {
		None => Ok(1),
		Some(raw) => raw
			.parse::<u32>()
			.ok()
			.filter(|page| *page >= 1 && raw.bytes().all(|b| b.is_ascii_digit()))
			.ok_or(ApiError::InvalidRequest("page")),
	}
}
