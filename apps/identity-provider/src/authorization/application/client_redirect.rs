//! The answers sent to the `redirect_uri` of a client (RFC 6749, 4.1.2). Only a
//! [`RedirectUri`] already matched against the registered ones can be used.

use std::fmt;

use url::form_urlencoded;

use crate::authorization::domain::{AuthorizationCodeValue, ProtocolError, RedirectUri};

/// A ready location. It may carry a code, so `Debug` is redacted.
#[derive(Clone, PartialEq, Eq)]
pub struct ClientRedirect(String);

impl ClientRedirect {
	/// «Redirigir con error»: `error`, `error_description` and, if the request
	/// had it, `state`.
	pub fn error(
		uri: &RedirectUri,
		state: Option<&str>,
		error: ProtocolError,
		issuer: &str,
	) -> Self {
		let code = error.to_string();
		Self::append(
			uri,
			state,
			&[("error", &code), ("error_description", description(error))],
			issuer,
		)
	}

	/// The successful answer (FR-043).
	pub fn code(
		uri: &RedirectUri,
		state: Option<&str>,
		code: &AuthorizationCodeValue,
		issuer: &str,
	) -> Self {
		Self::append(uri, state, &[("code", code.expose())], issuer)
	}

	/// Back from a logout: only `state`, if the request had it (FR-103).
	pub fn logout(uri: &RedirectUri, state: Option<&str>) -> Self {
		let Some(state) = state else {
			return Self(uri.as_str().to_owned());
		};
		let mut query = form_urlencoded::Serializer::new(String::new());
		query.append_pair("state", state);
		Self(joined(uri.as_str(), &query.finish()))
	}

	/// The registered URI stays as it is, with its own query: parsing and
	/// writing it again could change it.
	fn append(
		uri: &RedirectUri,
		state: Option<&str>,
		pairs: &[(&str, &str)],
		issuer: &str,
	) -> Self {
		let mut query = form_urlencoded::Serializer::new(String::new());
		query.extend_pairs(pairs);
		if let Some(state) = state {
			query.append_pair("state", state);
		}
		// RFC 9207 (decision D-15): which server answered.
		query.append_pair("iss", issuer);
		Self(joined(uri.as_str(), &query.finish()))
	}

	pub fn location(&self) -> &str {
		&self.0
	}
}

fn joined(uri: &str, query: &str) -> String {
	let separator = match uri.contains('?') {
		false => "?",
		true if uri.ends_with('?') || uri.ends_with('&') => "",
		true => "&",
	};
	format!("{uri}{separator}{query}")
}

impl fmt::Debug for ClientRedirect {
	fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
		f.write_str("ClientRedirect(<redacted>)")
	}
}

/// ASCII without `"` or `\` (RFC 6749, 4.1.2.1); never carries received values.
fn description(error: ProtocolError) -> &'static str {
	match error {
		ProtocolError::InvalidRequest => "the authorization request is not valid",
		ProtocolError::UnauthorizedClient => "the client may not use this flow",
		ProtocolError::UnsupportedResponseType => "only response_type=code is supported",
		ProtocolError::InvalidScope => "no requested scope can be granted",
		ProtocolError::InvalidTarget => "the requested resource is not valid",
		ProtocolError::AccessDenied => "the request was denied",
		ProtocolError::TemporarilyUnavailable => "the service cannot answer now",
		ProtocolError::LoginRequired => "the user must sign in",
		ProtocolError::ConsentRequired => "the user must consent",
		ProtocolError::InteractionRequired => "the user must interact",
		ProtocolError::AccountSelectionRequired => "the user must select an account",
		ProtocolError::InvalidRequestObject => "the request object is not valid",
		ProtocolError::RequestUriNotSupported => "request_uri is not supported",
		ProtocolError::InvalidClient
		| ProtocolError::InvalidGrant
		| ProtocolError::UnsupportedGrantType
		| ProtocolError::InvalidToken
		| ProtocolError::InsufficientScope => "the request cannot be completed",
	}
}
