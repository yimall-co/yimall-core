//! Common security headers of every Identity Provider response (FR-109,
//! BR-036; FR-030 to FR-035 of `audit-and-security`).
//!
//! It reuses the values of `shared_kernel::security_headers` and is a
//! deliberate copy of the one in `audit-and-security` (each context has its own,
//! ADR-002): each router applies it with
//! `middleware::map_response(apply_common_headers)`.

use axum::http::{HeaderMap, HeaderValue, header};
use axum::response::Response;

use crate::shared_kernel::security_headers as values;

/// Mandatory CSP directive (FR-033).
const FRAME_ANCESTORS: &str = "frame-ancestors 'none'";

/// Adds the common headers to a response (FR-030 to FR-034). The first three
/// are always set; if the response already carries its own
/// `Content-Security-Policy` (a screen), it is **hardened** without relaxing
/// it: it keeps its directives and its `frame-ancestors` is replaced by
/// `'none'` (FR-034, BR-036).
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

/// `Cache-Control: no-store` for responses with tokens, codes or personal data
/// (FR-035, RFC 6749, section 5.1).
pub async fn no_store(mut response: Response) -> Response {
	response
		.headers_mut()
		.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
	response
}

/// Without its own CSP, sets the common one. With one or several (the browser
/// applies each separately), it keeps their directives but forces
/// `frame-ancestors 'none'` on each.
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
		// Visible ASCII by construction; otherwise it falls back to the common
		// policy, which is the strictest.
		let value = HeaderValue::from_str(&policy)
			.unwrap_or_else(|_| HeaderValue::from_static(values::CONTENT_SECURITY_POLICY));
		headers.append(header::CONTENT_SECURITY_POLICY, value);
	}
}

/// Removes every `frame-ancestors` directive of the policy and adds the common one.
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

	// FR-034: own directives are kept and `frame-ancestors` is fixed
	#[test]
	fn a_screen_policy_keeps_its_directives_and_gets_frame_ancestors_none() {
		assert_eq!(
			harden_policy("default-src 'none'; script-src 'self'"),
			"default-src 'none'; script-src 'self'; frame-ancestors 'none'"
		);
	}

	// FR-034: a laxer `frame-ancestors` is replaced, never kept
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
