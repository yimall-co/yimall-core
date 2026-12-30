//! The screens (section 9 of the SPEC). Pure: they receive what to show and
//! build the response. Texts in Spanish (NFR-009); markup with labels,
//! headings and errors tied to their field (NFR-008).

use axum::http::{HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};

use super::markup::Html;
use super::qr;
use crate::authentication::application::ports::{FactorKind, TotpEnrollment};
use crate::authentication::application::{
	AccountOption, FactorOptions, OpenSession, SecondFactorKind,
};
use crate::authentication::domain::{BLOCK_SECS, CsrfToken, SecretText};

/// Stricter than the common policy, never laxer (FR-034, BR-036): no script at
/// all, styles only from the own file, forms only to the own origin. The
/// common layer adds `frame-ancestors 'none'`.
const CONTENT_SECURITY_POLICY: &str =
	"default-src 'none'; style-src 'self'; form-action 'self'; base-uri 'none'";

/// Official horizontal logo (`docs/brand/logo-versions`), cropped to the
/// artwork. Inline because the policy above allows no images.
const LOGO: &str = include_str!("logo.svg");

/// What the forms of a screen need: where they post and the CSRF token.
pub(super) struct Forms<'a> {
	/// `/signin/requests/{id}`, or `/signin/logout`.
	pub base: &'a str,
	/// Path of the flow between `base` and the action: `""` for the sign-in,
	/// `"/recovery"` for the password recovery. Cancel is not under it.
	pub step: &'static str,
	pub csrf: &'a CsrfToken,
}

impl Forms<'_> {
	/// A form that posts to `base` + `step` + `action` with the CSRF field.
	pub(super) fn form(&self, action: &'static str, content: Html) -> Html {
		self.post_to(self.step, action, content)
	}

	fn post_to(&self, step: &'static str, action: &'static str, content: Html) -> Html {
		Html::fill(
			"<form method=\"post\" action=\"{}{}{}\">\
			 <input type=\"hidden\" name=\"csrf_token\" value=\"{}\">{}</form>",
			&[
				&self.base,
				&Html::of(step),
				&Html::of(action),
				&self.csrf.expose(),
				&content,
			],
		)
	}

	/// FR-004: every screen of the flow offers to cancel.
	pub(super) fn cancel(&self) -> Html {
		self.post_to(
			"",
			"/cancel",
			Html::of("<button type=\"submit\" class=\"secondary\">Cancelar</button>"),
		)
	}
}

/// A whole page. `title` is shown as the only `h1`.
pub(super) fn page(status: StatusCode, title: &'static str, content: Html) -> Response {
	document(status, title, Html::default(), content)
}

fn document(status: StatusCode, title: &'static str, head: Html, content: Html) -> Response {
	let document = Html::fill(
		"<!doctype html>\n<html lang=\"es\"><head><meta charset=\"utf-8\">\
		 <meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\
		 <title>{} · Yimall</title>\
		 <link rel=\"stylesheet\" href=\"/signin/style.css\">{}</head>\
		 <body><header class=\"brand\">{}</header><main><h1>{}</h1>{}</main></body></html>",
		&[
			&Html::of(title),
			&head,
			&Html::of(LOGO),
			&Html::of(title),
			&content,
		],
	);
	let mut response = (status, document.into_string()).into_response();
	let headers = response.headers_mut();
	headers.insert(
		header::CONTENT_TYPE,
		HeaderValue::from_static("text/html; charset=utf-8"),
	);
	headers.insert(
		header::CONTENT_SECURITY_POLICY,
		HeaderValue::from_static(CONTENT_SECURITY_POLICY),
	);
	response
}

fn retry_after(mut response: Response, secs: u64) -> Response {
	response
		.headers_mut()
		.insert(header::RETRY_AFTER, HeaderValue::from(secs));
	response
}

