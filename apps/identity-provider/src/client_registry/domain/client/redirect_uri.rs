//! Redirect URIs y sus reglas por `application_type` (BR-016, FR-029…FR-034, D-25).

use url::{Host, Url};

use super::ApplicationType;
use crate::shared_kernel::DomainError;

/// Esquemas que nunca son un destino de redirección legítimo (D-25): su
/// ejecución o lectura en el cliente abriría vectores de XSS o de acceso a
/// archivos locales. Es una defensa extra: OQ-023 sigue abierta.
const DANGEROUS_SCHEMES: [&str; 6] = ["javascript", "data", "file", "vbscript", "about", "blob"];

/// `true` si `scheme` (en minúsculas, como lo normaliza `url`) está en el
/// denylist de D-25.
pub(super) fn is_dangerous_scheme(scheme: &str) -> bool {
	DANGEROUS_SCHEMES.contains(&scheme)
}

/// Redirect URI válida para un `ApplicationType` dado.
///
/// Se conserva el texto original: BR-016 exige coincidencia exacta con lo
/// registrado, y la normalización de `url` lo alteraría.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct RedirectUri(String);

impl RedirectUri {
	/// Reglas:
	/// - debe ser una URI absoluta, sin fragmento y sin comodín (`*`) en
	///   host o ruta (FR-030, FR-031, FR-032);
	/// - `web`: `https` o `http://localhost` (FR-033);
	/// - `native`: `https`, `http` con loopback `127.0.0.1` o `[::1]`, o un
	///   esquema privado, es decir, cualquiera distinto de `http`/`https`
	///   (FR-034, D-8) y fuera del denylist de esquemas peligrosos (D-25).
	pub fn parse(raw: &str, application_type: ApplicationType) -> Result<Self, DomainError> {
		let invalid =
			|reason: &str| DomainError::invalid_redirect_uri(format!("{reason}: {raw:?}"));

		// `Url::parse` recorta espacios en los extremos; aquí se rechazan.
		if raw.chars().any(|c| c.is_whitespace() || c.is_control()) {
			return Err(invalid("no es una URI absoluta válida"));
		}
		let url = Url::parse(raw).map_err(|_| invalid("no es una URI absoluta"))?;

		if raw.contains('#') || url.fragment().is_some() {
			return Err(invalid("no puede contener fragmento"));
		}
		if url.host_str().is_some_and(|host| host.contains('*')) || url.path().contains('*') {
			return Err(invalid("no admite comodines"));
		}

		if is_dangerous_scheme(url.scheme()) {
			return Err(invalid("el esquema no es un destino de redirección seguro"));
		}

		let allowed = match application_type {
			ApplicationType::Web => is_allowed_for_web(&url),
			ApplicationType::Native => is_allowed_for_native(&url),
		};
		if !allowed {
			return Err(invalid(match application_type {
				ApplicationType::Web => "un cliente web exige https o http://localhost",
				ApplicationType::Native => {
					"un cliente nativo exige https, loopback http o esquema privado"
				}
			}));
		}
		Ok(Self(raw.to_owned()))
	}

	/// Rehidrata una URI ya guardada (D-36): solo exige que sea una URI
	/// absoluta sin fragmento, no reaplica las reglas por tipo de
	/// aplicación ni la lista de esquemas peligrosos.
	pub(super) fn restore(raw: &str) -> Result<Self, DomainError> {
		let invalid = || DomainError::invalid_redirect_uri("redirect URI guardada no válida");
		if raw.chars().any(|c| c.is_whitespace() || c.is_control()) || raw.contains('#') {
			return Err(invalid());
		}
		Url::parse(raw).map_err(|_| invalid())?;
		Ok(Self(raw.to_owned()))
	}

	pub fn as_str(&self) -> &str {
		&self.0
	}
}

fn is_allowed_for_web(url: &Url) -> bool {
	match url.scheme() {
		"https" => true,
		"http" => matches!(url.host(), Some(Host::Domain("localhost"))),
		_ => false,
	}
}

