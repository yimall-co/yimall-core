//! El HTML de «Mi cuenta» (sección 9 de la SPEC): en español, semántico, sin
//! JavaScript ni estilos en línea (NFR-009, NFR-010, NFR-012). Puro: recibe qué
//! mostrar y arma la respuesta.

use axum::http::{HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};

use super::STYLESHEET_PATH;
use super::markup::Html;
use crate::identity_and_accounts::application::instant::format_long_date;
use crate::identity_and_accounts::application::ports::ConnectedApplication;
use crate::identity_and_accounts::application::{OwnAccount, ProfileEdit};
use crate::identity_and_accounts::domain::{
	FieldRule, PasswordRejection, PasswordRule, ProfileField, ProfileValidationError,
};
use crate::shared_kernel::Timestamp;

const CONTENT_SECURITY_POLICY: &str =
	"default-src 'none'; style-src 'self'; form-action 'self'; base-uri 'none'";
/// Logotipo horizontal oficial (`docs/brand/logo-versions`).
const LOGO: &str = include_str!("logo.svg");

fn document(status: StatusCode, title: &'static str, content: Html) -> Response {
	let page = Html::fill(
		"<!doctype html>\n<html lang=\"es\"><head><meta charset=\"utf-8\">\
		 <meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\
		 <title>{} · Yimall</title><link rel=\"stylesheet\" href=\"{}\"></head>\
		 <body><header class=\"brand\">{}</header><main><h1>{}</h1>{}</main></body></html>",
		&[&title, &STYLESHEET_PATH, &Html::of(LOGO), &title, &content],
	);
	let mut response = (status, page.into_string()).into_response();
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

/// Un formulario con su campo CSRF.
fn form(action: &str, csrf: &str, content: Html) -> Html {
	Html::fill(
		"<form method=\"post\" action=\"{}\"><input type=\"hidden\" name=\"csrf_token\" \
		 value=\"{}\">{}</form>",
		&[&action, &csrf, &content],
	)
}

fn button(label: &'static str) -> Html {
	Html::fill("<button type=\"submit\">{}</button>", &[&label])
}

fn back() -> Html {
	Html::of("<p><a href=\"/account\">Volver a Mi cuenta</a></p>")
}

fn alert(text: &str) -> Html {
	Html::fill("<p class=\"error\" role=\"alert\">{}</p>", &[&text])
}

/// Un campo con su etiqueta y, si lo hay, su error enlazado.
struct Field<'a> {
	name: &'static str,
	label: &'static str,
	kind: &'static str,
	value: &'a str,
	autocomplete: &'static str,
	required: bool,
	error: Option<String>,
}

impl Field<'_> {
	fn html(&self) -> Html {
		let (attributes, message) = match &self.error {
			Some(error) => (
				Html::fill(
					" aria-invalid=\"true\" aria-describedby=\"{}-error\"",
					&[&self.name],
				),
				Html::fill(
					"<p class=\"error\" id=\"{}-error\">{}</p>",
					&[&self.name, error],
				),
			),
			None => (Html::default(), Html::default()),
		};
		Html::fill(
			"<label for=\"{}\">{}</label><input type=\"{}\" id=\"{}\" name=\"{}\" value=\"{}\" \
			 autocomplete=\"{}\"{}{}>{}",
			&[
				&self.name,
				&self.label,
				&self.kind,
				&self.name,
				&self.name,
				&self.value,
				&self.autocomplete,
				&Html::of(if self.required { " required" } else { "" }),
				&attributes,
				&message,
			],
		)
	}
}

fn rule(rule: FieldRule) -> &'static str {
	match rule {
		FieldRule::Required => "Este dato es obligatorio.",
		FieldRule::TooShort => "Es demasiado corto.",
		FieldRule::TooLong => "Es demasiado largo.",
		FieldRule::InvalidFormat => "El formato no es válido.",
		FieldRule::Underage => "Debes tener 18 años cumplidos.",
	}
}

/// Qué falló al guardar el perfil.
#[derive(Default)]
pub struct ProfileProblem {
	pub invalid: Option<ProfileValidationError>,
	pub alias_taken: bool,
}

impl ProfileProblem {
	fn of(&self, field: ProfileField) -> Option<String> {
		if field == ProfileField::Alias && self.alias_taken {
			return Some("Ese alias ya está en uso.".to_owned());
		}
		self.invalid
			.as_ref()?
			.issues()
			.iter()
			.find(|issue| issue.field == field)
			.map(|issue| rule(issue.rule).to_owned())
	}

	fn any(&self) -> bool {
		self.alias_taken || self.invalid.is_some()
	}
}

/// Lo que la pantalla confirma que se hizo.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Done {
	Profile,
	Email,
	Access,
}

