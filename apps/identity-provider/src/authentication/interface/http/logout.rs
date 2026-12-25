//! JSON routes of the logout under `/authn/logout` (US-007). The route names,
//! the field names and the actions are provisional: the SPEC defines none, and
//! it does not say how `authorization` hands the browser over (doubt). HTML
//! screens are out of scope (decision 4): every route answers with what the
//! screen would show.
//!
//! - Every route requires the CSRF protection (NFR-011).
//! - Sessions are proved only by the slot cookies of the request; a `sid` in a
//!   body is a hint, never a credential (BR-015).
//! - Closing a session clears only the cookie of its slot.

use axum::Json;
use axum::body::Bytes;
use axum::extract::State;
use axum::extract::rejection::BytesRejection;
use axum::http::StatusCode;
use axum::http::request::Parts;
use axum::response::{IntoResponse, Response};
use serde_json::{Value, json};

use super::cookies::{clear_session_cookie, session_cookies};
use super::error::{invalid_request, unavailable};
use super::login::{bad, guard, read_object, request_context, text_field, with_cookies};
use super::state::AuthnHttpState;
use crate::authentication::application::ports::PendingRequestId;
use crate::authentication::application::{
	LogoutError, LogoutHints, LogoutStep, OpenSession, RequestError,
};
use crate::authentication::domain::{SessionId, Subject};

fn session_json(session: &OpenSession) -> Value {
	json!({
		"sid": session.sid.as_str(),
		"email": session.email.as_ref().map(|email| email.as_str()),
	})
}

fn hints(object: &serde_json::Map<String, Value>) -> Result<LogoutHints, Box<Response>> {
	let sid = match text_field(object, "sid")? {
		None => None,
		Some(raw) => {
			Some(SessionId::restore(&raw).map_err(|_| bad("la sesión indicada no es válida"))?)
		}
	};
	let sub = match text_field(object, "sub")? {
		None => None,
		Some(raw) => {
			Some(Subject::restore(&raw).map_err(|_| bad("la cuenta indicada no es válida"))?)
		}
	};
	Ok(LogoutHints {
		sid,
		sub,
		logout_hint: text_field(object, "logout_hint")?,
	})
}

/// The `request` of the body: the logout `authorization` handed over.
fn requested(
	object: &serde_json::Map<String, Value>,
) -> Result<Option<PendingRequestId>, Box<Response>> {
	match text_field(object, "request")? {
		None => Ok(None),
		Some(raw) => PendingRequestId::parse(&raw)
			.map(Some)
			.ok_or_else(|| bad("la solicitud indicada no es válida")),
	}
}

fn request_failure(error: RequestError) -> Response {
	match error {
		RequestError::NotFound => invalid_request("la solicitud indicada no es válida"),
		RequestError::Unavailable => unavailable(),
	}
}

fn back_to_authorization(location: &str) -> Value {
	json!({"action": "return_to_authorization", "location": location})
}

/// `POST /authn/logout/resolve` (FR-054, FR-055). Body `{"request"}` for a
/// logout of `authorization`, or `{"sid"?, "sub"?, "logout_hint"?}`. With
/// nothing to close, a requested logout goes back at once; no session is ever
/// closed here.
pub(super) async fn resolve(
	State(state): State<AuthnHttpState>,
	parts: Parts,
	body: Result<Bytes, BytesRejection>,
) -> Response {
	if let Err(response) = guard(&state, &parts) {
		return *response;
	}
	let object = match read_object(&parts, body) {
		Ok(object) => object,
		Err(response) => return *response,
	};
	let request = match requested(&object) {
		Ok(request) => request,
		Err(response) => return *response,
	};
	let hints = match &request {
		Some(id) => match state.flow.requested_logout(id).await {
			Ok(hints) => hints,
			Err(error) => return request_failure(error),
		},
		None => match hints(&object) {
			Ok(hints) => hints,
			Err(response) => return *response,
		},
	};
	let step = match state
		.flow
		.prepare_logout(&session_cookies(&parts.headers), &hints)
		.await
	{
		Ok(step) => step,
		Err(_) => return unavailable(),
	};
	let body = match step {
		LogoutStep::Confirm(session) => {
			json!({"action": "confirm_logout", "session": session_json(&session)})
		}
		LogoutStep::Select(sessions) => json!({
			"action": "select_session",
			"sessions": sessions.iter().map(session_json).collect::<Vec<Value>>(),
		}),
		LogoutStep::NothingToClose => match &request {
			Some(id) => match state.flow.finish_requested_logout(id).await {
				Ok(location) => back_to_authorization(&location),
				Err(error) => return request_failure(error),
			},
			None => json!({"action": "no_session"}),
		},
	};
	(StatusCode::OK, Json(body)).into_response()
}

/// `POST /authn/logout/confirm` (FR-056, FR-052). Body
/// `{"sid": "...", "request"?}`: the session the user confirmed. Closes only
/// that session and clears only the cookie of its slot.
pub(super) async fn confirm(
	State(state): State<AuthnHttpState>,
	parts: Parts,
	body: Result<Bytes, BytesRejection>,
) -> Response {
	if let Err(response) = guard(&state, &parts) {
		return *response;
	}
	let object = match read_object(&parts, body) {
		Ok(object) => object,
		Err(response) => return *response,
	};
	let sid = match text_field(&object, "sid") {
		Ok(Some(raw)) => match SessionId::restore(&raw) {
			Ok(sid) => sid,
			Err(_) => return *bad("la sesión indicada no es válida"),
		},
		Ok(None) => return *bad("falta el campo «sid»"),
		Err(response) => return *response,
	};
	let request = match requested(&object) {
		Ok(request) => request,
		Err(response) => return *response,
	};
	match state
		.flow
		.confirm_logout_with_context(
			&session_cookies(&parts.headers),
			&sid,
			&request_context(&parts),
		)
		.await
	{
		Ok(done) => {
			// The session is closed whatever `authorization` answers.
			let location = match &request {
				Some(id) => state.flow.finish_requested_logout(id).await.ok(),
				None => None,
			};
			let body = location.map_or_else(
				|| json!({"action": "logged_out"}),
				|location| back_to_authorization(&location),
			);
			with_cookies(
				(StatusCode::OK, Json(body)).into_response(),
				[clear_session_cookie(done.slot)],
			)
		}
		// The same answer whether the session does not exist, is closed or
		// belongs to a cookie the browser does not present (BR-015).
		Err(LogoutError::NotASession) => invalid_request("la sesión indicada no es válida"),
		Err(LogoutError::Unavailable) => unavailable(),
	}
}

/// `POST /authn/logout/reject` (FR-057): the user rejected the confirmation.
/// Nothing is closed. The result `cierre_rechazado` is in the body; how it
/// reaches `authorization` is not defined by the SPEC (doubt).
pub(super) async fn reject(State(state): State<AuthnHttpState>, parts: Parts) -> Response {
	if let Err(response) = guard(&state, &parts) {
		return *response;
	}
	(
		StatusCode::OK,
		Json(json!({"action": "logout_rejected", "result": "cierre_rechazado"})),
	)
		.into_response()
}
