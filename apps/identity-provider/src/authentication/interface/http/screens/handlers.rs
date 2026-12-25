//! Handlers of the screens: read the request, call the same use case as the
//! JSON route and pick the screen. The cookies are those of the JSON API.

use axum::body::Bytes;
use axum::extract::rejection::BytesRejection;
use axum::extract::{Path, State};
use axum::http::request::Parts;
use axum::http::{HeaderMap, HeaderValue, Method, StatusCode, header};
use axum::response::{IntoResponse, Response};

use super::super::cookies::{
	browser_cookie, clear_pending_login_cookie, clear_recovery_cookie, csrf_cookie,
	pending_login_cookie, session_cookies, set_browser_cookie, set_csrf_cookie,
	set_pending_login_cookie, set_session_cookie,
};
use super::super::csrf::{self, CSRF_FIELD};
use super::super::login::{adopt_sessions, browser_of, request_context, with_cookies};
use super::super::state::AuthnHttpState;
use super::form::{self, Fields};
use super::pages::{self, Enrollment, Forms, LoginView, Problem};
use crate::authentication::application::ports::{FactorKind, PendingRequestId};
use crate::authentication::application::{
	AccountChoice, ChooseError, Completed, LoginCommand, LoginError, LoginOutcome, NextStep,
	RequestError, SecondFactorKind, StepContext, StepError,
};
use crate::authentication::domain::{
	BrowserId, CsrfToken, PendingLoginHandle, PendingStep, SecretText, SessionId, Subject,
};

/// The request being served and what its screens need.
pub(super) struct Visit {
	pub id: PendingRequestId,
	pub base: String,
	pub csrf: CsrfToken,
}

impl Visit {
	pub fn new(id: PendingRequestId, csrf: CsrfToken) -> Self {
		Self {
			base: format!("{}/requests/{}", super::SCREENS_PATH, id.as_str()),
			id,
			csrf,
		}
	}

	pub fn forms(&self) -> Forms<'_> {
		Forms {
			step: "",
			base: &self.base,
			csrf: &self.csrf,
		}
	}
}

pub(super) fn parse_id(raw: &str) -> Result<PendingRequestId, Box<Response>> {
	PendingRequestId::parse(raw).ok_or_else(|| Box::new(pages::error_page(StatusCode::NOT_FOUND)))
}

/// The CSRF token of the browser, or a new one with the cookie that sets it.
pub(super) fn token_of(
	headers: &HeaderMap,
) -> Result<(CsrfToken, Option<HeaderValue>), Box<Response>> {
	if let Some(token) = csrf_cookie(headers) {
		return Ok((token, None));
	}
	let token = CsrfToken::generate()
		.map_err(|_| Box::new(pages::error_page(StatusCode::SERVICE_UNAVAILABLE)))?;
	let cookie = set_csrf_cookie(&token);
	Ok((token, Some(cookie)))
}

/// The fields and the CSRF token of a native form post that passed the CSRF
/// protection (NFR-011). `again` is where a refused post can start over.
pub(super) fn checked_form(
	state: &AuthnHttpState,
	again: &str,
	parts: &Parts,
	body: Result<Bytes, BytesRejection>,
) -> Result<(CsrfToken, Fields), Box<Response>> {
	let fields =
		form::read(&parts.headers, body).map_err(|status| Box::new(pages::error_page(status)))?;
	let refused = || {
		Box::new(pages::stopped(
			StatusCode::FORBIDDEN,
			"No pudimos comprobar el formulario.",
			Some(again),
		))
	};
	csrf::verify_form(
		&parts.headers,
		&state.allowed_origin,
		Some(fields.get(CSRF_FIELD)),
	)
	.map_err(|_| refused())?;
	let token = csrf_cookie(&parts.headers).ok_or_else(refused)?;
	Ok((token, fields))
}

