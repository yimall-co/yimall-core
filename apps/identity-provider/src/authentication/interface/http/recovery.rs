//! JSON routes of the password recovery under `/authn/requests/{id}/recovery`
//! (US-009). The route names, the field names and the error codes are
//! provisional (the SPEC defines none).
//!
//! - The first step answers **the same** whatever the identifier (FR-059): the
//!   same status, body and headers, so an unknown, an ineligible and an
//!   eligible account cannot be told apart.
//! - The recovery handle arrives in its `HttpOnly` cookie together with the
//!   browser cookie; the body never carries it. Without both, or with a handle
//!   of another request, the answer is 401 `recovery_expired`.
//! - Every state-changing route requires the CSRF protection (NFR-011).
//! - No response repeats a code, a password or a cookie value (NFR-007).

use axum::Json;
use axum::body::Bytes;
use axum::extract::rejection::BytesRejection;
use axum::extract::{Path, State};
use axum::http::request::Parts;
use axum::http::{HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use serde_json::{Map, Value, json};

use super::cookies::{
	browser_cookie, clear_recovery_cookie, recovery_cookie, session_cookies, set_browser_cookie,
	set_recovery_cookie, set_session_cookie,
};
use super::error::{factor_name, recovery_error_response, unavailable};
use super::login::{
	adopt_sessions, bad, browser_of, guard, read_object, request_context, request_id,
	return_to_authorization, text_field, with_cookies,
};
use super::state::AuthnHttpState;
use crate::authentication::application::{
	CodeCommand, PasswordCommand, RecoveryContext, RecoveryContinuation, RecoveryError,
	RecoveryFlow, RecoveryRequest, RecoveryStep, SecondFactorKind,
};
use crate::authentication::domain::{SecretText, SessionId};

/// Longest code accepted; longer is a malformed request.
const MAX_CODE_CHARS: usize = 64;

fn flow(state: &AuthnHttpState) -> Result<&RecoveryFlow, Box<Response>> {
	state
		.recovery
		.as_ref()
		.ok_or_else(|| Box::new(unavailable()))
}

/// The request, the recovery cookie and the browser cookie, or the answer to
/// give.
fn recovery_context(parts: &Parts, id: &str) -> Result<RecoveryContext, Box<Response>> {
	let request_id = request_id(id)?;
	let invalid = || Box::new(recovery_error_response(RecoveryError::RecoveryInvalid));
	let handle = recovery_cookie(&parts.headers).ok_or_else(invalid)?;
	let browser = browser_cookie(&parts.headers).ok_or_else(invalid)?;
	Ok(RecoveryContext {
		request_id,
		handle,
		browser: browser.hash(),
		session_cookies: session_cookies(&parts.headers),
		context: request_context(parts),
	})
}

fn code_field(object: &Map<String, Value>) -> Result<SecretText, Box<Response>> {
	// A missing code is the same as an empty one: a rejected code.
	let code = text_field(object, "code")?.unwrap_or_default();
	if code.chars().count() > MAX_CODE_CHARS {
		return Err(bad("el código es demasiado largo"));
	}
	Ok(SecretText::new(code))
}

/// `POST /authn/requests/{id}/recovery`. Body `{"identifier": "..."}` (FR-059).
/// The answer is the same for every identifier.
pub(super) async fn request(
	State(state): State<AuthnHttpState>,
	Path(id): Path<String>,
	parts: Parts,
	body: Result<Bytes, BytesRejection>,
) -> Response {
	if let Err(response) = guard(&state, &parts) {
		return *response;
	}
	let flow = match flow(&state) {
		Ok(flow) => flow,
		Err(response) => return *response,
	};
	let request_id = match request_id(&id) {
		Ok(id) => id,
		Err(response) => return *response,
	};
	let object = match read_object(&parts, body) {
		Ok(object) => object,
		Err(response) => return *response,
	};
	let identifier = match text_field(&object, "identifier") {
		Ok(identifier) => identifier.unwrap_or_default(),
		Err(response) => return *response,
	};
	// The browser cookie is set in every case, so its presence tells nothing.
	let (browser, new_browser) = match browser_of(&parts.headers) {
		Ok(found) => found,
		Err(response) => return *response,
	};
	if new_browser && let Err(response) = adopt_sessions(&state, &browser, &parts).await {
		return *response;
	}
	let browser_cookie = new_browser.then(|| set_browser_cookie(&browser));
	let result = flow
		.request_code(RecoveryRequest {
			request_id,
			identifier,
			context: request_context(&parts),
		})
		.await;
	match result {
		Ok(()) => with_cookies(
			(
				StatusCode::OK,
				Json(json!({
					"action": "recovery_code_requested",
					"message": "si la cuenta existe y está activa, recibirás un código por correo",
				})),
			)
				.into_response(),
			browser_cookie,
		),
		Err(error) => with_cookies(recovery_error_response(error), browser_cookie),
	}
}

fn step_name(step: &RecoveryStep) -> &'static str {
	match step {
		RecoveryStep::SecondFactor => "second_factor",
		RecoveryStep::NewPassword => "new_password",
	}
}

