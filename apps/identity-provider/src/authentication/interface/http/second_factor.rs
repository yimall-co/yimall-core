//! JSON routes of the second factor and of the factor enrollment under
//! `/authn/requests/{id}` (US-004, US-005). The route names, the field names
//! and the error codes are provisional (the SPEC defines none).
//!
//! - The pending login handle arrives in its `HttpOnly` cookie, together with
//!   the browser cookie; the body never carries it. Without both, or with a
//!   handle of another request, the answer is 401 `login_expired`.
//! - Every state-changing route requires the CSRF protection (NFR-011).
//! - No response repeats a code, a secret handle or a cookie value, except what
//!   the user must see once: the TOTP secret and the backup codes (FR-041,
//!   FR-044), always with `no-store`.

use axum::Json;
use axum::body::Bytes;
use axum::extract::rejection::BytesRejection;
use axum::extract::{Path, State};
use axum::http::request::Parts;
use axum::http::{HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use serde_json::{Map, Value, json};

use super::cookies::{
	browser_cookie, clear_pending_login_cookie, pending_login_cookie, session_cookies,
	set_session_cookie,
};
use super::error::{factor_name, step_error_response};
use super::login::{
	bad, guard, read_object, request_context, request_id, return_to_authorization, text_field,
	with_cookies,
};
use super::screens::qr::symbol;
use super::state::AuthnHttpState;
use crate::authentication::application::ports::FactorKind;
use crate::authentication::application::{Completed, SecondFactorKind, StepContext, StepError};
use crate::authentication::domain::{PendingStep, SecretText};

/// Longest code accepted; longer is a malformed request.
const MAX_CODE_CHARS: usize = 64;

/// The request, the pending-login cookie and the browser cookie, or the answer
/// to give.
fn step_context(parts: &Parts, id: &str) -> Result<StepContext, Box<Response>> {
	let request_id = request_id(id)?;
	let handle = pending_login_cookie(&parts.headers)
		.ok_or_else(|| Box::new(step_error_response(StepError::PendingInvalid)))?;
	let browser = browser_cookie(&parts.headers)
		.ok_or_else(|| Box::new(step_error_response(StepError::PendingInvalid)))?;
	Ok(StepContext {
		request_id,
		handle,
		browser: browser.hash(),
		session_cookies: session_cookies(&parts.headers),
		context: request_context(parts),
	})
}

fn authenticated(mut body: Value, completed: &Completed, extra: Value) -> Response {
	if let (Some(target), Value::Object(extra)) = (body.as_object_mut(), extra) {
		target.extend(extra);
	}
	let cookies: [HeaderValue; 2] = [
		set_session_cookie(
			completed.slot,
			&completed.session_cookie,
			completed.remember,
		),
		clear_pending_login_cookie(),
	];
	with_cookies((StatusCode::OK, Json(body)).into_response(), cookies)
}

fn code_field(object: &Map<String, Value>) -> Result<SecretText, Box<Response>> {
	// A missing code is the same as an empty one: a rejected code.
	let code = text_field(object, "code")?.unwrap_or_default();
	if code.chars().count() > MAX_CODE_CHARS {
		return Err(bad("el código es demasiado largo"));
	}
	Ok(SecretText::new(code))
}

fn factor_field(object: &Map<String, Value>) -> Result<String, Box<Response>> {
	text_field(object, "factor")?.ok_or_else(|| bad("falta el campo «factor»"))
}

/// `GET /authn/requests/{id}/second-factor`: the factors the user can use
/// (FR-029).
pub(super) async fn options(
	State(state): State<AuthnHttpState>,
	Path(id): Path<String>,
	parts: Parts,
) -> Response {
	let ctx = match step_context(&parts, &id) {
		Ok(ctx) => ctx,
		Err(response) => return *response,
	};
	match state.second_factor.options(&ctx).await {
		Ok(options) => (
			StatusCode::OK,
			Json(json!({
				"action": "second_factor",
				"factors": options.factors.iter().map(|kind| factor_name(*kind)).collect::<Vec<_>>(),
				"backup_code": options.backup_code,
			})),
		)
			.into_response(),
		Err(error) => step_error_response(error),
	}
}

async fn send_code(state: AuthnHttpState, id: String, parts: Parts, step: PendingStep) -> Response {
	if let Err(response) = guard(&state, &parts) {
		return *response;
	}
	let ctx = match step_context(&parts, &id) {
		Ok(ctx) => ctx,
		Err(response) => return *response,
	};
	match state.second_factor.send_code(&ctx, step).await {
		Ok(sent) => (
			StatusCode::OK,
			Json(json!({"expires_at": sent.expires_at.epoch_secs()})),
		)
			.into_response(),
		Err(error) => step_error_response(error),
	}
}

/// `POST /authn/requests/{id}/second-factor/email-code` (FR-030 to FR-032,
/// FR-039).
pub(super) async fn send_second_factor_code(
	State(state): State<AuthnHttpState>,
	Path(id): Path<String>,
	parts: Parts,
) -> Response {
	send_code(state, id, parts, PendingStep::SecondFactor).await
}

/// `POST /authn/requests/{id}/enrollment/email-code` (FR-043).
pub(super) async fn send_enrollment_code(
	State(state): State<AuthnHttpState>,
	Path(id): Path<String>,
	parts: Parts,
) -> Response {
	send_code(state, id, parts, PendingStep::Enrollment).await
}

/// `POST /authn/requests/{id}/second-factor`. Body
/// `{"factor": "totp" | "email" | "backup_code", "code": "..."}` (FR-035 to
/// FR-038).
pub(super) async fn verify(
	State(state): State<AuthnHttpState>,
	Path(id): Path<String>,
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
	let (kind, code) = match (|| {
		let kind = match factor_field(&object)?.as_str() {
			"totp" => SecondFactorKind::Totp,
			"email" => SecondFactorKind::EmailCode,
			"backup_code" => SecondFactorKind::BackupCode,
			_ => return Err(bad("el factor indicado no es válido")),
		};
		Ok((kind, code_field(&object)?))
	})() {
		Ok(fields) => fields,
		Err(response) => return *response,
	};
	let ctx = match step_context(&parts, &id) {
		Ok(ctx) => ctx,
		Err(response) => return *response,
	};
	match state.second_factor.verify(&ctx, kind, &code).await {
		Ok(completed) => authenticated(
			return_to_authorization(&state, &ctx.request_id),
			&completed,
			json!({}),
		),
		Err(error) => step_error_response(error),
	}
}

/// `POST /authn/requests/{id}/enrollment/totp`: starts a TOTP enrollment and
/// shows the secret once, as text and as the `otpauth://` URI of the QR code
/// (FR-041).
pub(super) async fn begin_totp(
	State(state): State<AuthnHttpState>,
	Path(id): Path<String>,
	parts: Parts,
) -> Response {
	if let Err(response) = guard(&state, &parts) {
		return *response;
	}
	let ctx = match step_context(&parts, &id) {
		Ok(ctx) => ctx,
		Err(response) => return *response,
	};
	match state.second_factor.begin_totp(&ctx).await {
		Ok(enrollment) => {
			let uri = enrollment.provisioning_uri.expose();
			// `identity-web` draws it: no library and no third party sees it.
			let qr = symbol(uri).map(|qr| json!({"side": qr.side, "path": qr.path}));
			(
				StatusCode::OK,
				Json(json!({
					"secret": enrollment.secret.expose(),
					"provisioning_uri": uri,
					"qr": qr,
				})),
			)
				.into_response()
		}
		Err(error) => step_error_response(error),
	}
}

/// `POST /authn/requests/{id}/enrollment`. Body
/// `{"factor": "totp" | "email", "code": "..."}` (FR-042 to FR-045).
pub(super) async fn confirm_enrollment(
	State(state): State<AuthnHttpState>,
	Path(id): Path<String>,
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
	let (kind, code) = match (|| {
		let kind = match factor_field(&object)?.as_str() {
			"totp" => FactorKind::Totp,
			"email" => FactorKind::Email,
			_ => return Err(bad("el factor indicado no es válido")),
		};
		Ok((kind, code_field(&object)?))
	})() {
		Ok(fields) => fields,
		Err(response) => return *response,
	};
	let ctx = match step_context(&parts, &id) {
		Ok(ctx) => ctx,
		Err(response) => return *response,
	};
	match state
		.second_factor
		.confirm_enrollment(&ctx, kind, &code)
		.await
	{
		Ok(enrolled) => {
			// FR-044: shown once.
			let codes: Vec<&str> = enrolled
				.backup_codes
				.iter()
				.map(|code| code.expose())
				.collect();
			authenticated(
				return_to_authorization(&state, &ctx.request_id),
				&enrolled.completed,
				json!({"backup_codes": codes}),
			)
		}
		Err(error) => step_error_response(error),
	}
}
