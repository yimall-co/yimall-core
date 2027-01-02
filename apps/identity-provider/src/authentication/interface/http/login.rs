//! JSON routes of the login flow under `/authn` (US-001, US-002, US-003,
//! US-010). HTML screens are out of scope (decision 4): every route answers
//! with the next step the screen would show.
//!
//! - The client IP comes from the socket (`ConnectInfo`), never from
//!   `X-Forwarded-For`. Without it the lockout cannot be applied and the
//!   login answers 503.
//! - Every state-changing route requires the CSRF protection (NFR-011).
//! - Bodies are `application/json` and limited by the router.
//! - No response repeats a password, a token or a cookie value (NFR-007).

use std::net::SocketAddr;

use axum::Json;
use axum::body::Bytes;
use axum::extract::rejection::BytesRejection;
use axum::extract::{ConnectInfo, Path, State};
use axum::http::request::Parts;
use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use serde_json::{Map, Value, json};

use super::cookies::{
	browser_cookie, clear_pending_login_cookie, clear_recovery_cookie, csrf_cookie,
	session_cookies, set_browser_cookie, set_csrf_cookie, set_pending_login_cookie,
	set_session_cookie,
};
use super::csrf;
use super::error::{
	csrf_rejected, invalid_request, json_error, login_error_response, request_error_response,
	request_not_found,
};
use super::state::AuthnHttpState;
use crate::authentication::application::ports::PendingRequestId;
use crate::authentication::application::{
	AccountChoice, ChooseError, LoginCommand, LoginError, LoginOutcome, NextStep,
};
use crate::authentication::domain::{
	BrowserId, CsrfToken, RequestContext, SecretText, SessionId, SourceIp, Subject,
};

/// Longest identifier or password accepted; longer is a malformed request.
const MAX_FIELD_CHARS: usize = 1_024;

pub(super) fn request_context(parts: &Parts) -> RequestContext {
	let mut context = RequestContext::none();
	if let Some(ConnectInfo(addr)) = parts.extensions.get::<ConnectInfo<SocketAddr>>().copied() {
		context = context.with_ip(SourceIp::from_socket(addr));
	}
	match parts
		.headers
		.get(header::USER_AGENT)
		.and_then(|value| value.to_str().ok())
	{
		Some(raw) => context.with_user_agent(raw),
		None => context,
	}
}

/// The browser of the request: its cookie, or a fresh identifier that the
/// response must set. A failure of the system randomness is answered 503.
pub(super) fn browser_of(headers: &HeaderMap) -> Result<(BrowserId, bool), Box<Response>> {
	match browser_cookie(headers) {
		Some(browser) => Ok((browser, false)),
		None => BrowserId::generate()
			.map(|browser| (browser, true))
			.map_err(|_| Box::new(super::error::unavailable())),
	}
}

/// FR-110: the response is about to assign `browser`, so the sessions the
/// request presents move to it. On failure the identifier must not be set: the
/// next request assigns one again.
pub(super) async fn adopt_sessions(
	state: &AuthnHttpState,
	browser: &BrowserId,
	parts: &Parts,
) -> Result<(), Box<Response>> {
	state
		.flow
		.adopt_sessions(&browser.hash(), &session_cookies(&parts.headers))
		.await
		.map_err(|_| Box::new(super::error::unavailable()))
}

pub(super) fn with_cookies(
	mut response: Response,
	cookies: impl IntoIterator<Item = HeaderValue>,
) -> Response {
	for cookie in cookies {
		response.headers_mut().append(header::SET_COOKIE, cookie);
	}
	response
}

/// The body of a hand-over: the client sends the browser to `location`.
pub(super) fn return_to_authorization(state: &AuthnHttpState, id: &PendingRequestId) -> Value {
	json!({
		"action": "return_to_authorization",
		"location": state.flow.return_location(id),
	})
}

fn step_response(state: &AuthnHttpState, id: &PendingRequestId, step: NextStep) -> Response {
	// The pending-login handle travels in a cookie, never in the body (NFR-007).
	let pending_cookie = match &step {
		NextStep::SecondFactor { pending } => Some(set_pending_login_cookie(pending)),
		_ => None,
	};
	let body = match step {
		NextStep::ReturnToAuthorization => return_to_authorization(state, id),
		NextStep::Login { prefill } => json!({
			"action": "login",
			"login_hint": prefill.as_ref().map(|email| email.as_str()),
		}),
		NextStep::SelectAccount { accounts } => json!({
			"action": "select_account",
			"accounts": accounts
				.iter()
				.map(|account| json!({"sub": account.sub.as_str(), "email": account.email.as_str()}))
				.collect::<Vec<Value>>(),
		}),
		NextStep::SecondFactor { .. } => json!({"action": "second_factor"}),
		NextStep::SelfRegistration => json!({"action": "self_registration"}),
	};
	with_cookies((StatusCode::OK, Json(body)).into_response(), pending_cookie)
}