impl Done {
	pub fn parse(raw: &str) -> Option<Self> {
		match raw {
			"profile" => Some(Self::Profile),
			"email" => Some(Self::Email),
			"access" => Some(Self::Access),
			_ => None,
		}
	}

	fn text(self) -> &'static str {
		match self {
			Self::Profile => "Guardamos tus datos.",
			Self::Email => "Cambiamos el correo de tu cuenta.",
			Self::Access => "La aplicación ya no tiene acceso a tu cuenta.",
		}
	}
}

/// Las aplicaciones y si hay más de las que se muestran; `None` si no se pueden
/// consultar ahora (FR-135).
pub type Applications = Option<(Vec<ConnectedApplication>, bool)>;

pub struct Home<'a> {
	pub csrf: &'a str,
	pub account: &'a OwnAccount,
	/// Lo que el usuario escribió, si no se pudo guardar.
	pub edited: Option<&'a ProfileEdit>,
	pub problem: &'a ProfileProblem,
	pub applications: &'a Applications,
	pub done: Option<Done>,
}

/// FR-021, FR-022, FR-133, FR-135.
pub fn home(view: &Home<'_>) -> Response {
	let profile = &view.account.profile;
	let saved = ProfileEdit {
		given_name: profile.given_name().as_str().to_owned(),
		family_name: profile.family_name().as_str().to_owned(),
		birth_date: profile.birth_date().date().to_iso(),
		alias: profile
			.alias()
			.map(|alias| alias.as_str().to_owned())
			.unwrap_or_default(),
		phone: profile
			.phone()
			.map(|phone| phone.as_str().to_owned())
			.unwrap_or_default(),
	};
	let shown = view.edited.unwrap_or(&saved);
	let field = |field, name, label, kind, value, autocomplete, required| {
		Field {
			name,
			label,
			kind,
			value,
			autocomplete,
			required,
			error: view.problem.of(field),
		}
		.html()
	};
	let fields = Html::join([
		field(
			ProfileField::GivenName,
			"given_name",
			"Nombre",
			"text",
			&shown.given_name,
			"given-name",
			true,
		),
		field(
			ProfileField::FamilyName,
			"family_name",
			"Apellidos",
			"text",
			&shown.family_name,
			"family-name",
			true,
		),
		field(
			ProfileField::BirthDate,
			"birth_date",
			"Fecha de nacimiento",
			"date",
			&shown.birth_date,
			"bday",
			true,
		),
		field(
			ProfileField::Alias,
			"alias",
			"Alias (opcional)",
			"text",
			&shown.alias,
			"nickname",
			false,
		),
		field(
			ProfileField::Phone,
			"phone",
			"Teléfono con indicativo, por ejemplo +573001234567 (opcional)",
			"tel",
			&shown.phone,
			"tel",
			false,
		),
		button("Guardar cambios"),
	]);
	let status = if view.problem.any() {
		StatusCode::UNPROCESSABLE_ENTITY
	} else {
		StatusCode::OK
	};
	let notice = if view.problem.any() {
		alert("No guardamos los cambios. Revisa los datos marcados.")
	} else {
		view.done.map_or_else(Html::default, |done| {
			Html::fill("<p class=\"done\" role=\"status\">{}</p>", &[&done.text()])
		})
	};
	document(
		status,
		"Mi cuenta",
		Html::join([
			notice,
			Html::fill(
				"<section aria-labelledby=\"profile\"><h2 id=\"profile\">Tus datos</h2>{}</section>",
				&[&form("/account/profile", view.csrf, fields)],
			),
			Html::fill(
				"<section aria-labelledby=\"access\"><h2 id=\"access\">Correo y contraseña</h2>\
				 <p>Entras con <strong>{}</strong>.</p>\
				 <ul><li><a href=\"/account/email\">Cambiar el correo</a></li>\
				 <li><a href=\"/account/password\">Cambiar la contraseña</a></li></ul></section>",
				&[&profile.email().as_str()],
			),
			applications(view.csrf, view.applications),
			Html::of(
				"<section aria-labelledby=\"delete\"><h2 id=\"delete\">Borrar la cuenta</h2>\
				 <p><a href=\"/account/deletion\">Borrar mi cuenta</a></p></section>",
			),
		]),
	)
}