fn is_allowed_for_native(url: &Url) -> bool {
	match url.scheme() {
		"https" => true,
		"http" => match url.host() {
			Some(Host::Ipv4(ip)) => ip.octets() == [127, 0, 0, 1],
			Some(Host::Ipv6(ip)) => ip.is_loopback() && ip.segments() == [0, 0, 0, 0, 0, 0, 0, 1],
			_ => false,
		},
		// Esquema privado (D-8): cualquier esquema que no sea http/https.
		_ => true,
	}
}

/// Lista de redirect URIs de un cliente, sin duplicados exactos y en el
/// orden de primera aparición.
///
/// Puede estar vacía: FR-029 (obligatoria con `authorization_code`) depende
/// del grant type y la comprueba el agregado `Client`.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct RedirectUris(Vec<RedirectUri>);

impl RedirectUris {
	pub fn empty() -> Self {
		Self::default()
	}

	/// Valida cada elemento con las reglas del `application_type`.
	pub fn parse<I, S>(raws: I, application_type: ApplicationType) -> Result<Self, DomainError>
	where
		I: IntoIterator<Item = S>,
		S: AsRef<str>,
	{
		let mut uris: Vec<RedirectUri> = Vec::new();
		for raw in raws {
			let uri = RedirectUri::parse(raw.as_ref(), application_type)?;
			if !uris.contains(&uri) {
				uris.push(uri);
			}
		}
		Ok(Self(uris))
	}

	/// Rehidrata las URIs ya guardadas (D-36), sin reaplicar las reglas por
	/// tipo de aplicación.
	pub(super) fn restore<I, S>(raws: I) -> Result<Self, DomainError>
	where
		I: IntoIterator<Item = S>,
		S: AsRef<str>,
	{
		let mut uris: Vec<RedirectUri> = Vec::new();
		for raw in raws {
			let uri = RedirectUri::restore(raw.as_ref())?;
			if !uris.contains(&uri) {
				uris.push(uri);
			}
		}
		Ok(Self(uris))
	}

	pub fn iter(&self) -> std::slice::Iter<'_, RedirectUri> {
		self.0.iter()
	}

	pub fn len(&self) -> usize {
		self.0.len()
	}

	pub fn is_empty(&self) -> bool {
		self.0.is_empty()
	}

	/// Coincidencia exacta (BR-016).
	pub fn contains(&self, raw: &str) -> bool {
		self.0.iter().any(|uri| uri.as_str() == raw)
	}
}

#[cfg(test)]
mod tests {
	use super::*;
	use crate::shared_kernel::ArgumentKind;

	fn assert_invalid(raw: &str, kind: ApplicationType) {
		let error = RedirectUri::parse(raw, kind).expect_err(raw);
		assert_eq!(
			error.argument_kind(),
			Some(ArgumentKind::InvalidRedirectUri),
			"{raw}"
		);
	}

	fn assert_valid(raw: &str, kind: ApplicationType) {
		let uri = RedirectUri::parse(raw, kind).expect(raw);
		assert_eq!(uri.as_str(), raw);
	}

	// BR-016, FR-033: web
	#[test]
	fn web_accepts_https_and_http_localhost() {
		for ok in [
			"https://panel.ejemplo.co/callback",
			"https://panel.ejemplo.co:8443/callback?x=1",
			"http://localhost",
			"http://localhost/cb",
			"http://localhost:3000/cb",
		] {
			assert_valid(ok, ApplicationType::Web);
		}
	}

	#[test]
	fn web_rejects_http_for_other_hosts_and_non_web_schemes() {
		for bad in [
			"http://ejemplo.co/cb",
			"http://127.0.0.1/cb",
			"http://[::1]/cb",
			"http://localhost.evil.co/cb",
			"http://localhost@evil.co/cb",
			"co.trucker.app:/callback",
			"ftp://ejemplo.co/cb",
		] {
			assert_invalid(bad, ApplicationType::Web);
		}
	}

	// BR-016, FR-034: native
	#[test]
	fn native_accepts_https_loopback_and_private_schemes() {
		for ok in [
			"https://app.ejemplo.co/cb",
			"http://127.0.0.1:51004/cb",
			"http://127.0.0.1/cb",
			"http://[::1]:8080/cb",
			"co.trucker.app:/callback",
			"co.trucker.app://callback",
		] {
			assert_valid(ok, ApplicationType::Native);
		}
	}