/// `POST /authn/requests/{id}/recovery/code`. Body
/// `{"identifier": "...", "code": "..."}` (FR-059, FR-060).
pub(super) async fn verify_code(
	State(state): State<AuthnHttpState>,
	Path(id): Path<String>,
	parts: Parts,
	body: Result<Bytes, BytesRejection>,
) -> Response {
	if let Err(response) = guard(&state, &parts) {
		return *response;
	}
	let flow = match flow(&state) {
		Ok(flow) => flow,
		Err(response) => return *response,
	};
	let request_id = match request_id(&id) {
		Ok(id) => id,
		Err(response) => return *response,
	};
	let object = match read_object(&parts, body) {
		Ok(object) => object,
		Err(response) => return *response,
	};
	let (identifier, code) = match (|| -> Result<_, Box<Response>> {
		Ok((
			text_field(&object, "identifier")?.unwrap_or_default(),
			code_field(&object)?,
		))
	})() {
		Ok(fields) => fields,
		Err(response) => return *response,
	};
	let (browser, new_browser) = match browser_of(&parts.headers) {
		Ok(found) => found,
		Err(response) => return *response,
	};
	if new_browser && let Err(response) = adopt_sessions(&state, &browser, &parts).await {
		return *response;
	}
	let browser_cookie = new_browser.then(|| set_browser_cookie(&browser));
	let result = flow
		.verify_code(CodeCommand {
			request_id,
			identifier,
			code,
			browser: browser.hash(),
			context: request_context(&parts),
		})
		.await;
	match result {
		// The handle travels in a cookie, never in the body (NFR-007).
		Ok(started) => with_cookies(
			(
				StatusCode::OK,
				Json(json!({"action": step_name(&started.next)})),
			)
				.into_response(),
			[Some(set_recovery_cookie(&started.handle)), browser_cookie]
				.into_iter()
				.flatten(),
		),
		Err(error) => with_cookies(recovery_error_response(error), browser_cookie),
	}
}

/// `GET /authn/requests/{id}/recovery/second-factor`: the factors the user can
/// use (FR-029, FR-060).
pub(super) async fn options(
	State(state): State<AuthnHttpState>,
	Path(id): Path<String>,
	parts: Parts,
) -> Response {
	let flow = match flow(&state) {
		Ok(flow) => flow,
		Err(response) => return *response,
	};
	let ctx = match recovery_context(&parts, &id) {
		Ok(ctx) => ctx,
		Err(response) => return *response,
	};
	match flow.options(&ctx).await {
		Ok(options) => (
			StatusCode::OK,
			Json(json!({
				"action": "second_factor",
				"factors": options.factors.iter().map(|kind| factor_name(*kind)).collect::<Vec<_>>(),
				"backup_code": options.backup_code,
			})),
		)
			.into_response(),
		Err(error) => recovery_error_response(error),
	}
}

/// `POST /authn/requests/{id}/recovery/second-factor/email-code` (FR-091,
/// BR-027).
pub(super) async fn send_second_factor_code(
	State(state): State<AuthnHttpState>,
	Path(id): Path<String>,
	parts: Parts,
) -> Response {
	if let Err(response) = guard(&state, &parts) {
		return *response;
	}
	let flow = match flow(&state) {
		Ok(flow) => flow,
		Err(response) => return *response,
	};
	let ctx = match recovery_context(&parts, &id) {
		Ok(ctx) => ctx,
		Err(response) => return *response,
	};
	match flow.send_second_factor_code(&ctx).await {
		Ok(sent) => (
			StatusCode::OK,
			Json(json!({"expires_at": sent.expires_at.epoch_secs()})),
		)
			.into_response(),
		Err(error) => recovery_error_response(error),
	}
}