/// «2 minutos y 5 segundos».
fn duration(secs: u64) -> String {
	let unit = |value: u64, name: &str| {
		let plural = if value == 1 { "" } else { "s" };
		format!("{value} {name}{plural}")
	};
	match (secs / 60, secs % 60) {
		(0, rest) => unit(rest, "segundo"),
		(minutes, 0) => unit(minutes, "minuto"),
		(minutes, rest) => format!("{} y {}", unit(minutes, "minuto"), unit(rest, "segundo")),
	}
}

/// The message of an error, announced and referable by `aria-describedby`.
pub(super) fn alert(id: &'static str, message: &str) -> Html {
	Html::fill(
		"<p class=\"error\" role=\"alert\" id=\"{}\">{}</p>",
		&[&Html::of(id), &message],
	)
}

pub(super) fn invalid_attributes(invalid: bool) -> Html {
	Html::of(if invalid {
		" aria-invalid=\"true\" aria-describedby=\"error\""
	} else {
		""
	})
}

/// The email of a session, or a neutral name when it is unknown.
pub(super) fn account_name(session: &OpenSession) -> &str {
	session
		.email
		.as_ref()
		.map_or("Otra cuenta", |email| email.as_str())
}

/// FR-050: the radios to choose which session to close; nothing if empty.
pub(super) fn session_choices(sessions: &[OpenSession]) -> Html {
	if sessions.is_empty() {
		return Html::default();
	}
	let choices = Html::join(sessions.iter().map(|session| {
		Html::fill(
			"<label class=\"choice\"><input type=\"radio\" name=\"close_session\" \
			 value=\"{}\" required> {}</label>",
			&[&session.sid.as_str(), &account_name(session)],
		)
	}));
	Html::fill(
		"<fieldset><legend>Elige la sesión que quieres cerrar</legend>{}</fieldset>",
		&[&choices],
	)
}

// --- login and account selection ---

#[derive(Default)]
pub(super) struct LoginView<'a> {
	/// The hint or what the user typed. The password is never sent back.
	pub identifier: &'a str,
	pub remember: bool,
	pub error: Option<&'static str>,
	/// FR-050: the browser holds 5 sessions; one must be closed.
	pub sessions: &'a [OpenSession],
}

/// FR-022. The link «crear cuenta» is left out while there is no registration
/// screen for it to open.
pub(super) fn login(forms: &Forms<'_>, status: StatusCode, view: LoginView<'_>) -> Response {
	let error = view
		.error
		.map(|message| alert("error", message))
		.unwrap_or_default();
	let sessions = session_choices(view.sessions);
	let invalid = invalid_attributes(view.error.is_some() && view.sessions.is_empty());
	let fields = Html::fill(
		"<label for=\"identifier\">Correo electrónico</label>\
		 <input type=\"email\" id=\"identifier\" name=\"identifier\" value=\"{}\" \
		 autocomplete=\"username\"{}>\
		 <label for=\"password\">Contraseña</label>\
		 <input type=\"password\" id=\"password\" name=\"password\" \
		 autocomplete=\"current-password\"{}>\
		 <label class=\"choice\"><input type=\"checkbox\" name=\"remember\" value=\"on\"{}> \
		 Recordarme</label>{}<button type=\"submit\">Iniciar sesión</button>",
		&[
			&view.identifier,
			&invalid,
			&invalid,
			&Html::of(if view.remember { " checked" } else { "" }),
			&sessions,
		],
	);
	page(
		status,
		"Iniciar sesión",
		Html::join([
			error,
			forms.form("/login", fields),
			Html::fill(
				"<p><a href=\"{}/recovery\">¿Olvidaste tu contraseña?</a></p>",
				&[&forms.base],
			),
			forms.cancel(),
		]),
	)
}

