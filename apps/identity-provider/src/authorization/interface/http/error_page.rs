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

/// Where a logout ends when there is nowhere registered to go back to
/// (FR-104).
pub(super) fn signed_out_page() -> Response {
	const BODY: &str = "<!doctype html>\n<html lang=\"es\">\n<head>\n<meta charset=\"utf-8\">\n\
		<meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\n\
		<title>Sesión cerrada</title>\n</head>\n<body>\n<main>\n<h1>Sesión cerrada</h1>\n\
		<p>Ya puedes cerrar esta ventana.</p>\n</main>\n</body>\n</html>\n";
	(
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
		BODY,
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
