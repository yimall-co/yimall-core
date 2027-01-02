//! La cuenta propia en JSON, para `identity-web` (US-026, FR-136 a FR-141).
//!
//! Las mismas comprobaciones y casos de uso que las páginas. La credencial es
//! la cookie `HttpOnly` de la sesión: ninguna respuesta lleva un token
//! (BR-036). Toda petición que cambia algo exige el `Origin` del emisor y la
//! cabecera `X-CSRF-Token`, atada a esa sesión (FR-137).

use axum::body::Bytes;
use axum::extract::{Path, RawQuery, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::routing::{delete, get, post, put};
use axum::{Json, Router};
use serde_json::{Map, Value, json};

use super::super::accounts::{field_rule_name, password_rule_name, profile_field_name};
use super::super::error::{internal_error_response, json_error};
use super::session::{SESSION_COOKIE, Target, clear, csrf_matches};
use super::{AccountPagesState, Fields, Signed, Visit, with_cookies};
use crate::identity_and_accounts::application::instant::format_rfc3339;
use crate::identity_and_accounts::application::{
	EmailChangeError, EmailConfirmationError, MyAccountError, OwnDeletionError,
	PasswordChangeError, ProfileEdit, ProfileEditError,
};
use crate::identity_and_accounts::domain::{DELETION_GRACE_SECS, SecretText};
use crate::shared_kernel::DomainError;

const CSRF_HEADER: &str = "x-csrf-token";

pub(super) fn routes() -> Router<AccountPagesState> {
	Router::new()
		.route("/accounts/sign-in", get(sign_in))
		.route("/accounts/me", get(view))
		.route("/accounts/me/sensitive", get(sensitive))
		.route("/accounts/me/profile", put(save_profile))
		.route("/accounts/me/email", post(request_email))
		.route("/accounts/me/email/confirm", post(confirm_email))
		.route("/accounts/me/email/resend", post(resend_email))
		.route("/accounts/me/password", put(change_password))
		.route("/accounts/me/deletion", post(delete_account))
		.route(
			"/accounts/me/applications/{client_id}",
			delete(revoke_access),
		)
		.route("/accounts/cancel-deletion", post(cancel_deletion))
}

fn unavailable(error: &DomainError) -> Response {
	internal_error_response(&error.to_string())
}

/// FR-139.
fn unauthenticated() -> Response {
	json_error(
		StatusCode::UNAUTHORIZED,
		"unauthenticated",
		"no hay una sesión de «Mi cuenta» vigente",
	)
}

/// FR-140.
fn stale_authentication() -> Response {
	json_error(
		StatusCode::UNAUTHORIZED,
		"insufficient_user_authentication",
		"la operación exige una autenticación reciente",
	)
}

fn csrf_rejected() -> Response {
	json_error(
		StatusCode::FORBIDDEN,
		"csrf_invalid",
		"la solicitud no está permitida",
	)
}

fn bad_request() -> Response {
	json_error(
		StatusCode::BAD_REQUEST,
		"invalid_request",
		"el cuerpo debe ser un objeto JSON válido",
	)
}

fn invalid(fields: &[(&str, &str)]) -> Response {
	let fields: Vec<Value> = fields
		.iter()
		.map(|(field, rule)| json!({"field": field, "rule": rule}))
		.collect();
	(
		StatusCode::UNPROCESSABLE_ENTITY,
		Json(json!({
			"error": "invalid_request",
			"error_description": "uno o más campos no son válidos",
			"fields": fields,
		})),
	)
		.into_response()
}

fn no_content() -> Response {
	StatusCode::NO_CONTENT.into_response()
}

fn account_error(error: &MyAccountError) -> Response {
	match error {
		MyAccountError::NotActive => unauthenticated(),
		MyAccountError::Unavailable(error) => unavailable(error),
	}
}

/// Un objeto JSON; los campos ausentes o de otro tipo valen como vacíos y los
/// rechaza la validación.
struct Body(Map<String, Value>);

impl Body {
	fn read(visit: &Visit, bytes: &[u8]) -> Option<Self> {
		let is_json = visit
			.headers
			.get(axum::http::header::CONTENT_TYPE)
			.and_then(|value| value.to_str().ok())
			.and_then(|value| value.split(';').next())
			.is_some_and(|mime| mime.trim().eq_ignore_ascii_case("application/json"));
		if !is_json {
			return None;
		}
		match serde_json::from_slice(bytes) {
			Ok(Value::Object(object)) => Some(Self(object)),
			_ => None,
		}
	}

	fn text(&self, name: &str) -> &str {
		self.0.get(name).and_then(Value::as_str).unwrap_or_default()
	}
}

// Un rechazo es la respuesta que recibe la interfaz.
#[allow(clippy::result_large_err)]
impl AccountPagesState {
	async fn session_of(&self, visit: &Visit) -> Result<Signed, Response> {
		match self.open_session(visit).await {
			Ok(Some(signed)) => Ok(signed),
			Ok(None) => Err(unauthenticated()),
			Err(error) => Err(unavailable(&error)),
		}
	}

	/// La sesión de una petición que cambia algo (FR-137).
	async fn changing(&self, visit: &Visit) -> Result<Signed, Response> {
		let signed = self.session_of(visit).await?;
		let submitted = visit
			.headers
			.get(CSRF_HEADER)
			.and_then(|value| value.to_str().ok())
			.unwrap_or_default();
		if !self.origin.sent(&visit.headers) || !csrf_matches(&signed.token, submitted) {
			return Err(csrf_rejected());
		}
		Ok(signed)
	}

	async fn ensure_recent(&self, signed: &Signed) -> Result<(), Response> {
		let has_factor = self
			.has_factor(signed)
			.await
			.map_err(|error| unavailable(&error))?;
		if self.is_recent(signed, has_factor) {
			Ok(())
		} else {
			Err(stale_authentication())
		}
	}

	async fn changing_recently(&self, visit: &Visit) -> Result<Signed, Response> {
		let signed = self.changing(visit).await?;
		self.ensure_recent(&signed).await?;
		Ok(signed)
	}
}

/// Devuelve la respuesta de rechazo de un `Result`.
macro_rules! or_return {
	($outcome:expr) => {
		match $outcome {
			Ok(value) => value,
			Err(response) => return response,
		}
	};
}

/// `GET /accounts/sign-in?target=/account/email[&recent=true]`: la navegación
/// que inicia el flujo de FR-020 (FR-138). Con `recent`, exige autenticarse de
/// nuevo, con el segundo factor si la cuenta tiene uno (BR-011).
async fn sign_in(
	State(state): State<AccountPagesState>,
	RawQuery(query): RawQuery,
	visit: Visit,
) -> Response {
	let query = Fields::read(query.unwrap_or_default().as_bytes());
	let target = Target::from_path(query.get("target"));
	if query.get("recent") != "true" {
		return state.sign_in(target, false, false);
	}
	let has_factor = match state.open_session(&visit).await {
		Ok(Some(signed)) => match state.has_factor(&signed).await {
			Ok(has_factor) => has_factor,
			Err(error) => return unavailable(&error),
		},
		Ok(None) => false,
		Err(error) => return unavailable(&error),
	};
	state.sign_in(target, true, has_factor)
}

/// `GET /accounts/me` (FR-021, FR-133, FR-135). `applications` es `null` si no
/// se pueden consultar ahora.
async fn view(State(state): State<AccountPagesState>, visit: Visit) -> Response {
	let signed = or_return!(state.session_of(&visit).await);
	let account = match state.ports.my_account.view(&signed.session.sub).await {
		Ok(account) => account,
		Err(error) => return account_error(&error),
	};
	let pending_email = match state
		.ports
		.my_account
		.pending_email(&signed.session.sub)
		.await
	{
		Ok(pending) => pending,
		Err(error) => return unavailable(&error),
	};
	let applications =
		state
			.ports
			.applications
			.list(&signed.token)
			.await
			.ok()
			.map(|(found, has_more)| {
				let items: Vec<Value> = found
					.iter()
					.map(|application| {
						json!({
							"client_id": application.client_id,
							"name": application.name,
							"since": format_rfc3339(application.since),
							"permissions": application.permissions,
						})
					})
					.collect();
				json!({"items": items, "has_more": has_more})
			});
	let profile = &account.profile;
	Json(json!({
		"csrf_token": signed.csrf(),
		"email": profile.email().as_str(),
		"pending_email": pending_email.as_ref().map(|email| email.as_str()),
		"given_name": profile.given_name().as_str(),
		"family_name": profile.family_name().as_str(),
		"birth_date": profile.birth_date().date().to_iso(),
		"alias": profile.alias().map(|alias| alias.as_str()),
		"phone": profile.phone().map(|phone| phone.as_str()),
		"is_administrator": account.is_administrator,
		"applications": applications,
	}))
	.into_response()
}

/// `GET /accounts/me/sensitive`: ¿puede iniciar ya una operación sensible? La
/// interfaz lo pregunta antes de pedir datos (FR-140).
async fn sensitive(State(state): State<AccountPagesState>, visit: Visit) -> Response {
	let signed = or_return!(state.session_of(&visit).await);
	or_return!(state.ensure_recent(&signed).await);
	let deletion_due_at = state.ports.clock.now().plus_secs(DELETION_GRACE_SECS);
	Json(json!({"deletion_due_at": format_rfc3339(deletion_due_at)})).into_response()
}

async fn save_profile(
	State(state): State<AccountPagesState>,
	visit: Visit,
	body: Bytes,
) -> Response {
	let signed = or_return!(state.changing(&visit).await);
	let Some(body) = Body::read(&visit, &body) else {
		return bad_request();
	};
	let edit = ProfileEdit {
		given_name: body.text("given_name").to_owned(),
		family_name: body.text("family_name").to_owned(),
		birth_date: body.text("birth_date").to_owned(),
		alias: body.text("alias").to_owned(),
		phone: body.text("phone").to_owned(),
	};
	let saved = state
		.ports
		.my_account
		.update_profile(&signed.session.sub, &edit, &visit.context())
		.await;
	match saved {
		Ok(()) => no_content(),
		Err(ProfileEditError::Invalid(error)) => invalid(
			&error
				.issues()
				.iter()
				.map(|issue| (profile_field_name(issue.field), field_rule_name(issue.rule)))
				.collect::<Vec<_>>(),
		),
		Err(ProfileEditError::AliasTaken) => invalid(&[("alias", "taken")]),
		Err(ProfileEditError::Account(error)) => account_error(&error),
	}
}

/// FR-024, FR-026: 202 también si el correo es de otra cuenta.
async fn request_email(
	State(state): State<AccountPagesState>,
	visit: Visit,
	body: Bytes,
) -> Response {
	let signed = or_return!(state.changing_recently(&visit).await);
	let Some(body) = Body::read(&visit, &body) else {
		return bad_request();
	};
	let requested = state
		.ports
		.my_account
		.request_email_change(&signed.session.sub, body.text("email"), &visit.context())
		.await;
	match requested {
		Ok(()) => StatusCode::ACCEPTED.into_response(),
		Err(EmailChangeError::Invalid) => invalid(&[("email", "invalid_format")]),
		Err(EmailChangeError::Current) => invalid(&[("email", "current")]),
		Err(EmailChangeError::Account(error)) => account_error(&error),
	}
}

async fn confirm_email(
	State(state): State<AccountPagesState>,
	visit: Visit,
	body: Bytes,
) -> Response {
	let signed = or_return!(state.changing(&visit).await);
	let Some(body) = Body::read(&visit, &body) else {
		return bad_request();
	};
	let confirmed = state
		.ports
		.my_account
		.confirm_email_change(
			&signed.session.sub,
			body.text("code").trim(),
			&visit.context(),
		)
		.await;
	match confirmed {
		Ok(()) => no_content(),
		Err(EmailConfirmationError::Rejected) => json_error(
			StatusCode::BAD_REQUEST,
			"invalid_code",
			"el código no es válido o ha caducado",
		),
		// FR-101: el texto es el de la SPEC.
		Err(EmailConfirmationError::Taken) => json_error(
			StatusCode::CONFLICT,
			"conflict",
			"no se pudo cambiar el correo; inténtalo con otro",
		),
		Err(EmailConfirmationError::Account(error)) => account_error(&error),
	}
}

/// FR-008: la misma respuesta, se envíe o no.
async fn resend_email(State(state): State<AccountPagesState>, visit: Visit) -> Response {
	let signed = or_return!(state.changing(&visit).await);
	let resent = state
		.ports
		.my_account
		.resend_email_code(&signed.session.sub, &visit.context())
		.await;
	match resent {
		Err(EmailChangeError::Account(error)) => account_error(&error),
		_ => StatusCode::ACCEPTED.into_response(),
	}
}

/// BR-013: cierra todas las sesiones, también esta.
async fn change_password(
	State(state): State<AccountPagesState>,
	visit: Visit,
	body: Bytes,
) -> Response {
	let signed = or_return!(state.changing_recently(&visit).await);
	let Some(body) = Body::read(&visit, &body) else {
		return bad_request();
	};
	let changed = state
		.ports
		.my_account
		.change_password(
			&signed.session.sub,
			&SecretText::new(body.text("password")),
			&visit.context(),
		)
		.await;
	match changed {
		Ok(()) => with_cookies(no_content(), [clear(SESSION_COOKIE)]),
		Err(PasswordChangeError::Rejected(rejection)) => invalid(
			&rejection
				.rules()
				.iter()
				.map(|rule| ("password", password_rule_name(*rule)))
				.collect::<Vec<_>>(),
		),
		Err(PasswordChangeError::Account(error)) => account_error(&error),
	}
}

async fn delete_account(State(state): State<AccountPagesState>, visit: Visit) -> Response {
	let signed = or_return!(state.changing_recently(&visit).await);
	let deleted = state
		.ports
		.my_account
		.request_deletion(&signed.session.sub, &visit.context())
		.await;
	match deleted {
		Ok(due_at) => with_cookies(
			Json(json!({"due_at": format_rfc3339(due_at)})).into_response(),
			[clear(SESSION_COOKIE)],
		),
		// FR-068.
		Err(OwnDeletionError::Administrator) => json_error(
			StatusCode::CONFLICT,
			"conflict",
			"un administrador no puede borrar su propia cuenta",
		),
		Err(OwnDeletionError::Account(error)) => account_error(&error),
	}
}

/// FR-134.
async fn revoke_access(
	State(state): State<AccountPagesState>,
	Path(client_id): Path<String>,
	visit: Visit,
) -> Response {
	let signed = or_return!(state.changing(&visit).await);
	let revoked = state
		.ports
		.applications
		.revoke(
			&signed.token,
			&client_id,
			visit.address.map(|address| address.ip()),
		)
		.await;
	match revoked {
		Ok(()) => no_content(),
		Err(error) => unavailable(&error),
	}
}

/// FR-141. Sin sesión: la cuenta no puede iniciarla. La credencial es el
/// código del enlace, y el `Origin` impide que lo envíe otro sitio.
async fn cancel_deletion(
	State(state): State<AccountPagesState>,
	visit: Visit,
	body: Bytes,
) -> Response {
	if !state.origin.sent(&visit.headers) {
		return csrf_rejected();
	}
	let Some(body) = Body::read(&visit, &body) else {
		return bad_request();
	};
	match state
		.ports
		.my_account
		.cancel_deletion(body.text("token"), &visit.context())
		.await
	{
		Ok(true) => no_content(),
		Ok(false) => json_error(
			StatusCode::BAD_REQUEST,
			"invalid_link",
			"el enlace no es válido o ya se usó",
		),
		Err(error) => unavailable(&error),
	}
}
