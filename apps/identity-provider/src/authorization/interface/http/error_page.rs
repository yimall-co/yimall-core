//! The minimal error page (BR-020, FR-006): a generic message in Spanish and a
//! correlation identifier, without internal detail or any received value.

use axum::http::{HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};

/// The page loads nothing and submits nothing.
const POLICY: &str = "default-src 'none'; base-uri 'none'; form-action 'none'";

/// Escapes text for element content and quoted attributes.
fn escape(text: &str) -> String {
	text.chars()
		.map(|c| match c {
			'&' => "&amp;".to_owned(),
			'<' => "&lt;".to_owned(),
			'>' => "&gt;".to_owned(),
			'"' => "&quot;".to_owned(),
			'\'' => "&#39;".to_owned(),
			other => other.to_string(),
		})
		.collect()
}

pub(super) fn error_page(status: StatusCode, correlation_id: &str) -> Response {
	let body = format!(
		"<!doctype html>\n<html lang=\"es\">\n<head>\n<meta charset=\"utf-8\">\n\
		<meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\n\
		<title>No se puede continuar</title>\n</head>\n<body>\n<main>\n\
		<h1>No se puede continuar</h1>\n\
		<p>La solicitud no se pudo completar. Vuelve a la aplicación e inténtalo de nuevo.</p>\n\
		<p>Identificador de correlación: <code>{}</code></p>\n\
		</main>\n</body>\n</html>\n",
		escape(correlation_id)
	);
	(
		status,
		[
			(
				header::CONTENT_TYPE,
				HeaderValue::from_static("text/html; charset=utf-8"),
			),
			(
				header::CONTENT_SECURITY_POLICY,
				HeaderValue::from_static(POLICY),
			),
		],
		body,
	)
		.into_response()
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn text_is_escaped() {
		assert_eq!(escape("<a b=\"'\">&"), "&lt;a b=&quot;&#39;&quot;&gt;&amp;");
	}
}