fn applications(csrf: &str, applications: &Applications) -> Html {
	let content = match applications {
		None => Html::of(
			"<p role=\"status\">Ahora no podemos consultar tus aplicaciones. Inténtalo más \
			 tarde.</p>",
		),
		Some((found, _)) if found.is_empty() => {
			Html::of("<p>No has dado acceso a ninguna aplicación.</p>")
		}
		Some((found, more)) => {
			let items = found.iter().map(|application| {
				let name = application
					.name
					.as_deref()
					.filter(|name| !name.trim().is_empty())
					.unwrap_or(&application.client_id);
				let permissions = application
					.permissions
					.iter()
					.map(|permission| Html::fill("<li>{}</li>", &[permission]));
				Html::fill(
					"<li><h3><bdi>{}</bdi></h3><p>Con acceso desde el {}:</p><ul>{}</ul>{}</li>",
					&[
						&name,
						&format_long_date(application.since),
						&Html::join(permissions),
						&form(
							"/account/applications/revoke",
							csrf,
							Html::fill(
								"<input type=\"hidden\" name=\"client_id\" value=\"{}\">\
								 <button type=\"submit\" class=\"secondary\">Retirar el acceso \
								 de <bdi>{}</bdi></button>",
								&[&application.client_id, &name],
							),
						),
					],
				)
			});
			let rest = if *more {
				Html::of("<p>Hay más aplicaciones. Aparecerán al retirar algunas.</p>")
			} else {
				Html::default()
			};
			Html::join([Html::fill("<ul>{}</ul>", &[&Html::join(items)]), rest])
		}
	};
	Html::fill(
		"<section aria-labelledby=\"applications\"><h2 id=\"applications\">Aplicaciones con \
		 acceso</h2>{}</section>",
		&[&content],
	)
}

/// FR-024: pedir el correo nuevo.
pub fn email(csrf: &str, current: &str, typed: &str, error: Option<&str>) -> Response {
	let field = Field {
		name: "email",
		label: "Correo nuevo",
		kind: "email",
		value: typed,
		autocomplete: "email",
		required: true,
		error: error.map(str::to_owned),
	};
	document(
		status_of(error),
		"Cambiar el correo",
		Html::join([
			Html::fill(
				"<p>Tu correo actual es <strong>{}</strong>. Seguirá siendo el de tu cuenta hasta \
				 que confirmes el nuevo con un código.</p>",
				&[&current],
			),
			form(
				"/account/email",
				csrf,
				Html::join([field.html(), button("Enviar código")]),
			),
			back(),
		]),
	)
}

/// FR-025, FR-026: el código. Igual si el correo es de otra cuenta.
pub fn email_code(csrf: &str, pending: &str, error: Option<&str>) -> Response {
	let field = Field {
		name: "code",
		label: "Código de 6 dígitos",
		kind: "text",
		value: "",
		autocomplete: "one-time-code",
		required: true,
		error: error.map(str::to_owned),
	};
	document(
		status_of(error),
		"Confirma tu correo nuevo",
		Html::join([
			Html::fill(
				"<p>Si se puede usar, enviamos un código a <strong>{}</strong>. Caduca en 10 \
				 minutos.</p>",
				&[&pending],
			),
			form(
				"/account/email/code",
				csrf,
				Html::join([field.html(), button("Confirmar correo")]),
			),
			form(
				"/account/email/resend",
				csrf,
				Html::of("<button type=\"submit\" class=\"secondary\">Enviar otro código</button>"),
			),
			Html::of("<p><a href=\"/account/email\">Usar otro correo</a></p>"),
			back(),
		]),
	)
}

fn status_of(error: Option<&str>) -> StatusCode {
	if error.is_some() {
		StatusCode::UNPROCESSABLE_ENTITY
	} else {
		StatusCode::OK
	}
}

/// FR-027, FR-029: con las reglas a la vista.
pub fn password(csrf: &str, rejection: Option<&PasswordRejection>) -> Response {
	let list = |rules: &[PasswordRule]| {
		Html::join(
			rules
				.iter()
				.map(|rule| Html::fill("<li>{}</li>", &[&rule.description()])),
		)
	};
	let problem = rejection.map_or_else(Html::default, |rejection| {
		Html::fill(
			"<div class=\"error\" role=\"alert\" id=\"password-error\"><p>No cambiamos la \
			 contraseña:</p><ul>{}</ul></div>",
			&[&list(rejection.rules())],
		)
	});
	let invalid = Html::of(if rejection.is_some() {
		" aria-invalid=\"true\""
	} else {
		""
	});
	document(
		status_of(rejection.map(|_| "")),
		"Cambiar la contraseña",
		Html::join([
			problem,
			Html::fill(
				"<p id=\"password-rules\">Al cambiarla cerramos todas tus sesiones, también esta. \
				 La contraseña nueva:</p><ul>{}</ul>",
				&[&list(&[
					PasswordRule::Length,
					PasswordRule::MissingUppercase,
					PasswordRule::MissingLowercase,
					PasswordRule::MissingDigit,
					PasswordRule::MissingSymbol,
				])],
			),
			form(
				"/account/password",
				csrf,
				Html::join([
					Html::fill(
						"<label for=\"password\">Contraseña nueva</label><input type=\"password\" \
						 id=\"password\" name=\"password\" autocomplete=\"new-password\" \
						 aria-describedby=\"password-rules\"{} required>",
						&[&invalid],
					),
					button("Cambiar contraseña"),
				]),
			),
			back(),
		]),
	)
}

