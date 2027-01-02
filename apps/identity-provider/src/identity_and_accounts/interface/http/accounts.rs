//! Rutas públicas del alta (decisiones 9 y 10 del ODD): autorregistro,
//! verificación del correo y reenvío del código.
//!
//! - La IP sale del socket (`ConnectInfo`), nunca de `X-Forwarded-For`. Sin
//!   ella no se puede aplicar el límite (FR-012): se responde 503.
//! - Cuerpos JSON con `Content-Type: application/json` (una página de otro
//!   origen no puede enviarlo sin preflight) y límite de tamaño del router.
//! - Ninguna respuesta repite contraseñas, códigos, tokens ni cookies.
//! - Las respuestas de alta y de reenvío son iguales exista o no la cuenta
//!   (BR-006); el rechazo de un código es único (FR-006).

use std::net::SocketAddr;

use axum::Json;
use axum::body::Bytes;
use axum::extract::rejection::BytesRejection;
use axum::extract::{ConnectInfo, State};
use axum::http::request::Parts;
use axum::http::{HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use serde_json::{Map, Value, json};

use super::cookie::{clear_registration_cookie, registration_token, set_registration_cookie};
use super::error::{internal_error_response, json_error};
use super::state::IdentityHttpState;
use super::user_agent_of;
use crate::identity_and_accounts::application::{
	RegisterCommand, RegisterError, RegistrationPolicy, RegistrationRejection, VerifyError,
};
use crate::identity_and_accounts::domain::{
	FieldRule, PasswordRule, ProfileField, RawProfile, RequestContext, SecretText, SourceIp,
};

/// IP del socket (si hay `ConnectInfo`) y navegador saneado, para la
/// auditoría (FR-074, decisión 15).
fn request_context(parts: &Parts) -> RequestContext {
	let mut context = RequestContext::none();
	if let Some(ConnectInfo(addr)) = parts.extensions.get::<ConnectInfo<SocketAddr>>().copied() {
		context = context.with_ip(SourceIp::from_socket(addr));
	}
	match user_agent_of(&parts.headers) {
		Some(raw) => context.with_user_agent(&raw),
		None => context,
	}
}

/// `POST /accounts/register` (US-001, US-003).
pub(super) async fn register(
	State(state): State<IdentityHttpState>,
	parts: Parts,
	body: Result<Bytes, BytesRejection>,
) -> Response {
	let object = match read_object(&parts, body) {
		Ok(object) => object,
		Err(response) => return *response,
	};
	let command = match register_command(&parts, &object) {
		Ok(command) => command,
		Err(response) => return *response,
	};
	match state
		.register_account
		.execute_with_context(command, &request_context(&parts))
		.await
	{
		Ok(accepted) => {
			let mut response = (
				StatusCode::ACCEPTED,
				Json(json!({"status": "verification_required"})),
			)
				.into_response();
			response.headers_mut().append(
				header::SET_COOKIE,
				set_registration_cookie(&accepted.browser_token),
			);
			response
		}
		Err(RegisterError::RateLimited { retry_after_secs }) => {
			let mut response = json_error(
				StatusCode::TOO_MANY_REQUESTS,
				"too_many_requests",
				"demasiados registros desde esta dirección; inténtalo más tarde",
			);
			response
				.headers_mut()
				.insert(header::RETRY_AFTER, HeaderValue::from(retry_after_secs));
			response
		}
		Err(RegisterError::Invalid(rejection)) => invalid_fields(&rejection),
		Err(RegisterError::Unavailable(error)) => internal_error_response(&error.to_string()),
	}
}

/// `POST /accounts/verify-email` (US-002).
pub(super) async fn verify_email(
	State(state): State<IdentityHttpState>,
	parts: Parts,
	body: Result<Bytes, BytesRejection>,
) -> Response {
	let object = match read_object(&parts, body) {
		Ok(object) => object,
		Err(response) => return *response,
	};
	let code = match string_field(&object, "code") {
		Ok(code) => code.unwrap_or_default(),
		Err(response) => return *response,
	};
	let token = registration_token(&parts.headers);
	match state
		.verify_email
		.execute_with_context(token.as_ref(), &code, &request_context(&parts))
		.await
	{
		Ok(()) => {
			let mut response =
				(StatusCode::OK, Json(json!({"status": "verified"}))).into_response();
			response
				.headers_mut()
				.append(header::SET_COOKIE, clear_registration_cookie());
			response
		}
		Err(VerifyError::Rejected) => json_error(
			StatusCode::BAD_REQUEST,
			"invalid_code",
			"el código no es válido o ha caducado",
		),
		Err(VerifyError::Unavailable(error)) => internal_error_response(&error.to_string()),
	}
}

/// `POST /accounts/resend-code` (US-002). Cuerpo vacío o `{}`.
pub(super) async fn resend_code(State(state): State<IdentityHttpState>, parts: Parts) -> Response {
	let token = registration_token(&parts.headers);
	match state
		.resend_code
		.execute_with_context(token.as_ref(), &request_context(&parts))
		.await
	{
		Ok(()) => (
			StatusCode::ACCEPTED,
			Json(json!({"status": "verification_required"})),
		)
			.into_response(),
		Err(error) => internal_error_response(&error.to_string()),
	}
}

/// `GET /accounts/terms` (FR-142): la versión que acepta quien se registra y
/// dónde leerla; una dirección sin configurar es `null`.
pub(super) async fn terms(State(state): State<IdentityHttpState>) -> Response {
	let version = RegistrationPolicy::default().terms_version;
	Json(json!({
		"terms": {"version": version, "url": state.legal_documents.terms_url},
		"data_policy": {"version": version, "url": state.legal_documents.data_policy_url},
	}))
	.into_response()
}

fn read_object(
	parts: &Parts,
	body: Result<Bytes, BytesRejection>,
) -> Result<Map<String, Value>, Box<Response>> {
	let is_json = parts
		.headers
		.get(header::CONTENT_TYPE)
		.and_then(|value| value.to_str().ok())
		.is_some_and(|value| {
			value
				.split(';')
				.next()
				.is_some_and(|mime| mime.trim().eq_ignore_ascii_case("application/json"))
		});
	if !is_json {
		return Err(Box::new(json_error(
			StatusCode::UNSUPPORTED_MEDIA_TYPE,
			"invalid_request",
			"el cuerpo debe ser application/json",
		)));
	}
	let bytes = body.map_err(|_| {
		Box::new(json_error(
			StatusCode::PAYLOAD_TOO_LARGE,
			"invalid_request",
			"el cuerpo de la solicitud es demasiado grande",
		))
	})?;
	match serde_json::from_slice::<Value>(&bytes) {
		Ok(Value::Object(object)) => Ok(object),
		_ => Err(bad_request("el cuerpo debe ser un objeto JSON válido")),
	}
}

fn bad_request(description: &str) -> Box<Response> {
	Box::new(json_error(
		StatusCode::BAD_REQUEST,
		"invalid_request",
		description,
	))
}

/// Texto opcional: ausente o `null` es `None`; un tipo distinto es un error de
/// formato de la solicitud (400), no de validación.
fn string_field(object: &Map<String, Value>, name: &str) -> Result<Option<String>, Box<Response>> {
	match object.get(name) {
		None | Some(Value::Null) => Ok(None),
		Some(Value::String(text)) => Ok(Some(text.clone())),
		Some(_) => Err(bad_request("un campo tiene un tipo inválido")),
	}
}

fn register_command(
	parts: &Parts,
	object: &Map<String, Value>,
) -> Result<RegisterCommand, Box<Response>> {
	let Some(ConnectInfo(addr)) = parts.extensions.get::<ConnectInfo<SocketAddr>>().copied() else {
		// Sin IP no se puede aplicar el límite de FR-012: falla cerrado.
		return Err(Box::new(internal_error_response(
			"solicitud sin dirección de origen",
		)));
	};
	let accept_terms = match object.get("accept_terms") {
		None | Some(Value::Null) => false,
		Some(Value::Bool(value)) => *value,
		Some(_) => return Err(bad_request("un campo tiene un tipo inválido")),
	};
	let required = |name: &str| string_field(object, name).map(Option::unwrap_or_default);
	Ok(RegisterCommand {
		profile: RawProfile {
			email: required("email")?,
			given_name: required("given_name")?,
			family_name: required("family_name")?,
			birth_date: required("birth_date")?,
			alias: string_field(object, "alias")?,
			phone: string_field(object, "phone")?,
		},
		password: SecretText::new(required("password")?),
		accept_terms,
		ip: SourceIp::from_socket(addr),
	})
}

/// 422 con cada campo inválido (FR-014). Solo campo y regla: nunca el valor.
fn invalid_fields(rejection: &RegistrationRejection) -> Response {
	let mut fields: Vec<Value> = Vec::new();
	if let Some(profile) = &rejection.profile {
		for issue in profile.issues() {
			fields.push(json!({
				"field": profile_field_name(issue.field),
				"rule": field_rule_name(issue.rule),
			}));
		}
	}
	if let Some(password) = &rejection.password {
		for rule in password.rules() {
			fields.push(json!({"field": "password", "rule": password_rule_name(*rule)}));
		}
	}
	if rejection.alias_taken {
		fields.push(json!({"field": "alias", "rule": "taken"}));
	}
	if rejection.terms_not_accepted {
		fields.push(json!({"field": "accept_terms", "rule": "required"}));
	}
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

pub(super) fn profile_field_name(field: ProfileField) -> &'static str {
	match field {
		ProfileField::Email => "email",
		ProfileField::GivenName => "given_name",
		ProfileField::FamilyName => "family_name",
		ProfileField::BirthDate => "birth_date",
		ProfileField::Alias => "alias",
		ProfileField::Phone => "phone",
	}
}

pub(super) fn field_rule_name(rule: FieldRule) -> &'static str {
	match rule {
		FieldRule::Required => "required",
		FieldRule::TooShort => "too_short",
		FieldRule::TooLong => "too_long",
		FieldRule::InvalidFormat => "invalid_format",
		FieldRule::Underage => "underage",
	}
}

pub(super) fn password_rule_name(rule: PasswordRule) -> &'static str {
	match rule {
		PasswordRule::Length => "length",
		PasswordRule::MissingUppercase => "missing_uppercase",
		PasswordRule::MissingLowercase => "missing_lowercase",
		PasswordRule::MissingDigit => "missing_digit",
		PasswordRule::MissingSymbol => "missing_symbol",
		PasswordRule::Leaked => "leaked",
	}
}