	#[test]
	fn native_rejects_plain_http_for_non_loopback_hosts() {
		for bad in [
			"http://localhost/cb",
			"http://ejemplo.co/cb",
			"http://127.0.0.2/cb",
			"http://[::2]/cb",
			"http://127.0.0.1.evil.co/cb",
		] {
			assert_invalid(bad, ApplicationType::Native);
		}
	}

	// D-25 (defensa extra sobre OQ-023): esquemas peligrosos en clientes native
	#[test]
	fn native_rejects_dangerous_private_schemes() {
		for bad in [
			"javascript:alert(1)",
			"JavaScript:alert(1)",
			"data:text/html,hola",
			"file:///etc/passwd",
			"vbscript:msgbox(1)",
			"about:blank",
			"blob:https://ejemplo.co/6f1c",
		] {
			assert_invalid(bad, ApplicationType::Native);
		}
	}

	#[test]
	fn native_still_accepts_other_private_schemes() {
		assert_valid("co.trucker.app:/callback", ApplicationType::Native);
		assert_valid("com.ejemplo.dataviewer:/cb", ApplicationType::Native);
	}

	// FR-030
	#[test]
	fn rejects_non_absolute_uris() {
		for kind in [ApplicationType::Web, ApplicationType::Native] {
			for bad in [
				"",
				"/callback",
				"callback",
				"//ejemplo.co/cb",
				"not a uri",
				" https://a.co/cb",
			] {
				assert_invalid(bad, kind);
			}
		}
	}

	// FR-031
	#[test]
	fn rejects_fragments_even_empty_ones() {
		for kind in [ApplicationType::Web, ApplicationType::Native] {
			assert_invalid("https://ejemplo.co/cb#frag", kind);
			assert_invalid("https://ejemplo.co/cb#", kind);
		}
		assert_invalid("co.trucker.app:/callback#x", ApplicationType::Native);
	}

	// FR-032
	#[test]
	fn rejects_wildcards_in_host_or_path() {
		for kind in [ApplicationType::Web, ApplicationType::Native] {
			assert_invalid("https://*.ejemplo.co/cb", kind);
			assert_invalid("https://ejemplo.co/*", kind);
			assert_invalid("https://ejemplo.co/a/*/cb", kind);
		}
		assert_invalid("co.trucker.*:/callback", ApplicationType::Native);
		assert_invalid("co.trucker.app:/call*", ApplicationType::Native);
	}

	#[test]
	fn keeps_the_original_text_for_exact_matching() {
		// `url` normalizaría esto; BR-016 exige coincidencia exacta con lo registrado.
		let uri = RedirectUri::parse("https://ejemplo.co", ApplicationType::Web).unwrap();
		assert_eq!(uri.as_str(), "https://ejemplo.co");
	}

	#[test]
	fn collection_validates_every_item_with_the_application_type() {
		let uris = RedirectUris::parse(
			["https://a.co/cb", "http://localhost:3000/cb"],
			ApplicationType::Web,
		)
		.unwrap();
		assert_eq!(uris.len(), 2);
		assert!(!uris.is_empty());
		assert!(uris.contains("https://a.co/cb"));
		assert!(!uris.contains("https://a.co/other"));

		let error =
			RedirectUris::parse(["https://a.co/cb", "http://a.co/cb"], ApplicationType::Web)
				.expect_err("la segunda no es válida");
		assert_eq!(
			error.argument_kind(),
			Some(ArgumentKind::InvalidRedirectUri)
		);
	}

	#[test]
	fn collection_may_be_empty_and_the_aggregate_decides_if_that_is_allowed() {
		// FR-029 depende del grant type, regla de T2.
		let uris = RedirectUris::parse(Vec::<String>::new(), ApplicationType::Web).unwrap();
		assert!(uris.is_empty());
		assert_eq!(RedirectUris::empty(), uris);
	}

	#[test]
	fn collection_drops_exact_duplicates_keeping_first_occurrence_order() {
		let uris = RedirectUris::parse(
			["https://b.co/cb", "https://a.co/cb", "https://b.co/cb"],
			ApplicationType::Web,
		)
		.unwrap();
		let listed: Vec<&str> = uris.iter().map(RedirectUri::as_str).collect();
		assert_eq!(listed, ["https://b.co/cb", "https://a.co/cb"]);
	}
}