/// A native form post of the flow of a pending request.
pub(super) fn submitted(
	state: &AuthnHttpState,
	raw_id: &str,
	parts: &Parts,
	body: Result<Bytes, BytesRejection>,
) -> Result<(Visit, Fields), Box<Response>> {
	let id = parse_id(raw_id)?;
	let base = format!("{}/requests/{}", super::SCREENS_PATH, id.as_str());
	let (token, fields) = checked_form(state, &base, parts, body)?;
	Ok((Visit::new(id, token), fields))
}

fn request_failure(error: RequestError) -> Response {
	pages::error_page(match error {
		RequestError::NotFound => StatusCode::NOT_FOUND,
		RequestError::Unavailable => StatusCode::SERVICE_UNAVAILABLE,
	})
}

/// `GET /signin/requests/{id}`: where the browser arrives from
/// `authorization`. It does what `GET /authn/csrf` and `…/resolve` do.
pub(super) async fn entry(
	State(state): State<AuthnHttpState>,
	Path(id): Path<String>,
	parts: Parts,
) -> Response {
	let id = match parse_id(&id) {
		Ok(id) => id,
		Err(response) => return *response,
	};
	let (browser, new_browser) = match browser_of(&parts.headers) {
		Ok(found) => found,
		Err(_) => return pages::error_page(StatusCode::SERVICE_UNAVAILABLE),
	};
	let (token, token_cookie) = match token_of(&parts.headers) {
		Ok(found) => found,
		Err(response) => return *response,
	};
	// FR-110: the identifier is handed out only if the sessions moved to it.
	if new_browser && adopt_sessions(&state, &browser, &parts).await.is_err() {
		return pages::error_page(StatusCode::SERVICE_UNAVAILABLE);
	}
	let mut cookies = Vec::new();
	if new_browser {
		cookies.push(set_browser_cookie(&browser));
	}
	cookies.extend(token_cookie);
	let visit = Visit::new(id, token);
	let response = match state
		.flow
		.resolve(&visit.id, &session_cookies(&parts.headers))
		.await
	{
		Ok(step) => next_step(&state, &visit, &parts, browser, step).await,
		Err(error) => request_failure(error),
	};
	with_cookies(response, cookies)
}

/// The screen of what the flow decided.
async fn next_step(
	state: &AuthnHttpState,
	visit: &Visit,
	parts: &Parts,
	browser: BrowserId,
	step: NextStep,
) -> Response {
	match step {
		NextStep::ReturnToAuthorization => {
			let location = state.flow.return_location(&visit.id);
			// Arriving by navigation (SSO, `prompt=none`) no screen is shown
			// (FR-005); after a post the page moves on by itself.
			if parts.method == Method::GET {
				match HeaderValue::from_str(&location) {
					Ok(location) => {
						(StatusCode::SEE_OTHER, [(header::LOCATION, location)]).into_response()
					}
					Err(_) => pages::error_page(StatusCode::SERVICE_UNAVAILABLE),
				}
			} else {
				pages::handed_over(&location)
			}
		}
		NextStep::Login { prefill } => pages::login(
			&visit.forms(),
			StatusCode::OK,
			LoginView {
				identifier: prefill.as_ref().map_or("", |email| email.as_str()),
				..LoginView::default()
			},
		),
		NextStep::SelectAccount { accounts } => pages::select_account(&visit.forms(), &accounts),
		NextStep::SecondFactor { pending } => {
			ask_second_factor(state, visit, parts, browser, pending).await
		}
		NextStep::SelfRegistration => pages::self_registration(&visit.forms()),
	}
}

fn step_of(
	parts: &Parts,
	visit: &Visit,
	browser: &BrowserId,
	handle: &PendingLoginHandle,
) -> StepContext {
	StepContext {
		request_id: visit.id.clone(),
		handle: handle.clone(),
		browser: browser.hash(),
		session_cookies: session_cookies(&parts.headers),
		context: request_context(parts),
	}
}

