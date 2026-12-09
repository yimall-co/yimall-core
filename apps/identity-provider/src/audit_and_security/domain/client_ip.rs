//! IP de origen de un evento.

use std::net::IpAddr;

use super::InvalidValue;

/// IP del evento, normalizada: una IPv4 mapeada en IPv6 (`::ffff:a.b.c.d`)
/// se guarda como IPv4 (decisión 4).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ClientIp(IpAddr);

impl ClientIp {
	pub fn new(ip: IpAddr) -> Self {
		match ip {
			IpAddr::V6(v6) => Self(v6.to_ipv4_mapped().map_or(IpAddr::V6(v6), IpAddr::V4)),
			v4 => Self(v4),
		}
	}

	pub fn parse(raw: &str) -> Result<Self, InvalidValue> {
		raw.parse::<IpAddr>()
			.map(Self::new)
			.map_err(|_| InvalidValue::new("ip"))
	}

	pub fn addr(&self) -> IpAddr {
		self.0
	}
}

impl std::fmt::Display for ClientIp {
	fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
		self.0.fmt(f)
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn parses_v4_and_v6_and_renders_them_back() {
		for raw in ["203.0.113.7", "2001:db8::1"] {
			assert_eq!(ClientIp::parse(raw).unwrap().to_string(), raw);
		}
	}

	#[test]
	fn an_ipv4_mapped_address_is_normalized_to_ipv4() {
		assert_eq!(
			ClientIp::parse("::ffff:203.0.113.7").unwrap(),
			ClientIp::parse("203.0.113.7").unwrap()
		);
	}

	#[test]
	fn rejects_text_that_is_not_an_ip() {
		for bad in ["", "999.1.1.1", "ayer", "203.0.113.7/24", "1.2.3.4 "] {
			assert!(ClientIp::parse(bad).is_err(), "{bad:?}");
		}
	}
}
