//! Screens of the password recovery (US-009): identifier → code by email →
//! second factor, if any → new password. The same use case, cookies and
//! answers as the JSON routes; the pages are answered directly to each post.
//!
//! The first step shows **the same** screen whatever the identifier (FR-059).

use axum::body::Bytes;
use axum::extract::rejection::BytesRejection;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::http::request::Parts;
use axum::response::Response;

use super::super::cookies::{
	browser_cookie, clear_recovery_cookie, recovery_cookie, session_cookies, set_browser_cookie,
	set_recovery_cookie, set_session_cookie,
};
use super::super::login::{adopt_sessions, browser_of, request_context, with_cookies};
use super::super::state::AuthnHttpState;
use super::form::Fields;
use super::handlers::{Visit, parse_id, submitted, token_of};
use super::markup::Html;
use super::pages::{self, Forms, Problem, alert, invalid_attributes, page};
use crate::authentication::application::ports::PasswordPolicyRule;
use crate::authentication::application::{
	CodeCommand, OpenSession, PasswordCommand, Recovered, RecoveryContext, RecoveryContinuation,
	RecoveryError, RecoveryFlow, RecoveryRequest, RecoveryStep, SecondFactorKind,
};
use crate::authentication::domain::{BrowserId, RecoveryHandle, SecretText, SessionId};

const STEP: &str = "/recovery";

fn forms(visit: &Visit) -> Forms<'_> {
	Forms {
		step: STEP,
		..visit.forms()
	}
}

/// Without the recovery the screens are closed, like the JSON routes.
fn flow(state: &AuthnHttpState) -> Result<&RecoveryFlow, Box<Response>> {
	state
		.recovery
		.as_ref()
		.ok_or_else(|| Box::new(pages::error_page(StatusCode::SERVICE_UNAVAILABLE)))
}

// --- screens ---

/// The identifier to recover.
fn identifier_screen(visit: &Visit) -> Response {
	let fields = Html::of(
		"<label for=\"identifier\">Correo electrónico</label>\
		 <input type=\"email\" id=\"identifier\" name=\"identifier\" autocomplete=\"username\">\
		 <button type=\"submit\">Enviar código</button>",
	);
	page(
		StatusCode::OK,
		"Recuperar contraseña",
		Html::join([
			Html::of("<p>Te enviaremos un código a tu correo.</p>"),
			forms(visit).form("", fields),
			forms(visit).cancel(),
		]),
	)
}

/// FR-059: the same message for every identifier. The identifier travels back
/// in the form because the code step needs it.
fn code_screen(
	visit: &Visit,
	identifier: &str,
	status: StatusCode,
	error: Option<&'static str>,
) -> Response {
	let fields = Html::fill(
		"<input type=\"hidden\" name=\"identifier\" value=\"{}\">\
		 <label for=\"code\">Código recibido por correo</label>\
		 <input type=\"text\" id=\"code\" name=\"code\" autocomplete=\"one-time-code\" \
		 inputmode=\"numeric\" spellcheck=\"false\"{} required>\
		 <button type=\"submit\">Verificar</button>",
		&[&identifier, &invalid_attributes(error.is_some())],
	);
	page(
		status,
		"Revisa tu correo",
		Html::join([
			error
				.map(|message| alert("error", message))
				.unwrap_or_default(),
			Html::of(
				"<p>Si la cuenta existe y está activa, recibirás un código por correo. \
				 Escríbelo aquí.</p>",
			),
			forms(visit).form("/code", fields),
			Html::fill(
				"<p><a href=\"{}/recovery\">Pedir otro código</a></p>",
				&[&visit.base],
			),
			forms(visit).cancel(),
		]),
	)
}

fn broken_rule(rule: PasswordPolicyRule) -> Html {
	Html::of(match rule {
		PasswordPolicyRule::Length => "<li>Falta: de 8 a 64 caracteres</li>",
		PasswordPolicyRule::MissingUppercase => "<li>Falta: una mayúscula</li>",
		PasswordPolicyRule::MissingLowercase => "<li>Falta: una minúscula</li>",
		PasswordPolicyRule::MissingDigit => "<li>Falta: un número</li>",
		PasswordPolicyRule::MissingSymbol => "<li>Falta: un símbolo</li>",
	})
}

/// What the password screen says about the last attempt.
#[derive(Default)]
struct Refusal<'a> {
	message: Option<&'static str>,
	rules: &'a [PasswordPolicyRule],
	/// FR-050: the sessions to choose from to make room.
	sessions: &'a [OpenSession],
}

