//! The pages (section 9 of the SPEC). Pure: they receive what to show and
//! build the response. Texts in Spanish (NFR-006), semantic markup (NFR-005),
//! no scripts and no inline styles (NFR-007).

use axum::http::{HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use url::Url;

use super::STYLESHEET_PATH;
use super::csrf::{CSRF_FIELD, CsrfToken};
use super::descriptions;
use super::markup::Html;
use crate::consent_and_grants::application::ScreenView;
use crate::consent_and_grants::application::ports::Client;

/// The common layer adds `frame-ancestors 'none'` (NFR-008).
const CONTENT_SECURITY_POLICY: &str =
	"default-src 'none'; style-src 'self'; form-action 'self'; base-uri 'none'";

/// Official horizontal logo (`docs/brand/logo-versions`).
const LOGO: &str = include_str!("logo.svg");

/// `image`: the only image the page may load.
fn document(
	status: StatusCode,
	title: &'static str,
	(head, content): (Html, Html),
	image: Option<&Url>,
) -> Response {
	let document = Html::fill(
		"<!doctype html>\n<html lang=\"es\"><head><meta charset=\"utf-8\">\
		 <meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\
		 <title>{} · Yimall</title><link rel=\"stylesheet\" href=\"{}\">{}</head>\
		 <body><header class=\"brand\">{}</header><main>{}</main></body></html>",
		&[
			&Html::of(title),
			&Html::of(STYLESHEET_PATH),
			&head,
			&Html::of(LOGO),
			&content,
		],
	);
	let policy = image
		.map(|url| {
			format!(
				"{CONTENT_SECURITY_POLICY}; img-src {}",
				url.origin().ascii_serialization()
			)
		})
		.and_then(|policy| HeaderValue::from_str(&policy).ok())
		.unwrap_or(HeaderValue::from_static(CONTENT_SECURITY_POLICY));
	let mut response = (status, document.into_string()).into_response();
	let headers = response.headers_mut();
	headers.insert(
		header::CONTENT_TYPE,
		HeaderValue::from_static("text/html; charset=utf-8"),
	);
	headers.insert(header::CONTENT_SECURITY_POLICY, policy);
	response
}

/// An address of the client the page can use: anyone may have registered it.
fn address(raw: Option<&str>, schemes: &[&str]) -> Option<Url> {
	Url::parse(raw?)
		.ok()
		.filter(|url| url.host_str().is_some() && schemes.contains(&url.scheme()))
}

/// The registered links (FR-013); empty if there are none.
fn links(client: &Client) -> Html {
	let link = |raw: Option<&str>, text: &'static str| {
		address(raw, &["https", "http"]).map(|url| {
			Html::fill(
				"<li><a href=\"{}\" target=\"_blank\" rel=\"noopener noreferrer\">{} \
				 (se abre en otra pestaña)</a></li>",
				&[&url.as_str(), &Html::of(text)],
			)
		})
	};
	let found: Vec<Html> = [
		link(client.client_uri.as_deref(), "Página de la aplicación"),
		link(client.policy_uri.as_deref(), "Política de privacidad"),
		link(client.tos_uri.as_deref(), "Condiciones del servicio"),
	]
	.into_iter()
	.flatten()
	.collect();
	if found.is_empty() {
		return Html::default();
	}
	Html::fill(
		"<h2>Sobre la aplicación</h2><ul>{}</ul>",
		&[&Html::join(found)],
	)
}

/// FR-013 to FR-017.
/// Which user the screen was shown to (decision C-20).
pub(super) const SHOWN_TO_FIELD: &str = "shown_to";

pub(super) fn consent(action: &str, csrf: &CsrfToken, view: &ScreenView) -> Response {
	let client = &view.client;
	let name = client
		.name
		.as_deref()
		.filter(|name| !name.trim().is_empty())
		.unwrap_or(client.client_id.as_str());
	// The policy only lets a logo in by `https`; its name is next to it.
	let logo = address(client.logo_uri.as_deref(), &["https"]);
	let image = logo.as_ref().map_or_else(Html::default, |url| {
		Html::fill(
			"<img class=\"logo\" src=\"{}\" alt=\"\" referrerpolicy=\"no-referrer\">",
			&[&url.as_str()],
		)
	});
	let content = Html::fill(
		"{}<h1><bdi>{}</bdi> quiere acceder a tu cuenta</h1>\
		 <p>Es una aplicación de terceros: no es de Yimall.</p>\
		 <h2>Si lo permites, tendrá</h2><ul class=\"permissions\">{}</ul>\
		 <p>Elige «Permitir» solo si confías en ella. Se permite todo lo de la lista o nada.</p>\
		 <form method=\"post\" action=\"{}\">\
		 <input type=\"hidden\" name=\"{}\" value=\"{}\">\
		 <input type=\"hidden\" name=\"{}\" value=\"{}\">\
		 <button type=\"submit\" name=\"decision\" value=\"accept\">Permitir</button>\
		 <button type=\"submit\" name=\"decision\" value=\"reject\" class=\"secondary\">\
		 Cancelar</button></form>{}",
		&[
			&image,
			&name,
			&descriptions::items(&view.to_accept),
			&action,
			&Html::of(CSRF_FIELD),
			&csrf.expose(),
			&Html::of(SHOWN_TO_FIELD),
			&view.shown_to,
			&links(client),
		],
	);
	document(
		StatusCode::OK,
		"Permitir el acceso",
		(Html::default(), content),
		logo.as_ref(),
	)
}

/// Back to `authorization` after the form. It is a `meta` refresh and a link,
/// never an HTTP redirect (decision C-04): browsers apply `form-action 'self'`
/// to the whole redirect chain of a form, and that chain ends at the client.
pub(super) fn returning(location: &str) -> Response {
	let refresh = Html::fill(
		"<meta http-equiv=\"refresh\" content=\"0; url={}\">",
		&[&location],
	);
	let content = Html::fill(
		"<h1>Vuelve a la aplicación</h1>\
		 <p>Ya puedes continuar en la aplicación desde la que llegaste.</p>\
		 <p><a href=\"{}\">Continuar</a></p>",
		&[&location],
	);
	document(
		StatusCode::OK,
		"Vuelve a la aplicación",
		(refresh, content),
		None,
	)
}

/// The error page: a generic message and a correlation identifier, without the
/// reason or any received value.
pub(super) fn error(status: StatusCode, correlation_id: &str) -> Response {
	let content = Html::fill(
		"<h1>No se puede continuar</h1>\
		 <p>La solicitud no se pudo completar. Vuelve a la aplicación e inténtalo de nuevo.</p>\
		 <p>Identificador de correlación: <code>{}</code></p>",
		&[&correlation_id],
	);
	document(
		status,
		"No se puede continuar",
		(Html::default(), content),
		None,
	)
}
