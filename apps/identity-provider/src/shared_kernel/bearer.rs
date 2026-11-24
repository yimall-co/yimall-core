//! Lectura del esquema `Bearer` de la cabecera `Authorization` (RFC 6750).

/// Extrae el token de un valor `Authorization: Bearer <token>`.
///
/// El esquema no distingue mayúsculas (RFC 9110, sección 11.1) y puede ir
/// seguido de uno o más espacios. Devuelve `None` si el esquema es otro, si
/// falta el token o si el token contiene espacios.
pub fn bearer_token(authorization: &str) -> Option<&str> {
	let (scheme, rest) = authorization.split_once(' ')?;
	if !scheme.eq_ignore_ascii_case("Bearer") {
		return None;
	}
	let token = rest.trim_start_matches(' ');
	(!token.is_empty() && !token.contains(char::is_whitespace)).then_some(token)
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn extracts_the_token_regardless_of_the_scheme_case() {
		for header in ["Bearer abc", "bearer abc", "BEARER abc", "Bearer   abc"] {
			assert_eq!(bearer_token(header), Some("abc"), "{header}");
		}
	}

	#[test]
	fn rejects_other_schemes_and_malformed_values() {
		for header in [
			"",
			"Bearer",
			"Bearer ",
			"Bearer    ",
			"Basic abc",
			"abc",
			"Bearerabc",
			"Bearer a b",
			"Bearer abc ",
			"Bearer\tabc",
		] {
			assert_eq!(bearer_token(header), None, "{header:?}");
		}
	}
}