/// FR-061, FR-062: the rules are always visible; the password is never sent
/// back.
fn password_screen(visit: &Visit, status: StatusCode, refusal: Refusal<'_>) -> Response {
	let error = refusal
		.message
		.map(|message| alert("error", message))
		.unwrap_or_default();
	let broken = if refusal.rules.is_empty() {
		Html::default()
	} else {
		Html::fill(
			"<ul class=\"error\">{}</ul>",
			&[&Html::join(
				refusal.rules.iter().map(|rule| broken_rule(*rule)),
			)],
		)
	};
	let invalid = refusal.message.is_some() && refusal.sessions.is_empty();
	let described = Html::of(if invalid {
		" aria-invalid=\"true\" aria-describedby=\"error rules\""
	} else {
		" aria-describedby=\"rules\""
	});
	let fields = Html::fill(
		"<label for=\"password\">Nueva contraseña</label>\
		 <input type=\"password\" id=\"password\" name=\"password\" \
		 autocomplete=\"new-password\"{} required>{}\
		 <button type=\"submit\">Cambiar contraseña</button>",
		&[&described, &pages::session_choices(refusal.sessions)],
	);
	page(
		status,
		"Nueva contraseña",
		Html::join([
			error,
			broken,
			Html::of(
				"<p id=\"rules\">De 8 a 64 caracteres, con al menos una mayúscula, una \
				 minúscula, un número y un símbolo, y que no sea una contraseña filtrada.</p>",
			),
			forms(visit).form("/password", fields),
			forms(visit).cancel(),
		]),
	)
}

const CHANGED_TITLE: &str = "Tu contraseña se cambió";

fn changed_screen(message: Html) -> Response {
	page(StatusCode::OK, CHANGED_TITLE, message)
}

/// The errors after which the current screen cannot be shown again.
fn stop(visit: &Visit, error: RecoveryError) -> Response {
	let again = format!("{}{STEP}", visit.base);
	match error {
		RecoveryError::RecoveryInvalid => pages::stopped(
			StatusCode::UNAUTHORIZED,
			"La recuperación caducó.",
			Some(&again),
		),
		RecoveryError::Blocked { remaining_secs } => {
			pages::locked_out(&forms(visit), remaining_secs)
		}
		RecoveryError::AccountDisabled => pages::stopped(
			StatusCode::FORBIDDEN,
			"La cuenta está desactivada.",
			Some(&visit.base),
		),
		RecoveryError::RequestNotFound => pages::error_page(StatusCode::NOT_FOUND),
		_ => pages::error_page(StatusCode::SERVICE_UNAVAILABLE),
	}
}

// --- handlers ---

/// `GET …/recovery`: the form. Writes nothing and reads no account.
pub(super) async fn start(Path(id): Path<String>, parts: Parts) -> Response {
	let id = match parse_id(&id) {
		Ok(id) => id,
		Err(response) => return *response,
	};
	let (token, token_cookie) = match token_of(&parts.headers) {
		Ok(found) => found,
		Err(response) => return *response,
	};
	with_cookies(identifier_screen(&Visit::new(id, token)), token_cookie)
}

/// The browser identifier and, if it is new, its cookie. FR-110: it is handed
/// out only if the sessions moved to it.
async fn browser_for(
	state: &AuthnHttpState,
	parts: &Parts,
) -> Result<(BrowserId, Option<axum::http::HeaderValue>), Box<Response>> {
	let unavailable = || Box::new(pages::error_page(StatusCode::SERVICE_UNAVAILABLE));
	let (browser, new_browser) = browser_of(&parts.headers).map_err(|_| unavailable())?;
	if new_browser && adopt_sessions(state, &browser, parts).await.is_err() {
		return Err(unavailable());
	}
	let cookie = new_browser.then(|| set_browser_cookie(&browser));
	Ok((browser, cookie))
}

/// `POST …/recovery` (FR-059).
pub(super) async fn request(
	State(state): State<AuthnHttpState>,
	Path(id): Path<String>,
	parts: Parts,
	body: Result<Bytes, BytesRejection>,
) -> Response {
	let (visit, fields) = match submitted(&state, &id, &parts, body) {
		Ok(found) => found,
		Err(response) => return *response,
	};
	let flow = match flow(&state) {
		Ok(flow) => flow,
		Err(response) => return *response,
	};
	// The browser cookie is set in every case, so its presence tells nothing.
	let (_, cookie) = match browser_for(&state, &parts).await {
		Ok(found) => found,
		Err(response) => return *response,
	};
	let identifier = fields.get("identifier");
	let result = flow
		.request_code(RecoveryRequest {
			request_id: visit.id.clone(),
			identifier: identifier.to_owned(),
			context: request_context(&parts),
		})
		.await;
	let response = match result {
		Ok(()) => code_screen(&visit, identifier, StatusCode::OK, None),
		Err(error) => stop(&visit, error),
	};
	with_cookies(response, cookie)
}