/// The second factor screen right after the pending login was created: its
/// cookie goes out with it.
async fn ask_second_factor(
	state: &AuthnHttpState,
	visit: &Visit,
	parts: &Parts,
	browser: BrowserId,
	pending: PendingLoginHandle,
) -> Response {
	let ctx = step_of(parts, visit, &browser, &pending);
	let response =
		second_factor_screen(state, visit, &ctx, StatusCode::OK, Problem::default()).await;
	with_cookies(response, [set_pending_login_cookie(&pending)])
}

async fn second_factor_screen(
	state: &AuthnHttpState,
	visit: &Visit,
	ctx: &StepContext,
	status: StatusCode,
	problem: Problem,
) -> Response {
	match state.second_factor.options(ctx).await {
		Ok(options) => pages::second_factor(&visit.forms(), status, &options, problem),
		Err(error) => fatal(visit, error),
	}
}

/// `POST …/account` (FR-012, FR-013).
pub(super) async fn account(
	State(state): State<AuthnHttpState>,
	Path(id): Path<String>,
	parts: Parts,
	body: Result<Bytes, BytesRejection>,
) -> Response {
	let (visit, fields) = match submitted(&state, &id, &parts, body) {
		Ok(found) => found,
		Err(response) => return *response,
	};
	let choice = match (fields.get("sub"), fields.get("other")) {
		("", "true") => Some(AccountChoice::Other),
		(sub, "") => Subject::restore(sub).ok().map(AccountChoice::Existing),
		_ => None,
	};
	let Some(choice) = choice else {
		return pages::error_page(StatusCode::BAD_REQUEST);
	};
	let (browser, _) = match browser_of(&parts.headers) {
		Ok(found) => found,
		Err(_) => return pages::error_page(StatusCode::SERVICE_UNAVAILABLE),
	};
	match state
		.flow
		.choose_account(&visit.id, &session_cookies(&parts.headers), choice)
		.await
	{
		Ok(step) => next_step(&state, &visit, &parts, browser, step).await,
		Err(ChooseError::NotASession) => pages::stopped(
			StatusCode::BAD_REQUEST,
			"Esa cuenta ya no tiene una sesión en este navegador.",
			Some(&visit.base),
		),
		Err(ChooseError::Request(error)) => request_failure(error),
	}
}

/// `POST …/cancel` (FR-004).
pub(super) async fn cancel(
	State(state): State<AuthnHttpState>,
	Path(id): Path<String>,
	parts: Parts,
	body: Result<Bytes, BytesRejection>,
) -> Response {
	let (visit, _) = match submitted(&state, &id, &parts, body) {
		Ok(found) => found,
		Err(response) => return *response,
	};
	match state.flow.cancel(&visit.id).await {
		Ok(_) => with_cookies(
			pages::cancelled(&state.flow.return_location(&visit.id)),
			[clear_pending_login_cookie(), clear_recovery_cookie()],
		),
		Err(error) => request_failure(error),
	}
}

