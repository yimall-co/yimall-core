//! Contexto de la solicitud que origina un hecho auditable (FR-074,
//! decisión 15 del ODD): IP y navegador, ambos opcionales. Quien llama los
//! pasa; ausentes, el evento de auditoría va sin ellos y marcado como
//! ausente (FR-105).

use std::fmt;

use super::source_ip::SourceIp;

/// Máximo de caracteres del navegador que se conserva.
pub const MAX_USER_AGENT_CHARS: usize = 256;

/// `User-Agent` saneado: sin caracteres de control ni de formato (saltos de
/// línea, bidireccionales, de ancho cero…), recortado y acotado a
/// [`MAX_USER_AGENT_CHARS`]. Un valor que queda vacío no existe.
#[derive(Clone, PartialEq, Eq)]
pub struct UserAgent(String);

impl UserAgent {
	/// El navegador saneado, o `None` si no queda nada tras sanear.
	pub fn sanitize(raw: &str) -> Option<Self> {
		let cleaned: String = raw
			.chars()
			.filter(|c| !c.is_control() && !is_format_char(*c))
			.collect();
		let bounded: String = cleaned.trim().chars().take(MAX_USER_AGENT_CHARS).collect();
		let bounded = bounded.trim_end().to_owned();
		(!bounded.is_empty()).then_some(Self(bounded))
	}

	/// Rehidratación de un valor guardado (ya saneado al guardarlo): solo se
	/// comprueba la forma.
	pub fn restore(raw: &str) -> Option<Self> {
		let valid = !raw.is_empty()
			&& raw.chars().count() <= MAX_USER_AGENT_CHARS
			&& !raw.chars().any(|c| c.is_control() || is_format_char(c));
		valid.then(|| Self(raw.to_owned()))
	}

	pub fn as_str(&self) -> &str {
		&self.0
	}
}

impl fmt::Debug for UserAgent {
	fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
		// Texto que controla el cliente: no va a logs ni a trazas.
		f.write_str("UserAgent(<redacted>)")
	}
}

/// Caracteres invisibles de formato (marcas bidireccionales, ancho cero,
/// separadores de línea y de párrafo) que pueden falsear lo que se muestra.
fn is_format_char(c: char) -> bool {
	matches!(
		c,
		'\u{00AD}'
			| '\u{061C}'
			| '\u{180E}'
			| '\u{200B}'..='\u{200F}'
			| '\u{2028}'..='\u{202E}'
			| '\u{2060}'..='\u{206F}'
			| '\u{FEFF}'
			| '\u{FFF9}'..='\u{FFFB}'
	)
}

/// IP y navegador de quien origina el hecho. Vacío es válido.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RequestContext {
	ip: Option<SourceIp>,
	user_agent: Option<UserAgent>,
}

impl RequestContext {
	/// Sin IP ni navegador (llamadas internas o de otros contextos).
	pub fn none() -> Self {
		Self::default()
	}

	pub fn with_ip(mut self, ip: SourceIp) -> Self {
		self.ip = Some(ip);
		self
	}

	/// Navegador tal como llegó de la cabecera: se sanea y se acota.
	pub fn with_user_agent(mut self, raw: &str) -> Self {
		self.user_agent = UserAgent::sanitize(raw);
		self
	}

	pub fn ip(&self) -> Option<SourceIp> {
		self.ip
	}

	pub fn user_agent(&self) -> Option<&UserAgent> {
		self.user_agent.as_ref()
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn control_and_format_characters_are_removed() {
		let ua =
			UserAgent::sanitize("Mozilla/5.0\r\nX-Inject: 1\t(\u{202E}evil\u{200B})\u{0}").unwrap();
		assert_eq!(ua.as_str(), "Mozilla/5.0X-Inject: 1(evil)");
	}

	#[test]
	fn the_value_is_trimmed_and_bounded_to_256_characters() {
		let long = format!("  {}  ", "é".repeat(400));
		let ua = UserAgent::sanitize(&long).unwrap();
		assert_eq!(ua.as_str().chars().count(), MAX_USER_AGENT_CHARS);
		let exact = "a".repeat(MAX_USER_AGENT_CHARS);
		assert_eq!(UserAgent::sanitize(&exact).unwrap().as_str(), exact);
		let over = "a".repeat(MAX_USER_AGENT_CHARS + 1);
		assert_eq!(UserAgent::sanitize(&over).unwrap().as_str(), exact);
	}

	#[test]
	fn nothing_left_after_sanitizing_means_absent() {
		for raw in ["", "   ", "\r\n\t", "\u{200B}\u{202E}"] {
			assert!(UserAgent::sanitize(raw).is_none(), "{raw:?}");
		}
		assert!(
			RequestContext::none()
				.with_user_agent("\n")
				.user_agent()
				.is_none()
		);
	}

	#[test]
	fn restore_only_accepts_clean_bounded_values() {
		assert!(UserAgent::restore("Mozilla/5.0").is_some());
		assert!(UserAgent::restore("").is_none());
		assert!(UserAgent::restore("a\nb").is_none());
		assert!(UserAgent::restore(&"a".repeat(257)).is_none());
	}

	#[test]
	fn the_context_keeps_the_ip_and_the_sanitized_agent() {
		let ip = SourceIp::new("203.0.113.7".parse().unwrap());
		let ctx = RequestContext::none()
			.with_ip(ip)
			.with_user_agent(" curl/8 ");
		assert_eq!(ctx.ip(), Some(ip));
		assert_eq!(ctx.user_agent().unwrap().as_str(), "curl/8");
		assert_eq!(RequestContext::none().ip(), None);
	}
}
