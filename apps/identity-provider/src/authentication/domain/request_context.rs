//! Context of the request that originates a fact: client IP and sanitized
//! user agent, both optional. Same semantics as in `identity-and-accounts`
//! (own copy, ADR-002).

use std::fmt;
use std::net::{IpAddr, SocketAddr};

/// Maximum characters of the user agent that are kept (section 12).
pub const MAX_USER_AGENT_CHARS: usize = 256;

/// Socket IP, normalized: an IPv4 mapped into IPv6 counts as the IPv4; an
/// IPv6 is kept as its complete address.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct SourceIp(IpAddr);

impl SourceIp {
	pub fn new(ip: IpAddr) -> Self {
		match ip {
			IpAddr::V6(v6) => Self(v6.to_ipv4_mapped().map_or(IpAddr::V6(v6), IpAddr::V4)),
			v4 => Self(v4),
		}
	}

	pub fn from_socket(addr: SocketAddr) -> Self {
		Self::new(addr.ip())
	}

	pub fn addr(&self) -> IpAddr {
		self.0
	}
}

impl fmt::Display for SourceIp {
	fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
		self.0.fmt(f)
	}
}

/// `User-Agent` sanitized: no control or format characters, trimmed and bounded
/// to [`MAX_USER_AGENT_CHARS`]. A value that ends up empty does not exist.
#[derive(Clone, PartialEq, Eq)]
pub struct UserAgent(String);

impl UserAgent {
	/// The sanitized user agent, or `None` if nothing is left.
	pub fn sanitize(raw: &str) -> Option<Self> {
		let cleaned: String = raw
			.chars()
			.filter(|c| !c.is_control() && !is_format_char(*c))
			.collect();
		let bounded: String = cleaned.trim().chars().take(MAX_USER_AGENT_CHARS).collect();
		let bounded = bounded.trim_end().to_owned();
		(!bounded.is_empty()).then_some(Self(bounded))
	}

	/// Rehydrates a stored value (already sanitized): only the shape is checked.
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
		// Client-controlled text: it does not go to logs or traces.
		f.write_str("UserAgent(<redacted>)")
	}
}

/// Invisible format characters (bidirectional marks, zero width, line and
/// paragraph separators) that can fake what is displayed.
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

/// IP and user agent of whoever originates the fact. Empty is valid.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RequestContext {
	ip: Option<SourceIp>,
	user_agent: Option<UserAgent>,
}

impl RequestContext {
	/// Without IP or user agent (internal calls or calls from other contexts).
	pub fn none() -> Self {
		Self::default()
	}

	pub fn with_ip(mut self, ip: SourceIp) -> Self {
		self.ip = Some(ip);
		self
	}

	/// User agent as it came from the header: sanitized and bounded.
	pub fn with_user_agent(mut self, raw: &str) -> Self {
		self.user_agent = UserAgent::sanitize(raw);
		self
	}

	/// Rehydration of an already sanitized stored user agent.
	pub fn restored(ip: Option<SourceIp>, user_agent: Option<UserAgent>) -> Self {
		Self { ip, user_agent }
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

	fn ip(raw: &str) -> SourceIp {
		SourceIp::new(raw.parse().unwrap())
	}

	#[test]
	fn an_ipv4_mapped_address_counts_as_the_ipv4() {
		assert_eq!(ip("::ffff:203.0.113.7"), ip("203.0.113.7"));
		assert_eq!(ip("::ffff:203.0.113.7").to_string(), "203.0.113.7");
		assert_ne!(ip("2001:db8::1"), ip("2001:db8::2"));
		let a = SourceIp::from_socket("203.0.113.7:1000".parse().unwrap());
		let b = SourceIp::from_socket("203.0.113.7:2000".parse().unwrap());
		assert_eq!(a, b);
	}

	#[test]
	fn control_and_format_characters_are_removed() {
		let ua =
			UserAgent::sanitize("Mozilla/5.0\r\nX-Inject: 1\t(\u{202E}evil\u{200B})\u{0}").unwrap();
		assert_eq!(ua.as_str(), "Mozilla/5.0X-Inject: 1(evil)");
	}

	#[test]
	fn the_value_is_trimmed_and_bounded_to_256_characters() {
		let long = format!("  {}  ", "é".repeat(400));
		assert_eq!(
			UserAgent::sanitize(&long).unwrap().as_str().chars().count(),
			MAX_USER_AGENT_CHARS
		);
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
	fn the_context_keeps_the_ip_and_the_sanitized_agent_and_redacts_debug() {
		let source = ip("203.0.113.7");
		let ctx = RequestContext::none()
			.with_ip(source)
			.with_user_agent(" curl/8 ");
		assert_eq!(ctx.ip(), Some(source));
		assert_eq!(ctx.user_agent().unwrap().as_str(), "curl/8");
		assert_eq!(RequestContext::none().ip(), None);
		assert!(!format!("{ctx:?}").contains("curl"));
	}
}
