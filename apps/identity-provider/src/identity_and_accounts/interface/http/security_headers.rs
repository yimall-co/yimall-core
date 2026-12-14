//! Cabeceras de seguridad comunes de toda respuesta del Identity Provider
//! (FR-108, BR-034; FR-030 a FR-035 de `audit-and-security`).
//!
//! Reutiliza los valores de `shared_kernel::security_headers` y es copia
//! deliberada de la de `audit-and-security` (cada contexto tiene la suya,
//! ADR-002): cada router puede aplicarlo con
//! `middleware::map_response(apply_common_headers)`.

use axum::http::{HeaderMap, HeaderValue, header};
use axum::response::Response;

use crate::shared_kernel::security_headers as values;

/// Directiva obligatoria de la CSP (FR-033).
const FRAME_ANCESTORS: &str = "frame-ancestors 'none'";

/// Añade las cabeceras comunes a una respuesta (FR-030 a FR-034). Las cuatro
/// primeras se fijan siempre; si la respuesta ya trae una
/// `Content-Security-Policy` propia (una pantalla), se **endurece** sin
/// relajarla: conserva sus directivas y su `frame-ancestors` se reemplaza por
/// `'none'` (FR-034, BR-010).
pub async fn apply_common_headers(mut response: Response) -> Response {
	let headers = response.headers_mut();
	headers.insert(
		header::STRICT_TRANSPORT_SECURITY,
		HeaderValue::from_static(values::STRICT_TRANSPORT_SECURITY),
	);
	headers.insert(
		header::X_CONTENT_TYPE_OPTIONS,
		HeaderValue::from_static(values::X_CONTENT_TYPE_OPTIONS),
	);
	headers.insert(
		header::REFERRER_POLICY,
		HeaderValue::from_static(values::REFERRER_POLICY),
	);
	harden_content_security_policy(headers);
	response
}

/// `Cache-Control: no-store` para las respuestas con tokens, códigos o datos
/// personales (FR-035, RFC 6749, sección 5.1).
pub async fn no_store(mut response: Response) -> Response {
	response
		.headers_mut()
		.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
	response
}

/// Sin CSP propia, pone la común. Con una o varias (cada una la aplica el
/// navegador por separado), conserva sus directivas pero fuerza
/// `frame-ancestors 'none'` en cada una.
fn harden_content_security_policy(headers: &mut HeaderMap) {
	let existing: Vec<String> = headers
		.get_all(header::CONTENT_SECURITY_POLICY)
		.iter()
		.map(|value| String::from_utf8_lossy(value.as_bytes()).into_owned())
		.collect();
	headers.remove(header::CONTENT_SECURITY_POLICY);
	let policies = if existing.is_empty() {
		vec![values::CONTENT_SECURITY_POLICY.to_owned()]
	} else {
		existing
			.iter()
			.map(|policy| harden_policy(policy))
			.collect()
	};
	for policy in policies {
		// Texto ASCII visible por construcción; si no lo fuera, se cae a la
		// política común, que es la más estricta.
		let value = HeaderValue::from_str(&policy)
			.unwrap_or_else(|_| HeaderValue::from_static(values::CONTENT_SECURITY_POLICY));
		headers.append(header::CONTENT_SECURITY_POLICY, value);
	}
}

/// Quita toda directiva `frame-ancestors` de la política y añade la común.
fn harden_policy(policy: &str) -> String {
	let mut directives: Vec<&str> = policy
		.split(';')
		.map(str::trim)
		.filter(|directive| !directive.is_empty())
		.filter(|directive| {
			!directive
				.split_ascii_whitespace()
				.next()
				.is_some_and(|name| name.eq_ignore_ascii_case("frame-ancestors"))
		})
		.collect();
	directives.push(FRAME_ANCESTORS);
	directives.join("; ")
}

#[cfg(test)]
mod tests {
	use super::*;

	// FR-034: se conservan las directivas propias y se fija `frame-ancestors`
	#[test]
	fn a_screen_policy_keeps_its_directives_and_gets_frame_ancestors_none() {
		assert_eq!(
			harden_policy("default-src 'none'; script-src 'self'"),
			"default-src 'none'; script-src 'self'; frame-ancestors 'none'"
		);
	}

	// FR-034: un `frame-ancestors` más laxo se reemplaza, nunca se conserva
	#[test]
	fn a_laxer_frame_ancestors_is_replaced() {
		for laxer in [
			"frame-ancestors *",
			"FRAME-ANCESTORS https://a.example",
			"default-src 'self'; frame-ancestors 'self' ; img-src 'self'",
		] {
			let hardened = harden_policy(laxer);
			assert!(hardened.ends_with("frame-ancestors 'none'"), "{hardened}");
			assert_eq!(hardened.matches("frame-ancestors").count(), 1, "{hardened}");
			assert!(
				!hardened.contains('*') && !hardened.contains("example"),
				"{hardened}"
			);
		}
	}

	#[test]
	fn other_directives_survive_when_frame_ancestors_is_replaced() {
		assert_eq!(
			harden_policy("default-src 'self'; frame-ancestors 'self' ; img-src 'self'"),
			"default-src 'self'; img-src 'self'; frame-ancestors 'none'"
		);
	}

	#[test]
	fn an_empty_policy_becomes_the_common_one() {
		assert_eq!(harden_policy(""), "frame-ancestors 'none'");
	}
}
