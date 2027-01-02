//! `GET` and `POST /consent/interactions/{id}`: the consent in JSON, for
//! `identity-web` (US-003 to US-006, US-014, FR-058 to FR-060). The CSRF token
//! travels in the `X-CSRF-Token` header.

use std::fmt::Write;

use axum::Json;
use axum::body::Bytes;
use axum::extract::rejection::{BytesRejection, PathRejection};
use axum::extract::{Path, State};
use axum::http::request::Parts;
use axum::http::{StatusCode, header};
use axum::response::{IntoResponse, Response};
use serde_json::{Value, json};
use url::Url;

use super::csrf::{self, CsrfToken};
use super::descriptions::describe;
use super::request::{context, cookies};
use super::state::ConsentHttpState;
use crate::consent_and_grants::application::ports::random;
use crate::consent_and_grants::application::{
	ScreenCall, ScreenOutcome, ScreenRefusal, ScreenView, UserDecision,
};

const CSRF_HEADER: &str = "x-csrf-token";

/// Ties an error the user sees to its entry in the operation log.
fn correlation(state: &ConsentHttpState) -> String {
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

/// An identifier that cannot be read is one that does not exist.
fn call(id: Result<Path<String>, PathRejection>, parts: &Parts) -> ScreenCall {
	ScreenCall {
		id: id.map(|Path(id)| id).unwrap_or_default(),
		cookies: cookies(&parts.headers),
		context: context(parts),
	}
}

fn error(
	state: &ConsentHttpState,
	(status, code, description): (StatusCode, &str, &str),
	reason: &str,
) -> Response {
	let correlation_id = correlation(state);
	state.log.error_page(&correlation_id, reason);
	(
		status,
		Json(json!({
			"error": code,
			"error_description": description,
			"correlation_id": correlation_id,
		})),
	)
		.into_response()
}

/// FR-060: one answer for every cause but a dependency that does not answer;
/// the log tells them apart.
fn refusal(state: &ConsentHttpState, refusal: ScreenRefusal) -> Response {
	let answer = match refusal {
		ScreenRefusal::Unavailable => (
			StatusCode::SERVICE_UNAVAILABLE,
			"temporarily_unavailable",
			"el servicio no puede atender la solicitud ahora; reintente más tarde",
		),
		ScreenRefusal::UnusableRequest
		| ScreenRefusal::NoSessionOfTheUser
		| ScreenRefusal::OtherUser
		| ScreenRefusal::ClientNotActive => (
			StatusCode::NOT_FOUND,
			"not_found",
			"la solicitud no está disponible",
		),
	};
	error(state, answer, refusal.as_str())
}

fn return_to(location: &str) -> Response {
	Json(json!({"action": "return_to_authorization", "location": location})).into_response()
}

/// An address anyone may have registered: only the schemes a link can use.
fn address(raw: Option<&str>, schemes: &[&str]) -> Option<String> {
	Url::parse(raw?)
		.ok()
		.filter(|url| url.host_str().is_some() && schemes.contains(&url.scheme()))
		.map(Into::into)
}

fn view_json(view: &ScreenView, csrf: &CsrfToken) -> Value {
	let client = &view.client;
	let name = client
		.name
		.as_deref()
		.filter(|name| !name.trim().is_empty())
		.unwrap_or(client.client_id.as_str());
	let link = |raw: &Option<String>| address(raw.as_deref(), &["https", "http"]);
	json!({
		"action": "consent",
		"csrf_token": csrf.expose(),
		"shown_to": view.shown_to,
		"client": {
			"name": name,
			"logo_uri": address(client.logo_uri.as_deref(), &["https"]),
			"client_uri": link(&client.client_uri),
			"policy_uri": link(&client.policy_uri),
			"tos_uri": link(&client.tos_uri),
		},
		"permissions": describe(&view.to_accept),
	})
}

pub(super) async fn read(
	State(state): State<ConsentHttpState>,
	id: Result<Path<String>, PathRejection>,
	parts: Parts,
) -> Response {
	let view = match state.screen.show(&call(id, &parts)).await {
		Ok(ScreenOutcome::Show(view)) => view,
		Ok(ScreenOutcome::Return(location)) => return return_to(&location),
		Err(reason) => return refusal(&state, reason),
	};
	let Ok((token, cookie)) = CsrfToken::of(&parts.headers, state.entropy.as_ref()) else {
		return refusal(&state, ScreenRefusal::Unavailable);
	};
	let mut response = Json(view_json(&view, &token)).into_response();
	if let Some(cookie) = cookie {
		response.headers_mut().append(header::SET_COOKIE, cookie);
	}
	response
}

/// `{"decision": "accept" | "reject", "shown_to": "…"}`.
fn read_decision(
	parts: &Parts,
	body: Result<Bytes, BytesRejection>,
) -> Option<(UserDecision, String)> {
	let is_json = parts
		.headers
		.get(header::CONTENT_TYPE)
		.and_then(|value| value.to_str().ok())
		.and_then(|value| value.split(';').next())
		.is_some_and(|mime| mime.trim().eq_ignore_ascii_case("application/json"));
	if !is_json {
		return None;
	}
	let body: Value = serde_json::from_slice(&body.ok()?).ok()?;
	let decision = match body.get("decision")?.as_str()? {
		"accept" => UserDecision::Accept,
		"reject" => UserDecision::Reject,
		_ => return None,
	};
	Some((decision, body.get("shown_to")?.as_str()?.to_owned()))
}

pub(super) async fn decide(
	State(state): State<ConsentHttpState>,
	id: Result<Path<String>, PathRejection>,
	parts: Parts,
	body: Result<Bytes, BytesRejection>,
) -> Response {
	let submitted = parts
		.headers
		.get(CSRF_HEADER)
		.and_then(|value| value.to_str().ok())
		.unwrap_or_default();
	if !csrf::verify(&parts.headers, &state.origin, submitted) {
		let answer = (
			StatusCode::FORBIDDEN,
			"csrf_invalid",
			"la solicitud no está permitida",
		);
		return error(&state, answer, "csrf");
	}
	let Some((decision, shown_to)) = read_decision(&parts, body) else {
		let answer = (
			StatusCode::BAD_REQUEST,
			"invalid_request",
			"la decisión no es válida",
		);
		return error(&state, answer, "malformed_decision");
	};
	match state
		.screen
		.decide(&call(id, &parts), &shown_to, decision)
		.await
	{
		Ok(ScreenOutcome::Return(location)) => return_to(&location),
		Ok(ScreenOutcome::Show(_)) => refusal(&state, ScreenRefusal::Unavailable),
		Err(reason) => refusal(&state, reason),
	}
}
