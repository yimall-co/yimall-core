//! Screens of the logout (US-007): confirm, choose the session, rejected and
//! done. The same use case as the JSON routes. No IP block here: it covers the
//! sign-in endpoints only (FR-107).
//!
//! How `authorization` hands the browser over is not defined by the SPEC: the
//! entry takes the same optional hints as `POST /authn/logout/resolve`, as
//! query parameters. They only narrow what is shown; a session is proved by its
//! cookie and closed only by a confirmed post (BR-015).

use axum::body::Bytes;
use axum::extract::State;
use axum::extract::rejection::BytesRejection;
use axum::http::StatusCode;
use axum::http::request::Parts;
use axum::response::Response;
use url::form_urlencoded;

use super::super::cookies::{clear_session_cookie, session_cookies};
use super::super::login::{request_context, with_cookies};
use super::super::state::AuthnHttpState;
use super::handlers::{checked_form, token_of};
use super::markup::Html;
use super::pages::{self, Forms, account_name, page};
use crate::authentication::application::{LogoutError, LogoutHints, LogoutStep, OpenSession};
use crate::authentication::domain::{CsrfToken, SessionId, Subject};

const LOGOUT_PATH: &str = "/signin/logout";

/// The hints of the query; `None` if one is malformed or repeated.
fn hints(query: &str) -> Option<LogoutHints> {
	let mut hints = LogoutHints::default();
	for (name, value) in form_urlencoded::parse(query.as_bytes()) {
		let repeated = match name.as_ref() {
			"sid" => hints
				.sid
				.replace(SessionId::restore(&value).ok()?)
				.is_some(),
			"sub" => hints.sub.replace(Subject::restore(&value).ok()?).is_some(),
			"logout_hint" => hints.logout_hint.replace(value.into_owned()).is_some(),
			_ => false,
		};
		if repeated {
			return None;
		}
	}
	Some(hints)
}

fn forms(csrf: &CsrfToken) -> Forms<'_> {
	Forms {
		base: LOGOUT_PATH,
		step: "",
		csrf,
	}
}

fn reject_form(csrf: &CsrfToken) -> Html {
	forms(csrf).form(
		"/reject",
		Html::of("<button type=\"submit\" class=\"secondary\">No cerrar sesión</button>"),
	)
}

/// FR-054: «¿Cerrar sesión?» for one session.
fn confirm_screen(csrf: &CsrfToken, session: &OpenSession) -> Response {
	let fields = Html::fill(
		"<input type=\"hidden\" name=\"sid\" value=\"{}\">\
		 <button type=\"submit\">Cerrar sesión</button>",
		&[&session.sid.as_str()],
	);
	page(
		StatusCode::OK,
		"¿Cerrar sesión?",
		Html::join([
			Html::fill("<p>Cuenta: {}</p>", &[&account_name(session)]),
			forms(csrf).form("/confirm", fields),
			reject_form(csrf),
		]),
	)
}

/// FR-055: the user chooses which session to close.
fn select_screen(csrf: &CsrfToken, sessions: &[OpenSession]) -> Response {
	let choices = Html::join(sessions.iter().map(|session| {
		Html::fill(
			"<label class=\"choice\"><input type=\"radio\" name=\"sid\" value=\"{}\" \
			 required> {}</label>",
			&[&session.sid.as_str(), &account_name(session)],
		)
	}));
	let fields = Html::fill(
		"<fieldset><legend>Elige la sesión que quieres cerrar</legend>{}</fieldset>\
		 <button type=\"submit\">Cerrar sesión</button>",
		&[&choices],
	);
	page(
		StatusCode::OK,
		"¿Cerrar sesión?",
		Html::join([forms(csrf).form("/confirm", fields), reject_form(csrf)]),
	)
}

/// `GET /signin/logout` (FR-054, FR-055). Writes nothing.
pub(super) async fn entry(State(state): State<AuthnHttpState>, parts: Parts) -> Response {
	let Some(hints) = hints(parts.uri.query().unwrap_or_default()) else {
		return pages::error_page(StatusCode::BAD_REQUEST);
	};
	let (token, token_cookie) = match token_of(&parts.headers) {
		Ok(found) => found,
		Err(response) => return *response,
	};
	let response = match state
		.flow
		.prepare_logout(&session_cookies(&parts.headers), &hints)
		.await
	{
		Ok(LogoutStep::Confirm(session)) => confirm_screen(&token, &session),
		Ok(LogoutStep::Select(sessions)) => select_screen(&token, &sessions),
		Ok(LogoutStep::NothingToClose) => page(
			StatusCode::OK,
			"No hay ninguna sesión abierta",
			Html::of("<p>Vuelve a la aplicación desde la que llegaste.</p>"),
		),
		Err(_) => pages::error_page(StatusCode::SERVICE_UNAVAILABLE),
	};
	with_cookies(response, token_cookie)
}

/// `POST /signin/logout/confirm` (FR-056): closes only that session.
pub(super) async fn confirm(
	State(state): State<AuthnHttpState>,
	parts: Parts,
	body: Result<Bytes, BytesRejection>,
) -> Response {
	let (_, fields) = match checked_form(&state, LOGOUT_PATH, &parts, body) {
		Ok(found) => found,
		Err(response) => return *response,
	};
	let Ok(sid) = SessionId::restore(fields.get("sid")) else {
		return pages::error_page(StatusCode::BAD_REQUEST);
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
		Ok(done) => with_cookies(
			page(
				StatusCode::OK,
				"Sesión cerrada",
				Html::of("<p>Vuelve a la aplicación desde la que llegaste.</p>"),
			),
			[clear_session_cookie(done.slot)],
		),
		Err(LogoutError::NotASession) => pages::stopped(
			StatusCode::BAD_REQUEST,
			"Esa sesión ya no está abierta en este navegador.",
			Some(LOGOUT_PATH),
		),
		Err(LogoutError::Unavailable) => pages::error_page(StatusCode::SERVICE_UNAVAILABLE),
	}
}

/// `POST /signin/logout/reject` (FR-057): nothing is closed. How the result
/// `cierre_rechazado` reaches `authorization` is not defined by the SPEC.
pub(super) async fn reject(
	State(state): State<AuthnHttpState>,
	parts: Parts,
	body: Result<Bytes, BytesRejection>,
) -> Response {
	if let Err(response) = checked_form(&state, LOGOUT_PATH, &parts, body) {
		return *response;
	}
	page(
		StatusCode::OK,
		"Tu sesión sigue abierta",
		Html::of("<p>Vuelve a la aplicación desde la que llegaste.</p>"),
	)
}