/// FR-010, FR-011, FR-013.
pub(super) fn select_account(forms: &Forms<'_>, accounts: &[AccountOption]) -> Response {
	let buttons = Html::join(accounts.iter().map(|account| {
		Html::fill(
			"<li><button type=\"submit\" class=\"secondary\" name=\"sub\" value=\"{}\">{}\
			 </button></li>",
			&[&account.sub.as_str(), &account.email.as_str()],
		)
	}));
	let content = Html::fill(
		"<ul>{}</ul><button type=\"submit\" name=\"other\" value=\"true\">Usar otra cuenta\
		 </button>",
		&[&buttons],
	);
	page(
		StatusCode::OK,
		"Elige una cuenta",
		Html::join([forms.form("/account", content), forms.cancel()]),
	)
}

// --- second factor ---

/// What went wrong on a code screen: the message and, for a refused code, the
/// field it belongs to.
#[derive(Default)]
pub(super) struct Problem {
	pub message: Option<String>,
	pub invalid: Option<SecondFactorKind>,
}

impl Problem {
	fn html(&self) -> Html {
		self.message
			.as_deref()
			.map(|message| alert("error", message))
			.unwrap_or_default()
	}
}

/// A code form: hidden `factor`, the labelled field and its button.
fn code_form(
	forms: &Forms<'_>,
	action: &'static str,
	factor: &'static str,
	label: &'static str,
	numeric: bool,
	invalid: bool,
) -> Html {
	let content = Html::fill(
		"<input type=\"hidden\" name=\"factor\" value=\"{}\">\
		 <label for=\"code-{}\">{}</label>\
		 <input type=\"text\" id=\"code-{}\" name=\"code\" autocomplete=\"{}\" \
		 spellcheck=\"false\"{}{} required>\
		 <button type=\"submit\">Verificar</button>",
		&[
			&Html::of(factor),
			&Html::of(factor),
			&Html::of(label),
			&Html::of(factor),
			&Html::of(if numeric { "one-time-code" } else { "off" }),
			&Html::of(if numeric {
				" inputmode=\"numeric\""
			} else {
				""
			}),
			&invalid_attributes(invalid),
		],
	);
	forms.form(action, content)
}

fn send_button(forms: &Forms<'_>, action: &'static str, label: &'static str) -> Html {
	forms.form(
		action,
		Html::fill(
			"<button type=\"submit\" class=\"secondary\">{}</button>",
			&[&Html::of(label)],
		),
	)
}

/// FR-029: only the enrolled factors, and the backup code.
pub(super) fn second_factor(
	forms: &Forms<'_>,
	status: StatusCode,
	options: &FactorOptions,
	problem: Problem,
) -> Response {
	let mut sections = vec![problem.html()];
	for factor in &options.factors {
		match factor {
			FactorKind::Totp => sections.extend([
				Html::of("<h2>App autenticadora</h2>"),
				code_form(
					forms,
					"/second-factor",
					"totp",
					"Código de la app",
					true,
					problem.invalid == Some(SecondFactorKind::Totp),
				),
			]),
			FactorKind::Email => sections.extend([
				Html::of("<h2>Código por correo</h2>"),
				send_button(
					forms,
					"/second-factor/email-code",
					"Enviar código por correo",
				),
				code_form(
					forms,
					"/second-factor",
					"email",
					"Código recibido por correo",
					true,
					problem.invalid == Some(SecondFactorKind::EmailCode),
				),
			]),
		}
	}
	if options.backup_code {
		sections.extend([
			Html::of("<h2>Código de respaldo</h2>"),
			code_form(
				forms,
				"/second-factor",
				"backup_code",
				"Código de respaldo",
				false,
				problem.invalid == Some(SecondFactorKind::BackupCode),
			),
		]);
	}
	sections.push(forms.cancel());
	page(status, "Verifica tu identidad", Html::join(sections))
}

// --- enrollment ---

/// What the enrollment screen shows besides the two choices (FR-040).
pub(super) enum Enrollment<'a> {
	/// Only the choice.
	Choice,
	/// FR-041: the secret just generated, shown once.
	Totp(&'a TotpEnrollment),
	/// The confirmation of a TOTP whose secret is not shown again.
	TotpCode,
	/// FR-043: the confirmation of the email code.
	EmailCode,
}

