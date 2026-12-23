//! Translation of the errors of the login flow to HTTP. Same format as the
//! other contexts: `{error, error_description}`. No response carries internal
//! detail or a received value (NFR-007). User-facing texts are in Spanish
//! (BR-021, NFR-009).

use axum::Json;
use axum::http::{HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use serde_json::{Value, json};

use crate::authentication::application::ports::FactorKind;
use crate::authentication::application::ports::PasswordPolicyRule;
use crate::authentication::application::{
	LoginError, OpenSession, RecoveryError, RequestError, StepError,
};
use crate::authentication::domain::BLOCK_SECS;

pub fn json_error(status: StatusCode, code: &str, description: &str) -> Response {
	(
		status,
		Json(json!({"error": code, "error_description": description})),
	)
		.into_response()
}

/// 503: a dependency or the storage failed (FR-089, FR-090, BR-017). The
/// description is generic; the detail never reaches the response.
pub fn unavailable() -> Response {
	json_error(
		StatusCode::SERVICE_UNAVAILABLE,
		"temporarily_unavailable",
		"el servicio no puede atender la solicitud ahora; reintente más tarde",
	)
}

/// 404 for a pending request that does not exist or expired (FR-002).
pub fn request_not_found() -> Response {
	json_error(
		StatusCode::NOT_FOUND,
		"not_found",
		"la solicitud no existe o ha caducado",
	)
}

pub fn request_error_response(error: RequestError) -> Response {
	match error {
		RequestError::NotFound => request_not_found(),
		RequestError::Unavailable => unavailable(),
	}
}

/// 403 for a request that fails the CSRF protection (NFR-011).
pub fn csrf_rejected() -> Response {
	json_error(
		StatusCode::FORBIDDEN,
		"csrf_invalid",
		"la solicitud no está permitida",
	)
}

pub fn invalid_request(description: &str) -> Response {
	json_error(StatusCode::BAD_REQUEST, "invalid_request", description)
}

/// 409 with the sessions the user can close to make room (FR-050).
fn session_limit_response(sessions: &[OpenSession]) -> Response {
	let sessions: Vec<Value> = sessions
		.iter()
		.map(|session| {
			json!({
				"sid": session.sid.as_str(),
				"email": session.email.as_ref().map(|email| email.as_str()),
			})
		})
		.collect();
	(
		StatusCode::CONFLICT,
		Json(json!({
			"error": "session_limit_reached",
			"error_description": "el navegador ya tiene 5 sesiones; cierra una para continuar",
			"sessions": sessions,
		})),
	)
		.into_response()
}

fn blocked_response(remaining_secs: u64) -> Response {
	let mut response = (
		StatusCode::TOO_MANY_REQUESTS,
		Json(json!({
			"error": "too_many_attempts",
			"error_description": "demasiados intentos fallidos; inténtalo más tarde",
			"retry_after_secs": remaining_secs,
		})),
	)
		.into_response();
	response.headers_mut().insert(
		header::RETRY_AFTER,
		HeaderValue::from(BLOCK_SECS.unsigned_abs()),
	);
	response
}

pub fn factor_name(kind: FactorKind) -> &'static str {
	match kind {
		FactorKind::Totp => "totp",
		FactorKind::Email => "email",
	}
}