fn context_of(
	visit: &Visit,
	parts: &Parts,
	browser: &BrowserId,
	handle: RecoveryHandle,
) -> RecoveryContext {
	RecoveryContext {
		request_id: visit.id.clone(),
		handle,
		browser: browser.hash(),
		session_cookies: session_cookies(&parts.headers),
		context: request_context(parts),
	}
}

async fn second_factor_screen(
	flow: &RecoveryFlow,
	visit: &Visit,
	ctx: &RecoveryContext,
	status: StatusCode,
	problem: Problem,
) -> Response {
	match flow.options(ctx).await {
		Ok(options) => pages::second_factor(&forms(visit), status, &options, problem),
		Err(error) => stop(visit, error),
	}
}

/// `POST …/recovery/code` (FR-059, FR-060).
pub(super) async fn verify_code(
	State(state): State<AuthnHttpState>,
	Path(id): Path<String>,
	parts: Parts,
	body: Result<Bytes, BytesRejection>,
) -> Response {
	let (visit, fields) = match submitted(&state, &id, &parts, body) {
		Ok(found) => found,
		Err(response) => return *response,
	};
	let flow = match flow(&state) {
		Ok(flow) => flow,
		Err(response) => return *response,
	};
	let (browser, cookie) = match browser_for(&state, &parts).await {
		Ok(found) => found,
		Err(response) => return *response,
	};
	let identifier = fields.get("identifier");
	let result = flow
		.verify_code(CodeCommand {
			request_id: visit.id.clone(),
			identifier: identifier.to_owned(),
			code: SecretText::new(fields.get("code").trim()),
			browser: browser.hash(),
			context: request_context(&parts),
		})
		.await;
	let response = match result {
		Ok(started) => {
			// The handle travels in a cookie, never in the page (NFR-007).
			let handle_cookie = set_recovery_cookie(&started.handle);
			let response = match started.next {
				RecoveryStep::NewPassword => {
					password_screen(&visit, StatusCode::OK, Refusal::default())
				}
				RecoveryStep::SecondFactor => {
					let ctx = context_of(&visit, &parts, &browser, started.handle);
					second_factor_screen(flow, &visit, &ctx, StatusCode::OK, Problem::default())
						.await
				}
			};
			with_cookies(response, [handle_cookie])
		}
		Err(RecoveryError::InvalidCode) => code_screen(
			&visit,
			identifier,
			StatusCode::UNAUTHORIZED,
			Some("El código no es válido."),
		),
		Err(error) => stop(&visit, error),
	};
	with_cookies(response, cookie)
}

/// A post after the code: the recovery and browser cookies are both needed.
fn step_submitted<'a>(
	state: &'a AuthnHttpState,
	raw_id: &str,
	parts: &Parts,
	body: Result<Bytes, BytesRejection>,
) -> Result<(&'a RecoveryFlow, Visit, Fields, RecoveryContext), Box<Response>> {
	let (visit, fields) = submitted(state, raw_id, parts, body)?;
	let flow = flow(state)?;
	let (Some(handle), Some(browser)) = (
		recovery_cookie(&parts.headers),
		browser_cookie(&parts.headers),
	) else {
		return Err(Box::new(stop(&visit, RecoveryError::RecoveryInvalid)));
	};
	let ctx = context_of(&visit, parts, &browser, handle);
	Ok((flow, visit, fields, ctx))
}

/// The second factor screen again with what went wrong.
async fn second_factor_failure(
	flow: &RecoveryFlow,
	visit: &Visit,
	ctx: &RecoveryContext,
	error: RecoveryError,
	factor: SecondFactorKind,
) -> Response {
	let mut retry_after = None;
	let (status, message) = match &error {
		RecoveryError::InvalidCode => (
			StatusCode::UNAUTHORIZED,
			"El código no es válido.".to_owned(),
		),
		RecoveryError::CodeNotSent { .. } => (
			StatusCode::BAD_GATEWAY,
			"No pudimos enviar el código por correo. Puedes usar otro método.".to_owned(),
		),
		RecoveryError::FactorNotAvailable => (
			StatusCode::CONFLICT,
			"Tu cuenta no tiene inscrito ese factor.".to_owned(),
		),
		RecoveryError::SendLimited {
			retry_after_secs, ..
		} => {
			retry_after = Some(*retry_after_secs);
			(
				StatusCode::TOO_MANY_REQUESTS,
				pages::send_limited_message(*retry_after_secs),
			)
		}
		_ => return stop(visit, error),
	};
	let problem = Problem {
		message: Some(message),
		invalid: (error == RecoveryError::InvalidCode).then_some(factor),
	};
	let response = second_factor_screen(flow, visit, ctx, status, problem).await;
	match retry_after {
		Some(secs) => pages::with_retry_after(response, secs),
		None => response,
	}
}

