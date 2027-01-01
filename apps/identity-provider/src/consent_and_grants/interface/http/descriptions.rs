//! What each scope and claim means, in Spanish (FR-014, NFR-006). One entry
//! per scope of the catalog of `client-registry` and per standard claim of
//! OpenID Connect Core 5.1 (SPEC, section 16): a new scope needs its entry.

use super::markup::Html;
use crate::consent_and_grants::domain::Permissions;

pub const DESCRIBED_SCOPES: [(&str, &str); 5] = [
	("openid", "identificación con tu cuenta de Yimall"),
	(
		"profile",
		"acceso a tu perfil: nombre, nombre de usuario y fecha de nacimiento",
	),
	(
		"email",
		"acceso a tu correo electrónico y a si está verificado",
	),
	("offline_access", "acceso cuando no estás presente"),
	(
		"ssf.manage",
		"gestión de los avisos de seguridad que recibe de Yimall",
	),
];

pub const DESCRIBED_CLAIMS: [(&str, &str); 23] = [
	("sub", "acceso al identificador de tu cuenta"),
	("name", "acceso a tu nombre completo"),
	("given_name", "acceso a tu nombre de pila"),
	("family_name", "acceso a tus apellidos"),
	("middle_name", "acceso a tu segundo nombre"),
	("nickname", "acceso a tu apodo"),
	("preferred_username", "acceso a tu nombre de usuario"),
	("profile", "acceso a la dirección de tu página de perfil"),
	("picture", "acceso a tu foto de perfil"),
	("website", "acceso a la dirección de tu sitio web"),
	("email", "acceso a tu correo electrónico"),
	(
		"email_verified",
		"acceso a si tu correo electrónico está verificado",
	),
	("gender", "acceso a tu género"),
	("birthdate", "acceso a tu fecha de nacimiento"),
	("zoneinfo", "acceso a tu zona horaria"),
	("locale", "acceso a tu idioma y región"),
	("phone_number", "acceso a tu número de teléfono"),
	(
		"phone_number_verified",
		"acceso a si tu número de teléfono está verificado",
	),
	("address", "acceso a tu dirección postal"),
	(
		"updated_at",
		"acceso a la fecha en que cambiaste tus datos por última vez",
	),
	("auth_time", "acceso a la hora en que iniciaste sesión"),
	("acr", "acceso al nivel de seguridad de tu inicio de sesión"),
	("amr", "acceso a los métodos con que iniciaste sesión"),
];

/// One text per permission, for the account pages.
pub fn describe(permissions: &Permissions) -> Vec<String> {
	let text = |known: &[(&str, &str)], name: &str| {
		known
			.iter()
			.find(|(described, _)| *described == name)
			.map_or_else(
				|| format!("permiso «{name}», sin descripción disponible"),
				|(_, description)| (*description).to_owned(),
			)
	};
	let scopes = permissions
		.scopes()
		.iter()
		.map(|scope| text(&DESCRIBED_SCOPES, scope.as_str()));
	let claims = permissions
		.claims()
		.iter()
		.map(|claim| text(&DESCRIBED_CLAIMS, claim.as_str()));
	scopes.chain(claims).collect()
}

/// One item per permission. One without an entry is shown by its name: the
/// user must see everything that is granted (decision C-12).
pub(super) fn items(permissions: &Permissions) -> Html {
	let item = |known: &[(&str, &'static str)], name: &str| match known
		.iter()
		.find(|(described, _)| *described == name)
	{
		Some((_, description)) => Html::fill("<li>{}</li>", &[description]),
		None => Html::fill(
			"<li>permiso «<bdi>{}</bdi>», sin descripción disponible</li>",
			&[&name],
		),
	};
	let scopes = permissions
		.scopes()
		.iter()
		.map(|scope| item(&DESCRIBED_SCOPES, scope.as_str()));
	let claims = permissions
		.claims()
		.iter()
		.map(|claim| item(&DESCRIBED_CLAIMS, claim.as_str()));
	Html::join(scopes.chain(claims))
}