pub fn password_changed() -> Response {
	document(
		StatusCode::OK,
		"Cambiaste tu contraseña",
		Html::of(
			"<p>Cerramos todas tus sesiones. Entra de nuevo con la contraseña nueva.</p>\
			 <p><a href=\"/account\">Iniciar sesión</a></p>",
		),
	)
}

/// Consecuencias, fecha y confirmación (FR-030); un administrador ve por qué no
/// puede (FR-068).
pub fn deletion(csrf: &str, due_at: Timestamp, is_administrator: bool) -> Response {
	if is_administrator {
		return document(
			StatusCode::CONFLICT,
			"Borrar la cuenta",
			Html::join([
				alert(
					"Administras Yimall, así que no puedes borrar tu propia cuenta. Pide antes a \
					 otro administrador que te retire ese permiso.",
				),
				back(),
			]),
		);
	}
	document(
		StatusCode::OK,
		"Borrar la cuenta",
		Html::join([
			Html::fill(
				"<p>Si la borras:</p><ul><li>dejará de funcionar ahora mismo y cerraremos todas \
				 tus sesiones;</li><li>eliminaremos tus datos el <strong>{}</strong>, y no se \
				 podrán recuperar;</li><li>hasta esa fecha podrás cancelarlo con el enlace que te \
				 enviaremos por correo.</li></ul>",
				&[&format_long_date(due_at)],
			),
			form("/account/deletion", csrf, button("Borrar mi cuenta")),
			back(),
		]),
	)
}

pub fn deleted(due_at: Timestamp) -> Response {
	document(
		StatusCode::OK,
		"Borraste tu cuenta",
		Html::fill(
			"<p>Tu cuenta ya no funciona. Eliminaremos tus datos el <strong>{}</strong>. Te \
			 enviamos un correo con un enlace para cancelarlo antes de esa fecha.</p>",
			&[&format_long_date(due_at)],
		),
	)
}

/// Abrir el enlace no cancela: hay que confirmarlo (US-009).
pub fn cancel_deletion(token: &str) -> Response {
	document(
		StatusCode::OK,
		"Cancelar el borrado",
		Html::fill(
			"<p>¿Quieres conservar tu cuenta de Yimall?</p><form method=\"post\" \
			 action=\"/account/deletion/cancel\"><input type=\"hidden\" name=\"token\" \
			 value=\"{}\"><button type=\"submit\">Conservar mi cuenta</button></form>",
			&[&token],
		),
	)
}

pub fn deletion_canceled() -> Response {
	document(
		StatusCode::OK,
		"Conservas tu cuenta",
		Html::of(
			"<p>Cancelamos el borrado. Ya puedes iniciar sesión.</p>\
			 <p><a href=\"/account\">Ir a Mi cuenta</a></p>",
		),
	)
}

/// FR-033: lo mismo si caducó, ya se usó o no existe.
pub fn invalid_link() -> Response {
	document(
		StatusCode::NOT_FOUND,
		"El enlace no es válido",
		Html::of("<p>Caducó, ya se usó o está incompleto. Tu cuenta no ha cambiado.</p>"),
	)
}

/// No se completó el inicio de sesión: se ofrece empezar de nuevo.
pub fn sign_in_failed() -> Response {
	document(
		StatusCode::BAD_REQUEST,
		"No iniciaste sesión",
		Html::of(
			"<p>Cancelaste el inicio de sesión o tardó demasiado.</p>\
			 <p><a href=\"/account\">Intentarlo de nuevo</a></p>",
		),
	)
}

/// El formulario no salió de esta sesión (NFR-011).
pub fn rejected_form() -> Response {
	document(
		StatusCode::FORBIDDEN,
		"No pudimos recibir el formulario",
		Html::join([
			Html::of(
				"<p>La página que lo mostraba caducó. Ábrela de nuevo y repite el cambio.</p>",
			),
			back(),
		]),
	)
}

pub fn unavailable() -> Response {
	document(
		StatusCode::SERVICE_UNAVAILABLE,
		"Ahora no podemos atenderte",
		Html::join([
			Html::of("<p>No hicimos ningún cambio. Inténtalo más tarde.</p>"),
			back(),
		]),
	)
}