/// Translation of the errors of the second-factor and enrollment steps. The
/// codes are provisional names (the SPEC defines none).
pub fn step_error_response(error: StepError) -> Response {
	match error {
		StepError::RequestNotFound => request_not_found(),
		StepError::PendingInvalid => json_error(
			StatusCode::UNAUTHORIZED,
			"login_expired",
			"el inicio de sesión caducó; vuelve a introducir la contraseña",
		),
		StepError::Blocked { remaining_secs } => blocked_response(remaining_secs),
		StepError::InvalidCode => json_error(
			StatusCode::UNAUTHORIZED,
			"invalid_code",
			"el código no es válido",
		),
		StepError::AccountDisabled => json_error(
			StatusCode::FORBIDDEN,
			"account_disabled",
			"la cuenta está desactivada",
		),
		// FR-039: the code could not be sent; the other factors stay open.
		StepError::CodeNotSent { factors } => (
			StatusCode::BAD_GATEWAY,
			Json(json!({
				"error": "code_not_sent",
				"error_description": "no se pudo enviar el código por correo",
				"factors": factors.iter().map(|kind| factor_name(*kind)).collect::<Vec<_>>(),
			})),
		)
			.into_response(),
		// FR-032: says when another code can be asked.
		StepError::SendLimited {
			retry_at,
			retry_after_secs,
		} => {
			let mut response = (
				StatusCode::TOO_MANY_REQUESTS,
				Json(json!({
					"error": "too_many_codes",
					"error_description": "ya se enviaron 3 códigos; espera para pedir otro",
					"retry_at": retry_at.epoch_secs(),
					"retry_after_secs": retry_after_secs,
				})),
			)
				.into_response();
			response
				.headers_mut()
				.insert(header::RETRY_AFTER, HeaderValue::from(retry_after_secs));
			response
		}
		StepError::FactorNotAvailable => json_error(
			StatusCode::CONFLICT,
			"factor_not_available",
			"la cuenta no tiene inscrito ese factor",
		),
		StepError::AlreadyEnrolled => json_error(
			StatusCode::CONFLICT,
			"already_enrolled",
			"la cuenta ya tiene ese factor",
		),
		StepError::EnrollmentNotStarted => json_error(
			StatusCode::CONFLICT,
			"enrollment_not_started",
			"no hay una inscripción en curso",
		),
		StepError::SessionLimitReached { sessions } => session_limit_response(&sessions),
		StepError::SourceIpUnknown | StepError::Unavailable => unavailable(),
	}
}

fn rule_name(rule: PasswordPolicyRule) -> &'static str {
	match rule {
		PasswordPolicyRule::Length => "length",
		PasswordPolicyRule::MissingUppercase => "missing_uppercase",
		PasswordPolicyRule::MissingLowercase => "missing_lowercase",
		PasswordPolicyRule::MissingDigit => "missing_digit",
		PasswordPolicyRule::MissingSymbol => "missing_symbol",
	}
}

/// Translation of the errors of the password recovery. The codes are
/// provisional names (the SPEC defines none). Nothing here tells an unknown
/// account from an existing one (FR-059): the first step never errors for that
/// and the code step fails with `invalid_code` for every cause.
pub fn recovery_error_response(error: RecoveryError) -> Response {
	match error {
		RecoveryError::RequestNotFound => request_not_found(),
		RecoveryError::RecoveryInvalid => json_error(
			StatusCode::UNAUTHORIZED,
			"recovery_expired",
			"la recuperación caducó; vuelve a empezar",
		),
		RecoveryError::Blocked { remaining_secs } => blocked_response(remaining_secs),
		RecoveryError::InvalidCode => json_error(
			StatusCode::UNAUTHORIZED,
			"invalid_code",
			"el código no es válido",
		),
		RecoveryError::AccountDisabled => json_error(
			StatusCode::FORBIDDEN,
			"account_disabled",
			"la cuenta está desactivada",
		),
		RecoveryError::CodeNotSent { factors } => (
			StatusCode::BAD_GATEWAY,
			Json(json!({
				"error": "code_not_sent",
				"error_description": "no se pudo enviar el código por correo",
				"factors": factors.iter().map(|kind| factor_name(*kind)).collect::<Vec<_>>(),
			})),
		)
			.into_response(),
		RecoveryError::SendLimited {
			retry_at,
			retry_after_secs,
		} => {
			let mut response = (
				StatusCode::TOO_MANY_REQUESTS,
				Json(json!({
					"error": "too_many_codes",
					"error_description": "ya se enviaron 3 códigos; espera para pedir otro",
					"retry_at": retry_at.epoch_secs(),
					"retry_after_secs": retry_after_secs,
				})),
			)
				.into_response();
			response
				.headers_mut()
				.insert(header::RETRY_AFTER, HeaderValue::from(retry_after_secs));
			response
		}
		RecoveryError::FactorNotAvailable => json_error(
			StatusCode::CONFLICT,
			"factor_not_available",
			"la cuenta no tiene inscrito ese factor",
		),
		// FR-062: every broken rule.
		RecoveryError::PolicyViolation(rules) => (
			StatusCode::UNPROCESSABLE_ENTITY,
			Json(json!({
				"error": "password_policy",
				"error_description": "la contraseña no cumple las reglas",
				"rules": rules.iter().map(|rule| rule_name(*rule)).collect::<Vec<_>>(),
			})),
		)
			.into_response(),
		// FR-063.
		RecoveryError::LeakedPassword => json_error(
			StatusCode::UNPROCESSABLE_ENTITY,
			"password_leaked",
			"la contraseña aparece en filtraciones conocidas; elige otra",
		),
		RecoveryError::SessionLimitReached { sessions } => session_limit_response(&sessions),
		RecoveryError::SourceIpUnknown | RecoveryError::Unavailable => unavailable(),
	}
}

