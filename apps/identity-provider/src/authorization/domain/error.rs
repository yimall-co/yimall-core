//! Errors of the domain: a malformed value and the protocol error codes that
//! the rules of this context produce. Mapping them to HTTP belongs to the
//! interface.

use thiserror::Error;

/// A value that does not have the shape of its type. It names the field and
/// never carries the rejected value.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
#[error("invalid {0}")]
pub struct InvalidValue(pub &'static str);

/// Error codes of RFC 6749, RFC 8707 and OpenID Connect, written as the
/// protocol defines them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum ProtocolError {
	#[error("invalid_request")]
	InvalidRequest,
	#[error("invalid_client")]
	InvalidClient,
	#[error("invalid_grant")]
	InvalidGrant,
	#[error("unauthorized_client")]
	UnauthorizedClient,
	#[error("unsupported_grant_type")]
	UnsupportedGrantType,
	#[error("unsupported_response_type")]
	UnsupportedResponseType,
	#[error("invalid_scope")]
	InvalidScope,
	#[error("invalid_target")]
	InvalidTarget,
	#[error("access_denied")]
	AccessDenied,
	#[error("temporarily_unavailable")]
	TemporarilyUnavailable,
	#[error("login_required")]
	LoginRequired,
	#[error("consent_required")]
	ConsentRequired,
	#[error("interaction_required")]
	InteractionRequired,
	#[error("account_selection_required")]
	AccountSelectionRequired,
	#[error("invalid_request_object")]
	InvalidRequestObject,
	#[error("request_uri_not_supported")]
	RequestUriNotSupported,
	#[error("invalid_token")]
	InvalidToken,
	#[error("insufficient_scope")]
	InsufficientScope,
}