/// `GET /authn/csrf`: starts the CSRF protection and the browser cookie. It
/// returns the token the client must echo in `X-CSRF-Token`. It does not
/// change authentication state; if it assigns the browser identifier, the
/// presented sessions move to it (FR-110).
pub(super) async fn csrf_token(State(state): State<AuthnHttpState>, parts: Parts) -> Response {
	let (browser, new_browser) = match browser_of(&parts.headers) {
		Ok(found) => found,
		Err(response) => return *response,
	};
	let (token, new_token) = match csrf_cookie(&parts.headers) {
		Some(token) => (token, false),
		None => match CsrfToken::generate() {
			Ok(token) => (token, true),
			Err(_) => return super::error::unavailable(),
		},
	};
	if new_browser && let Err(response) = adopt_sessions(&state, &browser, &parts).await {
		return *response;
	}
	let mut cookies = Vec::new();
	if new_browser {
		cookies.push(set_browser_cookie(&browser));
	}
	if new_token {
		cookies.push(set_csrf_cookie(&token));
	}
	with_cookies(
		(StatusCode::OK, Json(json!({"csrf_token": token.expose()}))).into_response(),
		cookies,
	)
}

pub(super) fn guard(state: &AuthnHttpState, parts: &Parts) -> Result<(), Box<Response>> {
	csrf::verify(&parts.headers, &state.allowed_origin).map_err(|_| Box::new(csrf_rejected()))
}

pub(super) fn request_id(raw: &str) -> Result<PendingRequestId, Box<Response>> {
	PendingRequestId::parse(raw).ok_or_else(|| Box::new(request_not_found()))
}

/// `POST /authn/requests/{id}/resolve` (US-001, US-002).
pub(super) async fn resolve(
	State(state): State<AuthnHttpState>,
	Path(id): Path<String>,
	parts: Parts,
) -> Response {
	if let Err(response) = guard(&state, &parts) {
		return *response;
	}
	let id = match request_id(&id) {
		Ok(id) => id,
		Err(response) => return *response,
	};
	// Only the slot cookies locate sessions (decision 12); the browser cookie
	// plays no part here.
	match state
		.flow
		.resolve(&id, &session_cookies(&parts.headers))
		.await
	{
		Ok(step) => step_response(&state, &id, step),
		Err(error) => request_error_response(error),
	}
}

/// `POST /authn/requests/{id}/account` (FR-012, FR-013). Body `{"sub": "..."}`
/// to use an account with a session or `{"other": true}` for another account.
pub(super) async fn choose_account(
	State(state): State<AuthnHttpState>,
	Path(id): Path<String>,
	parts: Parts,
	body: Result<Bytes, BytesRejection>,
) -> Response {
	if let Err(response) = guard(&state, &parts) {
		return *response;
	}
	let id = match request_id(&id) {
		Ok(id) => id,
		Err(response) => return *response,
	};
	let object = match read_object(&parts, body) {
		Ok(object) => object,
		Err(response) => return *response,
	};
	let choice = match account_choice(&object) {
		Ok(choice) => choice,
		Err(response) => return *response,
	};
	match state
		.flow
		.choose_account(&id, &session_cookies(&parts.headers), choice)
		.await
	{
		Ok(step) => step_response(&state, &id, step),
		Err(ChooseError::NotASession) => {
			invalid_request("la cuenta elegida no tiene una sesión en este navegador")
		}
		Err(ChooseError::Request(error)) => request_error_response(error),
	}
}

/// `POST /authn/requests/{id}/cancel` (FR-004).
pub(super) async fn cancel(
	State(state): State<AuthnHttpState>,
	Path(id): Path<String>,
	parts: Parts,
) -> Response {
	if let Err(response) = guard(&state, &parts) {
		return *response;
	}
	let id = match request_id(&id) {
		Ok(id) => id,
		Err(response) => return *response,
	};
	match state.flow.cancel(&id).await {
		// Nothing of the abandoned attempt stays in the browser.
		Ok(step) => with_cookies(
			step_response(&state, &id, step),
			[clear_pending_login_cookie(), clear_recovery_cookie()],
		),
		Err(error) => request_error_response(error),
	}
}