pub(super) fn enrollment(
	forms: &Forms<'_>,
	status: StatusCode,
	view: Enrollment<'_>,
	problem: Problem,
) -> Response {
	let code = |factor: &'static str, label: &'static str, kind: SecondFactorKind| {
		code_form(
			forms,
			"/enrollment",
			factor,
			label,
			true,
			problem.invalid == Some(kind),
		)
	};
	let totp_code = || code("totp", "Código de la app", SecondFactorKind::Totp);
	let current = match view {
		Enrollment::Choice => Html::of("<p>Para continuar, añade un segundo factor.</p>"),
		Enrollment::Totp(secret) => Html::join([
			Html::of(
				"<h2>Configura tu app autenticadora</h2>\
				 <p>Escanea el código QR o escribe la clave en la app.</p>",
			),
			qr::svg(secret.provisioning_uri.expose()).unwrap_or_default(),
			Html::fill(
				"<p>Clave en texto: <code class=\"key\">{}</code></p>",
				&[&secret.secret.expose()],
			),
			totp_code(),
		]),
		Enrollment::TotpCode => Html::join([
			Html::of(
				"<h2>Confirma tu app autenticadora</h2>\
				 <p>Usa la clave que ya añadiste o genera una nueva.</p>",
			),
			totp_code(),
		]),
		Enrollment::EmailCode => Html::join([
			Html::of("<h2>Confirma tu correo</h2><p>Escribe el código que te enviamos.</p>"),
			code(
				"email",
				"Código recibido por correo",
				SecondFactorKind::EmailCode,
			),
		]),
	};
	page(
		status,
		"Protege tu cuenta",
		Html::join([
			problem.html(),
			current,
			Html::of("<h2>Elige un método</h2>"),
			send_button(forms, "/enrollment/totp", "Usar una app autenticadora"),
			send_button(
				forms,
				"/enrollment/email-code",
				"Recibir un código por correo",
			),
			forms.cancel(),
		]),
	)
}

/// FR-044: the backup codes, shown once. The user is already authenticated.
/// No automatic refresh here: the user needs time to keep them.
pub(super) fn backup_codes(codes: &[SecretText], location: &str) -> Response {
	let items = Html::join(
		codes
			.iter()
			.map(|code| Html::fill("<li>{}</li>", &[&code.expose()])),
	);
	page(
		StatusCode::OK,
		"Guarda tus códigos de respaldo",
		Html::fill(
			"<p>Cada código sirve una sola vez si pierdes tu segundo factor. \
			 <strong>No volverán a mostrarse.</strong></p><ul class=\"codes\">{}</ul>\
			 <p>Cuando los hayas guardado, vuelve a la aplicación.</p>{}",
			&[&items, &continue_to(location)],
		),
	)
}

// --- ends and failures ---

// The way back to `authorization` after a form post is a `meta` refresh and a
// link, never an HTTP redirect: browsers apply `form-action 'self'` to the
// whole redirect chain of a form, and that chain ends at the client's origin.

/// The link of the hand-over.
fn continue_to(location: &str) -> Html {
	Html::fill("<p><a href=\"{}\">Continuar</a></p>", &[&location])
}

/// A page that sends the browser back on its own, without JavaScript.
pub(super) fn returning(title: &'static str, message: Html, location: &str) -> Response {
	let refresh = Html::fill(
		"<meta http-equiv=\"refresh\" content=\"0; url={}\">",
		&[&location],
	);
	document(
		StatusCode::OK,
		title,
		refresh,
		Html::join([message, continue_to(location)]),
	)
}

/// The outcome was registered for `authorization`.
pub(super) fn handed_over(location: &str) -> Response {
	returning(
		"Vuelve a la aplicación",
		Html::of("<p>Ya puedes continuar en la aplicación desde la que llegaste.</p>"),
		location,
	)
}

pub(super) fn signed_in(location: &str) -> Response {
	returning(
		"Has iniciado sesión",
		Html::of("<p>Vuelve a la aplicación desde la que llegaste.</p>"),
		location,
	)
}

