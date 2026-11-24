//! URL absoluta `http`/`https` (FR-052).

use url::Url;

use crate::shared_kernel::DomainError;

/// URL absoluta con esquema `http` o `https` y host.
///
/// Conserva el texto original: `url` normalizaría (p. ej. añadiría `/`) y el
/// cliente espera recuperar exactamente lo que registró.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct AbsoluteUrl {
	raw: String,
	https: bool,
}

impl AbsoluteUrl {
	pub fn parse(raw: &str) -> Result<Self, DomainError> {
		let invalid = || {
			DomainError::invalid_client_metadata(format!(
				"URL absoluta http/https inválida: {raw:?}"
			))
		};
		// `Url::parse` recorta espacios en los extremos; aquí se rechazan.
		if raw.chars().any(|c| c.is_whitespace() || c.is_control()) {
			return Err(invalid());
		}
		let url = Url::parse(raw).map_err(|_| invalid())?;
		match url.scheme() {
			"http" | "https" if url.host_str().is_some_and(|host| !host.is_empty()) => Ok(Self {
				raw: raw.to_owned(),
				https: url.scheme() == "https",
			}),
			_ => Err(invalid()),
		}
	}

	pub fn as_str(&self) -> &str {
		&self.raw
	}

	pub fn is_https(&self) -> bool {
		self.https
	}
}

#[cfg(test)]
mod tests {
	use super::*;
	use crate::shared_kernel::ArgumentKind;

	fn assert_invalid(raw: &str) {
		let error = AbsoluteUrl::parse(raw).expect_err(raw);
		assert_eq!(
			error.argument_kind(),
			Some(ArgumentKind::InvalidClientMetadata),
			"{raw}"
		);
	}

	// FR-052
	#[test]
	fn accepts_absolute_http_and_https_urls() {
		for ok in [
			"https://ejemplo.co",
			"https://ejemplo.co/logo.png",
			"http://ejemplo.co/politica?x=1",
			"https://ejemplo.co:8443/jwks.json",
		] {
			assert_eq!(AbsoluteUrl::parse(ok).unwrap().as_str(), ok, "{ok}");
		}
	}

	#[test]
	fn rejects_relative_references_and_garbage() {
		for bad in [
			"",
			"/logo.png",
			"logo.png",
			"//ejemplo.co/x",
			"no es una url",
			"https://",
		] {
			assert_invalid(bad);
		}
	}

	#[test]
	fn rejects_schemes_other_than_http_and_https() {
		for bad in [
			"ftp://ejemplo.co/x",
			"javascript:alert(1)",
			"file:///etc/passwd",
			"mailto:a@b.co",
		] {
			assert_invalid(bad);
		}
	}

	#[test]
	fn rejects_surrounding_whitespace_and_control_characters() {
		for bad in [
			" https://ejemplo.co",
			"https://ejemplo.co ",
			"https://ejemplo.co/a b",
			"https://ejemplo.co/\n",
		] {
			assert_invalid(bad);
		}
	}

	#[test]
	fn keeps_the_original_text_without_normalizing() {
		// `url` normalizaría esto a "https://ejemplo.co/".
		assert_eq!(
			AbsoluteUrl::parse("https://ejemplo.co").unwrap().as_str(),
			"https://ejemplo.co"
		);
	}

	#[test]
	fn reports_https() {
		assert!(
			AbsoluteUrl::parse("https://ejemplo.co/r")
				.unwrap()
				.is_https()
		);
		assert!(
			!AbsoluteUrl::parse("http://ejemplo.co/r")
				.unwrap()
				.is_https()
		);
	}

	#[test]
	fn equality_is_by_value() {
		assert_eq!(
			AbsoluteUrl::parse("https://ejemplo.co/a").unwrap(),
			AbsoluteUrl::parse("https://ejemplo.co/a").unwrap()
		);
		assert_ne!(
			AbsoluteUrl::parse("https://ejemplo.co/a").unwrap(),
			AbsoluteUrl::parse("https://ejemplo.co/b").unwrap()
		);
	}
}
