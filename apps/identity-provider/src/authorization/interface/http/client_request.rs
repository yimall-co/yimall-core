//! Reading and refusing the requests of the endpoints that authenticate a
//! client with a form (token, revocation, introspection).

use std::net::SocketAddr;

use axum::Json;
use axum::body::Bytes;
use axum::extract::ConnectInfo;
use axum::extract::rejection::BytesRejection;
use axum::http::{Extensions, HeaderMap, HeaderValue, Method, StatusCode, header};
use axum::response::{IntoResponse, Response};
use serde_json::json;
use url::form_urlencoded;

use crate::authorization::application::{ClientCall, RequestForm};
use crate::authorization::domain::ProtocolError;

const BASIC_CHALLENGE: &str = "Basic realm=\"identity-provider\"";

impl ClientRequest {
	/// With the address of the socket.
	pub fn into_call(self, extensions: &Extensions) -> ClientCall {
		ClientCall {
			well_formed: self.well_formed,
			form: self.form,
			authorization: self.authorization,
			ip: extensions
				.get::<ConnectInfo<SocketAddr>>()
				.map(|ConnectInfo(address)| address.ip().to_canonical()),
		}
	}
}

pub(super) struct ClientRequest {
	/// `false` if it is not a POST with a readable urlencoded body (FR-046).
	pub well_formed: bool,
	pub form: RequestForm,
	pub authorization: Vec<String>,
}

pub(super) fn read(
	method: &Method,
	headers: &HeaderMap,
	body: Result<Bytes, BytesRejection>,
) -> ClientRequest {
	let is_form = headers
		.get(header::CONTENT_TYPE)
		.and_then(|value| value.to_str().ok())
		.and_then(|value| value.split(';').next())
		.is_some_and(|mime| {
			mime.trim()
				.eq_ignore_ascii_case("application/x-www-form-urlencoded")
		});
	let body = body.ok().filter(|_| is_form && method == Method::POST);
	let pairs = body
		.as_deref()
		.map(|body| form_urlencoded::parse(body).into_owned().collect());
	ClientRequest {
		well_formed: pairs.is_some(),
		form: RequestForm::new(pairs.unwrap_or_default()),
		authorization: headers
			.get_all(header::AUTHORIZATION)
			.iter()
			.map(|value| String::from_utf8_lossy(value.as_bytes()).into_owned())
			.collect(),
	}
}

pub(super) fn error_body(status: StatusCode, error: &str, description: &str) -> Response {
	(
		status,
		Json(json!({"error": error, "error_description": description})),
	)
		.into_response()
}

/// A protocol error with its status (RFC 6749, 5.2).
pub(super) fn refused(error: ProtocolError) -> Response {
	let (status, description) = match error {
		ProtocolError::InvalidRequest => (StatusCode::BAD_REQUEST, "the request is malformed"),
		ProtocolError::InvalidClient => (StatusCode::BAD_REQUEST, "client authentication failed"),
		ProtocolError::InvalidGrant => (StatusCode::BAD_REQUEST, "the grant is not valid"),
		ProtocolError::UnauthorizedClient => (
			StatusCode::BAD_REQUEST,
			"the client may not use this grant type",
		),
		ProtocolError::UnsupportedGrantType => {
			(StatusCode::BAD_REQUEST, "the grant type is not supported")
		}
		ProtocolError::InvalidScope => (StatusCode::BAD_REQUEST, "the scope is not valid"),
		ProtocolError::InvalidTarget => (StatusCode::BAD_REQUEST, "the resource is not valid"),
		ProtocolError::TemporarilyUnavailable => return unavailable(),
		_ => (StatusCode::BAD_REQUEST, "the request cannot be processed"),
	};
	error_body(status, &error.to_string(), description)
}

/// 401 with `WWW-Authenticate` only if the client used `Authorization`
/// (FR-052).
pub(super) fn invalid_client(via_header: bool) -> Response {
	let mut response = refused(ProtocolError::InvalidClient);
	if via_header {
		*response.status_mut() = StatusCode::UNAUTHORIZED;
		response.headers_mut().insert(
			header::WWW_AUTHENTICATE,
			HeaderValue::from_static(BASIC_CHALLENGE),
		);
	}
	response
}

pub(super) fn unavailable() -> Response {
	error_body(
		StatusCode::SERVICE_UNAVAILABLE,
		"temporarily_unavailable",
		"the request cannot be processed now",
	)
}

pub(super) async fn no_cache(mut response: Response) -> Response {
	let headers = response.headers_mut();
	headers.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
	headers.insert(header::PRAGMA, HeaderValue::from_static("no-cache"));
	response
}