pub(super) fn cancelled(location: &str) -> Response {
	returning(
		"Inicio de sesión cancelado",
		Html::of("<p>Vuelve a la aplicación desde la que llegaste.</p>"),
		location,
	)
}

/// `prompt=create`: there is no registration screen yet.
pub(super) fn self_registration(forms: &Forms<'_>) -> Response {
	page(
		StatusCode::OK,
		"Crear cuenta",
		Html::join([
			Html::of("<p>El registro de cuentas todavía no está disponible aquí.</p>"),
			forms.cancel(),
		]),
	)
}

/// FR-071: the pair (identifier, IP) is blocked. `Retry-After` is always 300
/// (BR-011); the screen shows the time left.
pub(super) fn locked_out(forms: &Forms<'_>, remaining_secs: u64) -> Response {
	let content = Html::fill(
		"<p>Demasiados intentos fallidos. Podrás intentarlo de nuevo en {}.</p>{}",
		&[&duration(remaining_secs), &forms.cancel()],
	);
	retry_after(
		page(
			StatusCode::TOO_MANY_REQUESTS,
			"Acceso bloqueado temporalmente",
			content,
		),
		BLOCK_SECS.unsigned_abs(),
	)
}

/// FR-107: the IP is blocked; the request was not processed.
pub(super) fn ip_blocked(remaining_secs: Option<u64>) -> Response {
	let when = remaining_secs.map_or_else(|| "unos minutos".to_owned(), duration);
	let response = page(
		StatusCode::TOO_MANY_REQUESTS,
		"Acceso bloqueado temporalmente",
		Html::fill(
			"<p>Demasiados intentos fallidos. Podrás intentarlo de nuevo en {}.</p>",
			&[&when],
		),
	);
	match remaining_secs {
		Some(secs) => retry_after(response, secs),
		None => response,
	}
}

/// A message for a step that cannot go on, with a way to start again when the
/// request is known.
pub(super) fn stopped(status: StatusCode, message: &'static str, base: Option<&str>) -> Response {
	let again = base
		.map(|base| Html::fill("<p><a href=\"{}\">Volver a empezar</a></p>", &[&base]))
		.unwrap_or_default();
	page(
		status,
		"No podemos continuar",
		Html::join([alert("error", message), again]),
	)
}

/// The error page (FR-002, FR-089, FR-090): a generic message and a
/// correlation identifier, also written to the log with the status.
pub(super) fn error_page(status: StatusCode) -> Response {
	let mut bytes = [0_u8; 8];
	let correlation = match getrandom::fill(&mut bytes) {
		Ok(()) => bytes.iter().map(|byte| format!("{byte:02x}")).collect(),
		Err(_) => "no disponible".to_owned(),
	};
	eprintln!(
		"identity-provider: authentication: página de error {} ({correlation})",
		status.as_u16()
	);
	page(
		status,
		"Algo salió mal",
		Html::fill(
			"<p>No podemos completar la solicitud. Vuelve a la aplicación e inténtalo de \
			 nuevo.</p><p>Identificador: <code>{}</code></p>",
			&[&correlation],
		),
	)
}

/// «Espera» message of FR-032.
pub(super) fn send_limited_message(retry_after_secs: u64) -> String {
	format!(
		"Ya enviamos 3 códigos. Podrás pedir otro en {}.",
		duration(retry_after_secs)
	)
}

/// Adds `Retry-After` to a screen (FR-032).
pub(super) fn with_retry_after(response: Response, secs: u64) -> Response {
	retry_after(response, secs)
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn durations_read_in_spanish() {
		for (secs, text) in [
			(1, "1 segundo"),
			(45, "45 segundos"),
			(60, "1 minuto"),
			(125, "2 minutos y 5 segundos"),
			(300, "5 minutos"),
		] {
			assert_eq!(duration(secs), text);
		}
	}
}