/// `POST /authn/requests/{id}/self-registration` (FR-093): the user chose
/// «crear cuenta». The answer hands control over to the self-registration of
/// `identity-and-accounts` with the pending request. The SPEC gives no URL for
/// that entry point, so none is invented (doubt).
pub(super) async fn start_self_registration(
	State(state): State<AuthnHttpState>,
	Path(id): Path<String>,
	parts: Parts,
) -> Response {
	if let Err(response) = guard(&state, &parts) {
		return *response;
	}
	let id = match request_id(&id) {
		Ok(id) => id,
		Err(response) => return *response,
	};
	match state.flow.start_self_registration(&id).await {
		Ok(step) => step_response(&state, &id, step),
		Err(error) => request_error_response(error),
	}
}

/// `POST /authn/requests/{id}/registration-return` (FR-095, FR-104): the
/// browser comes back from the self-registration. The answer is the login of
/// the same request, never another hand-over. Provisional name: the SPEC does
/// not say how the registration returns the browser (doubt).
pub(super) async fn return_from_self_registration(
	State(state): State<AuthnHttpState>,
	Path(id): Path<String>,
	parts: Parts,
) -> Response {
	if let Err(response) = guard(&state, &parts) {
		return *response;
	}
	let id = match request_id(&id) {
		Ok(id) => id,
		Err(response) => return *response,
	};
	match state.flow.return_from_self_registration(&id).await {
		Ok(step) => step_response(&state, &id, step),
		Err(error) => request_error_response(error),
	}
}

/// `POST /authn/requests/{id}/login` (US-003, US-010). Body
/// `{"identifier", "password", "remember"?, "close_session"?}`.
pub(super) async fn login(
	State(state): State<AuthnHttpState>,
	Path(id): Path<String>,
	parts: Parts,
	body: Result<Bytes, BytesRejection>,
) -> Response {
	if let Err(response) = guard(&state, &parts) {
		return *response;
	}
	let request_id = match request_id(&id) {
		Ok(id) => id,
		Err(response) => return *response,
	};
	let object = match read_object(&parts, body) {
		Ok(object) => object,
		Err(response) => return *response,
	};
	let fields = match login_fields(&object) {
		Ok(fields) => fields,
		Err(response) => return *response,
	};
	let (browser, new_browser) = match browser_of(&parts.headers) {
		Ok(found) => found,
		Err(response) => return *response,
	};
	let remember = fields.remember;
	let command = LoginCommand {
		request_id: request_id.clone(),
		identifier: fields.identifier,
		password: fields.password,
		remember,
		close_session: fields.close_session,
		browser: browser.hash(),
		browser_assigned: new_browser,
		session_cookies: session_cookies(&parts.headers),
		context: request_context(&parts),
	};
	let browser_cookie = new_browser.then(|| set_browser_cookie(&browser));
	match state.flow.login(command).await {
		Ok(LoginOutcome::Authenticated {
			session_cookie,
			slot,
			..
		}) => {
			let cookies = [
				Some(set_session_cookie(slot, &session_cookie, remember)),
				browser_cookie,
			]
			.into_iter()
			.flatten();
			with_cookies(
				step_response(&state, &request_id, NextStep::ReturnToAuthorization),
				cookies,
			)
		}
		// The handle travels in a cookie, never in the body (NFR-007).
		Ok(LoginOutcome::SecondFactorRequired { pending }) => with_cookies(
			step_response(&state, &request_id, NextStep::SecondFactor { pending }),
			browser_cookie,
		),
		Ok(LoginOutcome::EnrollmentRequired { pending }) => with_cookies(
			(StatusCode::OK, Json(json!({"action": "factor_enrollment"}))).into_response(),
			[Some(set_pending_login_cookie(&pending)), browser_cookie]
				.into_iter()
				.flatten(),
		),
		// Unavailable may mean the presented sessions could not move: the
		// identifier is not handed out, so the next request assigns again.
		Err(error @ LoginError::Unavailable) => login_error_response(error),
		Err(error) => with_cookies(login_error_response(error), browser_cookie),
	}
}

struct LoginFields {
	identifier: String,
	password: SecretText,
	remember: bool,
	close_session: Option<SessionId>,
}