/// `POST …/recovery/second-factor/email-code` (FR-091, BR-027).
pub(super) async fn send_second_factor_code(
	State(state): State<AuthnHttpState>,
	Path(id): Path<String>,
	parts: Parts,
	body: Result<Bytes, BytesRejection>,
) -> Response {
	let (flow, visit, _, ctx) = match step_submitted(&state, &id, &parts, body) {
		Ok(found) => found,
		Err(response) => return *response,
	};
	match flow.send_second_factor_code(&ctx).await {
		Ok(_) => second_factor_screen(flow, &visit, &ctx, StatusCode::OK, Problem::default()).await,
		Err(error) => {
			second_factor_failure(flow, &visit, &ctx, error, SecondFactorKind::EmailCode).await
		}
	}
}

/// `POST …/recovery/second-factor` (FR-060).
pub(super) async fn verify_second_factor(
	State(state): State<AuthnHttpState>,
	Path(id): Path<String>,
	parts: Parts,
	body: Result<Bytes, BytesRejection>,
) -> Response {
	let (flow, visit, fields, ctx) = match step_submitted(&state, &id, &parts, body) {
		Ok(found) => found,
		Err(response) => return *response,
	};
	let kind = match fields.get("factor") {
		"totp" => SecondFactorKind::Totp,
		"email" => SecondFactorKind::EmailCode,
		"backup_code" => SecondFactorKind::BackupCode,
		_ => return pages::error_page(StatusCode::BAD_REQUEST),
	};
	let code = SecretText::new(fields.get("code").trim());
	match flow.verify_second_factor(&ctx, kind, &code).await {
		Ok(()) => password_screen(&visit, StatusCode::OK, Refusal::default()),
		Err(error) => second_factor_failure(flow, &visit, &ctx, error, kind).await,
	}
}

/// The end of the recovery (FR-068, FR-069).
fn recovered_screen(visit: &Visit, recovered: &Recovered, location: &str) -> Response {
	let response = match (&recovered.session, recovered.continuation) {
		// FR-068: the browser goes back to `authorization`.
		(Some(_), RecoveryContinuation::ReturnToAuthorization) => pages::returning(
			CHANGED_TITLE,
			Html::of("<p>Ya puedes continuar en la aplicación desde la que llegaste.</p>"),
			location,
		),
		(Some(_), RecoveryContinuation::PasswordChanged) => changed_screen(Html::of(
			"<p>Vuelve a la aplicación desde la que llegaste para continuar.</p>",
		)),
		(None, _) => changed_screen(Html::fill(
			"<p><a href=\"{}\">Inicia sesión</a></p>",
			&[&visit.base],
		)),
	};
	// «Remember me» does not exist in the recovery (BR-006).
	let session = recovered
		.session
		.as_ref()
		.map(|session| set_session_cookie(session.slot, &session.cookie, false));
	with_cookies(
		response,
		[Some(clear_recovery_cookie()), session]
			.into_iter()
			.flatten(),
	)
}

/// `POST …/recovery/password` (FR-061 to FR-069).
pub(super) async fn set_password(
	State(state): State<AuthnHttpState>,
	Path(id): Path<String>,
	parts: Parts,
	body: Result<Bytes, BytesRejection>,
) -> Response {
	let (flow, visit, fields, ctx) = match step_submitted(&state, &id, &parts, body) {
		Ok(found) => found,
		Err(response) => return *response,
	};
	let close_session = match fields.get("close_session") {
		"" => None,
		raw => match SessionId::restore(raw) {
			Ok(sid) => Some(sid),
			Err(_) => return pages::error_page(StatusCode::BAD_REQUEST),
		},
	};
	let command = PasswordCommand {
		password: SecretText::new(fields.get("password")),
		close_session,
	};
	match flow.set_password(&ctx, command).await {
		Ok(recovered) => {
			recovered_screen(&visit, &recovered, &state.flow.return_location(&visit.id))
		}
		Err(RecoveryError::PolicyViolation(rules)) => password_screen(
			&visit,
			StatusCode::UNPROCESSABLE_ENTITY,
			Refusal {
				message: Some("La contraseña no cumple las reglas."),
				rules: &rules,
				..Refusal::default()
			},
		),
		Err(RecoveryError::LeakedPassword) => password_screen(
			&visit,
			StatusCode::UNPROCESSABLE_ENTITY,
			Refusal {
				message: Some("La contraseña aparece en filtraciones conocidas; elige otra."),
				..Refusal::default()
			},
		),
		Err(RecoveryError::SessionLimitReached { sessions }) => password_screen(
			&visit,
			StatusCode::CONFLICT,
			Refusal {
				message: Some(
					"Este navegador ya tiene 5 sesiones. Elige una para cerrarla y escribe \
					 de nuevo la contraseña.",
				),
				sessions: &sessions,
				..Refusal::default()
			},
		),
		Err(error) => stop(&visit, error),
	}
}