/// `POST /authn/requests/{id}/recovery/second-factor`. Body
/// `{"factor": "totp" | "email" | "backup_code", "code": "..."}` (FR-060).
pub(super) async fn verify_second_factor(
	State(state): State<AuthnHttpState>,
	Path(id): Path<String>,
	parts: Parts,
	body: Result<Bytes, BytesRejection>,
) -> Response {
	if let Err(response) = guard(&state, &parts) {
		return *response;
	}
	let flow = match flow(&state) {
		Ok(flow) => flow,
		Err(response) => return *response,
	};
	let object = match read_object(&parts, body) {
		Ok(object) => object,
		Err(response) => return *response,
	};
	let (kind, code) = match (|| {
		let kind = match text_field(&object, "factor")?.as_deref() {
			Some("totp") => SecondFactorKind::Totp,
			Some("email") => SecondFactorKind::EmailCode,
			Some("backup_code") => SecondFactorKind::BackupCode,
			Some(_) => return Err(bad("el factor indicado no es válido")),
			None => return Err(bad("falta el campo «factor»")),
		};
		Ok((kind, code_field(&object)?))
	})() {
		Ok(fields) => fields,
		Err(response) => return *response,
	};
	let ctx = match recovery_context(&parts, &id) {
		Ok(ctx) => ctx,
		Err(response) => return *response,
	};
	match flow.verify_second_factor(&ctx, kind, &code).await {
		Ok(()) => (StatusCode::OK, Json(json!({"action": "new_password"}))).into_response(),
		Err(error) => recovery_error_response(error),
	}
}

/// `POST /authn/requests/{id}/recovery/password`. Body
/// `{"password": "...", "close_session"?: "..."}` (FR-061 to FR-069).
pub(super) async fn set_password(
	State(state): State<AuthnHttpState>,
	Path(id): Path<String>,
	parts: Parts,
	body: Result<Bytes, BytesRejection>,
) -> Response {
	if let Err(response) = guard(&state, &parts) {
		return *response;
	}
	let flow = match flow(&state) {
		Ok(flow) => flow,
		Err(response) => return *response,
	};
	let object = match read_object(&parts, body) {
		Ok(object) => object,
		Err(response) => return *response,
	};
	let command = match (|| -> Result<_, Box<Response>> {
		let password = text_field(&object, "password")?.unwrap_or_default();
		let close_session = match text_field(&object, "close_session")? {
			None => None,
			Some(raw) => {
				Some(SessionId::restore(&raw).map_err(|_| bad("la sesión indicada no es válida"))?)
			}
		};
		Ok(PasswordCommand {
			password: SecretText::new(password),
			close_session,
		})
	})() {
		Ok(command) => command,
		Err(response) => return *response,
	};
	let ctx = match recovery_context(&parts, &id) {
		Ok(ctx) => ctx,
		Err(response) => return *response,
	};
	match flow.set_password(&ctx, command).await {
		Ok(recovered) => {
			let body = match (&recovered.session, recovered.continuation) {
				// FR-068.
				(Some(_), RecoveryContinuation::ReturnToAuthorization) => {
					return_to_authorization(&state, &ctx.request_id)
				}
				// FR-069: the password changed and the user is invited back.
				(Some(_), RecoveryContinuation::PasswordChanged) => {
					json!({"action": "password_changed"})
				}
				// No session could be opened: the user signs in again.
				(None, _) => json!({"action": "login"}),
			};
			let mut cookies: Vec<HeaderValue> = vec![clear_recovery_cookie()];
			if let Some(session) = &recovered.session {
				// «Remember me» does not exist in the recovery: a session
				// cookie without it (BR-006).
				cookies.push(set_session_cookie(session.slot, &session.cookie, false));
			}
			with_cookies((StatusCode::OK, Json(body)).into_response(), cookies)
		}
		Err(error) => recovery_error_response(error),
	}
}