/// `POST …/login` (US-003, US-010).
pub(super) async fn login(
	State(state): State<AuthnHttpState>,
	Path(id): Path<String>,
	parts: Parts,
	body: Result<Bytes, BytesRejection>,
) -> Response {
	let (visit, fields) = match submitted(&state, &id, &parts, body) {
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
	let (browser, new_browser) = match browser_of(&parts.headers) {
		Ok(found) => found,
		Err(_) => return pages::error_page(StatusCode::SERVICE_UNAVAILABLE),
	};
	let remember = !fields.get("remember").is_empty();
	let command = LoginCommand {
		request_id: visit.id.clone(),
		identifier: fields.get("identifier").to_owned(),
		password: SecretText::new(fields.get("password")),
		remember,
		close_session,
		browser: browser.hash(),
		browser_assigned: new_browser,
		session_cookies: session_cookies(&parts.headers),
		context: request_context(&parts),
	};
	let browser_cookie = new_browser.then(|| set_browser_cookie(&browser));
	let view = LoginView {
		identifier: fields.get("identifier"),
		remember,
		..LoginView::default()
	};
	let retry = |status, error| {
		pages::login(
			&visit.forms(),
			status,
			LoginView {
				error: Some(error),
				..view
			},
		)
	};
	let response = match state.flow.login(command).await {
		Ok(LoginOutcome::Authenticated {
			session_cookie,
			slot,
			..
		}) => with_cookies(
			pages::signed_in(&state.flow.return_location(&visit.id)),
			[set_session_cookie(slot, &session_cookie, remember)],
		),
		Ok(LoginOutcome::SecondFactorRequired { pending }) => {
			ask_second_factor(&state, &visit, &parts, browser, pending).await
		}
		Ok(LoginOutcome::EnrollmentRequired { pending }) => with_cookies(
			pages::enrollment(
				&visit.forms(),
				StatusCode::OK,
				Enrollment::Choice,
				Problem::default(),
			),
			[set_pending_login_cookie(&pending)],
		),
		Err(LoginError::InvalidCredentials) => {
			retry(StatusCode::UNAUTHORIZED, "Credenciales incorrectas.")
		}
		Err(LoginError::AccountDisabled) => {
			retry(StatusCode::FORBIDDEN, "La cuenta está desactivada.")
		}
		Err(LoginError::SessionLimitReached { sessions }) => pages::login(
			&visit.forms(),
			StatusCode::CONFLICT,
			LoginView {
				identifier: fields.get("identifier"),
				remember,
				error: Some(
					"Este navegador ya tiene 5 sesiones. Elige una para cerrarla y escribe \
					 de nuevo tu contraseña.",
				),
				sessions: &sessions,
			},
		),
		Err(LoginError::Blocked { remaining_secs }) => {
			pages::locked_out(&visit.forms(), remaining_secs)
		}
		Err(LoginError::RequestNotFound) => pages::error_page(StatusCode::NOT_FOUND),
		Err(LoginError::SourceIpUnknown) => pages::error_page(StatusCode::SERVICE_UNAVAILABLE),
		// The presented sessions may not have moved: no identifier goes out.
		Err(LoginError::Unavailable) => {
			return pages::error_page(StatusCode::SERVICE_UNAVAILABLE);
		}
	};
	with_cookies(response, browser_cookie)
}

/// A second-factor or enrollment post: the pending login and browser cookies
/// are both needed.
fn step_submitted(
	state: &AuthnHttpState,
	raw_id: &str,
	parts: &Parts,
	body: Result<Bytes, BytesRejection>,
) -> Result<(Visit, Fields, StepContext), Box<Response>> {
	let (visit, fields) = submitted(state, raw_id, parts, body)?;
	let (Some(handle), Some(browser)) = (
		pending_login_cookie(&parts.headers),
		browser_cookie(&parts.headers),
	) else {
		return Err(Box::new(fatal(&visit, StepError::PendingInvalid)));
	};
	let ctx = step_of(parts, &visit, &browser, &handle);
	Ok((visit, fields, ctx))
}

/// The errors after which the code screen cannot be shown again.
fn fatal(visit: &Visit, error: StepError) -> Response {
	let base = Some(visit.base.as_str());
	match error {
		StepError::PendingInvalid => pages::stopped(
			StatusCode::UNAUTHORIZED,
			"El inicio de sesión caducó. Vuelve a introducir la contraseña.",
			base,
		),
		StepError::Blocked { remaining_secs } => pages::locked_out(&visit.forms(), remaining_secs),
		StepError::AccountDisabled => {
			pages::stopped(StatusCode::FORBIDDEN, "La cuenta está desactivada.", base)
		}
		StepError::SessionLimitReached { .. } => pages::stopped(
			StatusCode::CONFLICT,
			"Este navegador ya tiene 5 sesiones. Vuelve a empezar para cerrar una.",
			base,
		),
		StepError::RequestNotFound => pages::error_page(StatusCode::NOT_FOUND),
		_ => pages::error_page(StatusCode::SERVICE_UNAVAILABLE),
	}
}

/// What to say on the code screen itself, with its status.
fn recoverable(error: &StepError) -> Option<(StatusCode, String)> {
	let (status, message) = match error {
		StepError::InvalidCode => (StatusCode::UNAUTHORIZED, "El código no es válido."),
		StepError::CodeNotSent { .. } => (
			StatusCode::BAD_GATEWAY,
			"No pudimos enviar el código por correo. Puedes usar otro método.",
		),
		StepError::FactorNotAvailable => (
			StatusCode::CONFLICT,
			"Tu cuenta no tiene inscrito ese factor.",
		),
		StepError::AlreadyEnrolled => (StatusCode::CONFLICT, "Tu cuenta ya tiene ese factor."),
		StepError::EnrollmentNotStarted => (
			StatusCode::CONFLICT,
			"No hay una inscripción en curso. Elige un método.",
		),
		StepError::SendLimited {
			retry_after_secs, ..
		} => {
			return Some((
				StatusCode::TOO_MANY_REQUESTS,
				pages::send_limited_message(*retry_after_secs),
			));
		}
		_ => return None,
	};
	Some((status, message.to_owned()))
}

fn limited(response: Response, error: &StepError) -> Response {
	match error {
		StepError::SendLimited {
			retry_after_secs, ..
		} => pages::with_retry_after(response, *retry_after_secs),
		_ => response,
	}
}

async fn second_factor_failure(
	state: &AuthnHttpState,
	visit: &Visit,
	ctx: &StepContext,
	error: StepError,
	factor: SecondFactorKind,
) -> Response {
	let Some((status, message)) = recoverable(&error) else {
		return fatal(visit, error);
	};
	let problem = Problem {
		message: Some(message),
		invalid: (error == StepError::InvalidCode).then_some(factor),
	};
	let response = second_factor_screen(state, visit, ctx, status, problem).await;
	limited(response, &error)
}

fn enrollment_failure(
	visit: &Visit,
	error: StepError,
	view: Enrollment<'_>,
	factor: SecondFactorKind,
) -> Response {
	let Some((status, message)) = recoverable(&error) else {
		return fatal(visit, error);
	};
	let problem = Problem {
		message: Some(message),
		invalid: (error == StepError::InvalidCode).then_some(factor),
	};
	limited(
		pages::enrollment(&visit.forms(), status, view, problem),
		&error,
	)
}

/// The session of a completed step: its cookie, without the pending one.
fn completed_cookies(completed: &Completed) -> [HeaderValue; 2] {
	[
		set_session_cookie(
			completed.slot,
			&completed.session_cookie,
			completed.remember,
		),
		clear_pending_login_cookie(),
	]
}

/// `POST …/second-factor` (FR-035 to FR-038).
pub(super) async fn verify(
	State(state): State<AuthnHttpState>,
	Path(id): Path<String>,
	parts: Parts,
	body: Result<Bytes, BytesRejection>,
) -> Response {
	let (visit, fields, ctx) = match step_submitted(&state, &id, &parts, body) {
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
	match state.second_factor.verify(&ctx, kind, &code).await {
		Ok(completed) => with_cookies(
			pages::signed_in(&state.flow.return_location(&visit.id)),
			completed_cookies(&completed),
		),
		Err(error) => second_factor_failure(&state, &visit, &ctx, error, kind).await,
	}
}

/// `POST …/second-factor/email-code` (FR-030 to FR-032, FR-039).
pub(super) async fn send_second_factor_code(
	State(state): State<AuthnHttpState>,
	Path(id): Path<String>,
	parts: Parts,
	body: Result<Bytes, BytesRejection>,
) -> Response {
	let (visit, _, ctx) = match step_submitted(&state, &id, &parts, body) {
		Ok(found) => found,
		Err(response) => return *response,
	};
	match state
		.second_factor
		.send_code(&ctx, PendingStep::SecondFactor)
		.await
	{
		Ok(_) => {
			let problem = Problem::default();
			second_factor_screen(&state, &visit, &ctx, StatusCode::OK, problem).await
		}
		Err(error) => {
			second_factor_failure(&state, &visit, &ctx, error, SecondFactorKind::EmailCode).await
		}
	}
}

/// `POST …/enrollment/totp` (FR-041): the secret is shown once.
pub(super) async fn begin_totp(
	State(state): State<AuthnHttpState>,
	Path(id): Path<String>,
	parts: Parts,
	body: Result<Bytes, BytesRejection>,
) -> Response {
	let (visit, _, ctx) = match step_submitted(&state, &id, &parts, body) {
		Ok(found) => found,
		Err(response) => return *response,
	};
	match state.second_factor.begin_totp(&ctx).await {
		Ok(secret) => pages::enrollment(
			&visit.forms(),
			StatusCode::OK,
			Enrollment::Totp(&secret),
			Problem::default(),
		),
		Err(error) => enrollment_failure(&visit, error, Enrollment::Choice, SecondFactorKind::Totp),
	}
}

/// `POST …/enrollment/email-code` (FR-043).
pub(super) async fn send_enrollment_code(
	State(state): State<AuthnHttpState>,
	Path(id): Path<String>,
	parts: Parts,
	body: Result<Bytes, BytesRejection>,
) -> Response {
	let (visit, _, ctx) = match step_submitted(&state, &id, &parts, body) {
		Ok(found) => found,
		Err(response) => return *response,
	};
	match state
		.second_factor
		.send_code(&ctx, PendingStep::Enrollment)
		.await
	{
		Ok(_) => pages::enrollment(
			&visit.forms(),
			StatusCode::OK,
			Enrollment::EmailCode,
			Problem::default(),
		),
		Err(error) => {
			// A code sent before may still be valid when the limit is reached.
			let view = if matches!(error, StepError::SendLimited { .. }) {
				Enrollment::EmailCode
			} else {
				Enrollment::Choice
			};
			enrollment_failure(&visit, error, view, SecondFactorKind::EmailCode)
		}
	}
}

/// `POST …/enrollment` (FR-042 to FR-045).
pub(super) async fn confirm_enrollment(
	State(state): State<AuthnHttpState>,
	Path(id): Path<String>,
	parts: Parts,
	body: Result<Bytes, BytesRejection>,
) -> Response {
	let (visit, fields, ctx) = match step_submitted(&state, &id, &parts, body) {
		Ok(found) => found,
		Err(response) => return *response,
	};
	let (kind, factor) = match fields.get("factor") {
		"totp" => (FactorKind::Totp, SecondFactorKind::Totp),
		"email" => (FactorKind::Email, SecondFactorKind::EmailCode),
		_ => return pages::error_page(StatusCode::BAD_REQUEST),
	};
	let code = SecretText::new(fields.get("code").trim());
	match state
		.second_factor
		.confirm_enrollment(&ctx, kind, &code)
		.await
	{
		Ok(enrolled) => with_cookies(
			pages::backup_codes(
				&enrolled.backup_codes,
				&state.flow.return_location(&visit.id),
			),
			completed_cookies(&enrolled.completed),
		),
		Err(error) => {
			let view = match kind {
				FactorKind::Totp if error != StepError::EnrollmentNotStarted => {
					Enrollment::TotpCode
				}
				FactorKind::Email => Enrollment::EmailCode,
				FactorKind::Totp => Enrollment::Choice,
			};
			enrollment_failure(&visit, error, view, factor)
		}
	}
}