pub fn login_error_response(error: LoginError) -> Response {
	match error {
		LoginError::RequestNotFound => request_not_found(),
		LoginError::InvalidCredentials => json_error(
			StatusCode::UNAUTHORIZED,
			"invalid_credentials",
			"credenciales incorrectas",
		),
		LoginError::AccountDisabled => json_error(
			StatusCode::FORBIDDEN,
			"account_disabled",
			"la cuenta está desactivada",
		),
		// FR-071: 429 with `Retry-After: 300` and the time left for the screen.
		LoginError::Blocked { remaining_secs } => blocked_response(remaining_secs),
		// FR-050: the user must close one of the 5 sessions.
		LoginError::SessionLimitReached { sessions } => session_limit_response(&sessions),
		LoginError::SourceIpUnknown | LoginError::Unavailable => unavailable(),
	}
}

#[cfg(test)]
mod tests {
	use super::*;
	use crate::authentication::application::OpenSession;
	use crate::authentication::domain::{EmailAddress, SessionId};

	fn parts(response: Response) -> (StatusCode, axum::http::HeaderMap) {
		(response.status(), response.headers().clone())
	}

	#[test]
	fn each_login_error_has_its_status() {
		let cases = [
			(LoginError::RequestNotFound, StatusCode::NOT_FOUND),
			(LoginError::InvalidCredentials, StatusCode::UNAUTHORIZED),
			(LoginError::AccountDisabled, StatusCode::FORBIDDEN),
			(LoginError::SourceIpUnknown, StatusCode::SERVICE_UNAVAILABLE),
			(LoginError::Unavailable, StatusCode::SERVICE_UNAVAILABLE),
			(
				LoginError::Blocked { remaining_secs: 12 },
				StatusCode::TOO_MANY_REQUESTS,
			),
			(
				LoginError::SessionLimitReached {
					sessions: vec![OpenSession {
						sid: SessionId::generate().unwrap(),
						email: Some(EmailAddress::parse("ana@yimall.co").unwrap()),
					}],
				},
				StatusCode::CONFLICT,
			),
		];
		for (error, status) in cases {
			let label = format!("{error:?}");
			let (got, _) = parts(login_error_response(error));
			assert_eq!(got, status, "{label}");
		}
	}

	// FR-071: always 300 in the header, whatever is left
	#[test]
	fn a_block_always_answers_retry_after_300() {
		for remaining_secs in [300, 17, 0] {
			let (_, headers) = parts(login_error_response(LoginError::Blocked { remaining_secs }));
			assert_eq!(headers.get(header::RETRY_AFTER).unwrap(), "300");
		}
	}

	#[test]
	fn request_errors_map_to_not_found_and_unavailable() {
		assert_eq!(
			request_error_response(RequestError::NotFound).status(),
			StatusCode::NOT_FOUND
		);
		assert_eq!(
			request_error_response(RequestError::Unavailable).status(),
			StatusCode::SERVICE_UNAVAILABLE
		);
		assert_eq!(csrf_rejected().status(), StatusCode::FORBIDDEN);
		assert_eq!(invalid_request("x").status(), StatusCode::BAD_REQUEST);
	}
}
