//! `GET` and `POST /consent/requests/{id}`: the browser arrives from
//! `authorization` and goes back to it (US-003 to US-006).

use std::fmt::Write;

use axum::body::Bytes;
use axum::extract::rejection::{BytesRejection, PathRejection};
use axum::extract::{Path, State};
use axum::http::request::Parts;
use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use url::form_urlencoded;

use super::csrf::{self, CSRF_FIELD, CsrfToken};
use super::pages::{self, SHOWN_TO_FIELD};
use super::request::{context, cookies};
use super::state::ConsentHttpState;
use crate::consent_and_grants::application::ports::random;
use crate::consent_and_grants::application::{
	ScreenCall, ScreenOutcome, ScreenRefusal, UserDecision,
};

/// Ties an error the user sees to its entry in the operation log.
pub(super) fn correlation(state: &ConsentHttpState) -> String {
	random::<16>(state.entropy.as_ref()).map_or_else(
		|_| "no disponible".to_owned(),
		|bytes| {
			bytes.iter().fold(String::new(), |mut hex, byte| {
				let _ = write!(hex, "{byte:02x}");
				hex
			})
		},
	)
}

/// The error page, with its reason in the operation log only.
fn refused(state: &ConsentHttpState, status: StatusCode, reason: &str) -> Response {
	let correlation_id = correlation(state);
	state.log.error_page(&correlation_id, reason);
	pages::error(status, &correlation_id)
}

fn refusal(state: &ConsentHttpState, refusal: ScreenRefusal) -> Response {
	let status = match refusal {
		ScreenRefusal::Unavailable => StatusCode::SERVICE_UNAVAILABLE,
		ScreenRefusal::UnusableRequest
		| ScreenRefusal::NoSessionOfTheUser
		| ScreenRefusal::OtherUser
		| ScreenRefusal::ClientNotActive => StatusCode::BAD_REQUEST,
	};
	refused(state, status, refusal.as_str())
}

/// An identifier that cannot be read is one that does not exist.
pub(super) fn call(id: Result<Path<String>, PathRejection>, parts: &Parts) -> ScreenCall {
	ScreenCall {
		id: id.map(|Path(id)| id).unwrap_or_default(),
		cookies: cookies(&parts.headers),
		context: context(parts),
	}
}

pub(super) async fn show(
	State(state): State<ConsentHttpState>,
	id: Result<Path<String>, PathRejection>,
	parts: Parts,
) -> Response {
	let call = call(id, &parts);
	let view = match state.screen.show(&call).await {
		Ok(ScreenOutcome::Show(view)) => view,
		Ok(ScreenOutcome::Return(location)) => {
			return match HeaderValue::from_str(&location) {
				Ok(location) => {
					(StatusCode::SEE_OTHER, [(header::LOCATION, location)]).into_response()
				}
				Err(_) => refusal(&state, ScreenRefusal::Unavailable),
			};
		}
		Err(reason) => return refusal(&state, reason),
	};
	let Ok((token, cookie)) = CsrfToken::of(&parts.headers, state.entropy.as_ref()) else {
		return refusal(&state, ScreenRefusal::Unavailable);
	};
	// The identifier was accepted: it is base64url.
	let action = format!("/consent/requests/{}", call.id);
	let mut response = pages::consent(&action, &token, &view);
	if let Some(cookie) = cookie {
		response.headers_mut().append(header::SET_COOKIE, cookie);
	}
	response
}

struct Form {
	csrf_token: String,
	shown_to: String,
	decision: UserDecision,
}

/// The fields of the form; `None` if it is not that form.
fn read_form(headers: &HeaderMap, body: Result<Bytes, BytesRejection>) -> Option<Form> {
	let is_form = headers
		.get(header::CONTENT_TYPE)
		.and_then(|value| value.to_str().ok())
		.and_then(|value| value.split(';').next())
		.is_some_and(|mime| {
			mime.trim()
				.eq_ignore_ascii_case("application/x-www-form-urlencoded")
		});
	if !is_form {
		return None;
	}
	let (mut token, mut shown_to, mut decision) = (None, None, None);
	for (name, value) in form_urlencoded::parse(&body.ok()?) {
		let field = match &*name {
			CSRF_FIELD => &mut token,
			SHOWN_TO_FIELD => &mut shown_to,
			"decision" => &mut decision,
			_ => continue,
		};
		if field.replace(value.into_owned()).is_some() {
			return None;
		}
	}
	let decision = match decision?.as_str() {
		"accept" => UserDecision::Accept,
		"reject" => UserDecision::Reject,
		_ => return None,
	};
	// Without its token the form is forged; without the other field, of nobody.
	Some(Form {
		csrf_token: token.unwrap_or_default(),
		shown_to: shown_to.unwrap_or_default(),
		decision,
	})
}

pub(super) async fn decide(
	State(state): State<ConsentHttpState>,
	id: Result<Path<String>, PathRejection>,
	parts: Parts,
	body: Result<Bytes, BytesRejection>,
) -> Response {
	let Some(form) = read_form(&parts.headers, body) else {
		return refused(&state, StatusCode::BAD_REQUEST, "malformed_form");
	};
	if !csrf::verify(&parts.headers, &state.origin, &form.csrf_token) {
		return refused(&state, StatusCode::FORBIDDEN, "csrf");
	}
	let call = call(id, &parts);
	let decided = state
		.screen
		.decide(&call, &form.shown_to, form.decision)
		.await;
	match decided {
		Ok(ScreenOutcome::Return(location)) => pages::returning(&location),
		// A decision never shows the screen again.
		Ok(ScreenOutcome::Show(_)) => refusal(&state, ScreenRefusal::Unavailable),
		Err(reason) => refusal(&state, reason),
	}
}