fn login_fields(object: &Map<String, Value>) -> Result<LoginFields, Box<Response>> {
	// Missing identifier or password is the same as an empty one: a failure
	// (section 13), not a format error.
	let identifier = text_field(object, "identifier")?.unwrap_or_default();
	let password = text_field(object, "password")?.unwrap_or_default();
	let remember = match object.get("remember") {
		None | Some(Value::Null) => false,
		Some(Value::Bool(flag)) => *flag,
		Some(_) => return Err(bad("un campo tiene un tipo inválido")),
	};
	let close_session = match text_field(object, "close_session")? {
		None => None,
		Some(raw) => {
			Some(SessionId::restore(&raw).map_err(|_| bad("la sesión indicada no es válida"))?)
		}
	};
	Ok(LoginFields {
		identifier,
		password: SecretText::new(password),
		remember,
		close_session,
	})
}

fn account_choice(object: &Map<String, Value>) -> Result<AccountChoice, Box<Response>> {
	match (object.get("sub"), object.get("other")) {
		(Some(Value::String(raw)), None | Some(Value::Null) | Some(Value::Bool(false))) => {
			let sub = Subject::restore(raw).map_err(|_| bad("la cuenta indicada no es válida"))?;
			Ok(AccountChoice::Existing(sub))
		}
		(None | Some(Value::Null), Some(Value::Bool(true))) => Ok(AccountChoice::Other),
		_ => Err(bad("se espera «sub» o «other»: true")),
	}
}

pub(super) fn bad(description: &str) -> Box<Response> {
	Box::new(invalid_request(description))
}

pub(super) fn text_field(
	object: &Map<String, Value>,
	name: &str,
) -> Result<Option<String>, Box<Response>> {
	match object.get(name) {
		None | Some(Value::Null) => Ok(None),
		Some(Value::String(text)) if text.chars().count() <= MAX_FIELD_CHARS => {
			Ok(Some(text.clone()))
		}
		Some(Value::String(_)) => Err(bad("un campo es demasiado largo")),
		Some(_) => Err(bad("un campo tiene un tipo inválido")),
	}
}

pub(super) fn read_object(
	parts: &Parts,
	body: Result<Bytes, BytesRejection>,
) -> Result<Map<String, Value>, Box<Response>> {
	let is_json = parts
		.headers
		.get(header::CONTENT_TYPE)
		.and_then(|value| value.to_str().ok())
		.is_some_and(|value| {
			value
				.split(';')
				.next()
				.is_some_and(|mime| mime.trim().eq_ignore_ascii_case("application/json"))
		});
	if !is_json {
		return Err(Box::new(json_error(
			StatusCode::UNSUPPORTED_MEDIA_TYPE,
			"invalid_request",
			"el cuerpo debe ser application/json",
		)));
	}
	let bytes = body.map_err(|_| {
		Box::new(json_error(
			StatusCode::PAYLOAD_TOO_LARGE,
			"invalid_request",
			"el cuerpo de la solicitud es demasiado grande",
		))
	})?;
	match serde_json::from_slice::<Value>(&bytes) {
		Ok(Value::Object(object)) => Ok(object),
		_ => Err(bad("el cuerpo debe ser un objeto JSON válido")),
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	fn object(text: &str) -> Map<String, Value> {
		match serde_json::from_str::<Value>(text).unwrap() {
			Value::Object(object) => object,
			_ => panic!("not an object"),
		}
	}

	#[test]
	fn the_account_choice_needs_exactly_one_of_sub_or_other() {
		let sub = "7d4f0c1e-3b52-4a0e-9a53-0c4b1f5f2a10";
		assert!(matches!(
			account_choice(&object(&format!(r#"{{"sub": "{sub}"}}"#))),
			Ok(AccountChoice::Existing(_))
		));
		assert!(matches!(
			account_choice(&object(r#"{"other": true}"#)),
			Ok(AccountChoice::Other)
		));
		for bad in [
			"{}",
			r#"{"other": false}"#,
			r#"{"sub": "u-42"}"#,
			r#"{"sub": 7}"#,
			&format!(r#"{{"sub": "{sub}", "other": true}}"#),
		] {
			assert!(account_choice(&object(bad)).is_err(), "{bad}");
		}
	}

	#[test]
	fn login_fields_default_to_empty_and_reject_wrong_types() {
		let fields = login_fields(&object("{}")).ok().unwrap();
		assert!(fields.identifier.is_empty() && fields.password.expose().is_empty());
		assert!(!fields.remember && fields.close_session.is_none());
		for bad in [
			r#"{"identifier": 1}"#,
			r#"{"password": []}"#,
			r#"{"remember": "yes"}"#,
			r#"{"close_session": "not-a-sid"}"#,
		] {
			assert!(login_fields(&object(bad)).is_err(), "{bad}");
		}
		let long = "a".repeat(MAX_FIELD_CHARS + 1);
		assert!(login_fields(&object(&format!(r#"{{"password": "{long}"}}"#))).is_err());
	}
}
