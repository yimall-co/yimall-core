//! Screens of the logout (US-007): confirm, choose the session, rejected and
//! done. The same use case as the JSON routes. No IP block here: it covers the
//! sign-in endpoints only (FR-107).
//!
//! `authorization` hands the browser over with `?request={id}`: the hints are
//! read from it, and once the logout proceeds the browser goes back to it. A
//! rejected logout stays here (decision D-07). Without `request` the entry takes
//! the same optional hints as `POST /authn/logout/resolve`, as query
//! parameters. They only narrow what is shown; a session is proved by its
//! cookie and closed only by a confirmed post (BR-015).

use axum::body::Bytes;
use axum::extract::State;
use axum::extract::rejection::BytesRejection;
use axum::http::request::Parts;
use axum::http::{HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use url::form_urlencoded;

use super::super::cookies::{clear_session_cookie, session_cookies};
use super::super::login::{request_context, with_cookies};
use super::super::state::AuthnHttpState;
use super::handlers::{checked_form, parse_id, token_of};
use super::markup::Html;
use super::pages::{self, Forms, account_name, page};
use crate::authentication::application::ports::PendingRequestId;
use crate::authentication::application::{
	LogoutError, LogoutHints, LogoutStep, OpenSession, RequestError,
};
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

/// The field that carries the logout of `authorization` to the confirmation.
fn requested(request: Option<&PendingRequestId>) -> Html {
	request
		.map(|id| {
			Html::fill(
				"<input type=\"hidden\" name=\"request\" value=\"{}\">",
				&[&id.as_str()],
			)
		})
		.unwrap_or_default()
}

/// FR-054: «¿Cerrar sesión?» for one session.
fn confirm_screen(
	csrf: &CsrfToken,
	session: &OpenSession,
	request: Option<&PendingRequestId>,
) -> Response {
	let fields = Html::join([
		Html::fill(
			"<input type=\"hidden\" name=\"sid\" value=\"{}\">",
			&[&session.sid.as_str()],
		),
		requested(request),
		Html::of("<button type=\"submit\">Cerrar sesión</button>"),
	]);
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
fn select_screen(
	csrf: &CsrfToken,
	sessions: &[OpenSession],
	request: Option<&PendingRequestId>,
) -> Response {
	let choices = Html::join(sessions.iter().map(|session| {
		Html::fill(
			"<label class=\"choice\"><input type=\"radio\" name=\"sid\" value=\"{}\" \
			 required> {}</label>",
			&[&session.sid.as_str(), &account_name(session)],
		)
	}));
	let fields = Html::join([
		Html::fill(
			"<fieldset><legend>Elige la sesión que quieres cerrar</legend>{}</fieldset>",
			&[&choices],
		),
		requested(request),
		Html::of("<button type=\"submit\">Cerrar sesión</button>"),
	]);
	page(
		StatusCode::OK,
		"¿Cerrar sesión?",
		Html::join([forms(csrf).form("/confirm", fields), reject_form(csrf)]),
	)
}

/// The `request` of the query; an error if it is malformed or repeated.
fn request_of(query: &str) -> Result<Option<PendingRequestId>, Box<Response>> {
	let mut found = form_urlencoded::parse(query.as_bytes()).filter(|(name, _)| name == "request");
	match (found.next(), found.next()) {
		(None, _) => Ok(None),
		(Some((_, raw)), None) => parse_id(&raw).map(Some),
		_ => Err(Box::new(pages::error_page(StatusCode::BAD_REQUEST))),
	}
}

/// The answer when `authorization` does not have, or cannot read, a logout.
fn unreadable_request(error: RequestError) -> Response {
	pages::error_page(match error {
		RequestError::NotFound => StatusCode::NOT_FOUND,
		RequestError::Unavailable => StatusCode::SERVICE_UNAVAILABLE,
	})
}

fn nothing_to_close() -> Response {
	page(
		StatusCode::OK,
		"No hay ninguna sesión abierta",
		Html::of("<p>Vuelve a la aplicación desde la que llegaste.</p>"),
	)
}

/// With nothing to close the logout has proceeded: straight back.
async fn go_back(state: &AuthnHttpState, request: Option<&PendingRequestId>) -> Response {
	let Some(id) = request else {
		return nothing_to_close();
	};
	match state.flow.finish_requested_logout(id).await {
		Ok(location) => match HeaderValue::from_str(&location) {
			Ok(location) => (StatusCode::SEE_OTHER, [(header::LOCATION, location)]).into_response(),
			Err(_) => pages::error_page(StatusCode::SERVICE_UNAVAILABLE),
		},
		Err(error) => unreadable_request(error),
	}
}

/// `GET /signin/logout` (FR-054, FR-055). It closes nothing.
pub(super) async fn entry(State(state): State<AuthnHttpState>, parts: Parts) -> Response {
	let query = parts.uri.query().unwrap_or_default();
	let request = match request_of(query) {
		Ok(request) => request,
		Err(response) => return *response,
	};
	let hints = match &request {
		Some(id) => match state.flow.requested_logout(id).await {
			Ok(hints) => hints,
			Err(error) => return unreadable_request(error),
		},
		None => match hints(query) {
			Some(hints) => hints,
			None => return pages::error_page(StatusCode::BAD_REQUEST),
		},
	};
	let (token, token_cookie) = match token_of(&parts.headers) {
		Ok(found) => found,
		Err(response) => return *response,
	};
	let request = request.as_ref();
	let response = match state
		.flow
		.prepare_logout(&session_cookies(&parts.headers), &hints)
		.await
	{
		Ok(LogoutStep::Confirm(session)) => confirm_screen(&token, &session, request),
		Ok(LogoutStep::Select(sessions)) => select_screen(&token, &sessions, request),
		Ok(LogoutStep::NothingToClose) => go_back(&state, request).await,
		Err(_) => pages::error_page(StatusCode::SERVICE_UNAVAILABLE),
	};
	with_cookies(response, token_cookie)
}

/// The signed-out screen: on the way back to `authorization`, if it asked.
async fn signed_out(state: &AuthnHttpState, request: Option<&PendingRequestId>) -> Response {
	const TITLE: &str = "Sesión cerrada";
	let message = || Html::of("<p>Vuelve a la aplicación desde la que llegaste.</p>");
	let location = match request {
		Some(id) => state.flow.finish_requested_logout(id).await.ok(),
		None => None,
	};
	// The session is closed whatever `authorization` answers.
	match location {
		Some(location) => pages::returning(TITLE, message(), &location),
		None => page(StatusCode::OK, TITLE, message()),
	}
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
	let request = PendingRequestId::parse(fields.get("request"));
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
			signed_out(&state, request.as_ref()).await,
			[clear_session_cookie(done.slot)],
		),
		Err(LogoutError::NotASession) => {
			// The identifier only holds URL-safe characters.
			let again = request.map_or_else(
				|| LOGOUT_PATH.to_owned(),
				|id| format!("{LOGOUT_PATH}?request={}", id.as_str()),
			);
			pages::stopped(
				StatusCode::BAD_REQUEST,
				"Esa sesión ya no está abierta en este navegador.",
				Some(&again),
			)
		}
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
