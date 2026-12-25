//! Common security headers of every response (FR-144, BR-033; FR-030 to FR-035
//! of `audit-and-security`): a deliberate copy, each context has its own
//! (ADR-002). A page may harden the `Content-Security-Policy`, never relax it.

use axum::http::{HeaderMap, HeaderValue, header};
use axum::response::Response;

use crate::shared_kernel::security_headers as values;

/// Mandatory CSP directive (FR-033).
const FRAME_ANCESTORS: &str = "frame-ancestors 'none'";

/// Adds the common headers to a response (FR-030 to FR-034). The first three
/// are always set; if the response already carries its own
/// `Content-Security-Policy` (a screen), it is **hardened** without relaxing
/// it: it keeps its directives and its `frame-ancestors` is replaced by
/// `'none'` (BR-033).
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
