//! IP de origen de un autorregistro (BR-007, decisión 4 del ODD).

use std::fmt;
use std::net::{IpAddr, SocketAddr};

/// IP del socket, normalizada: una IPv4 mapeada en IPv6 (`::ffff:a.b.c.d`)
/// cuenta como la IPv4; una IPv6 se cuenta por su dirección completa (/128),
/// igual que en `audit-and-security`.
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
	}

	#[test]
	fn ipv6_addresses_are_counted_individually() {
		assert_ne!(ip("2001:db8::1"), ip("2001:db8::2"));
		assert_eq!(ip("2001:db8::1").to_string(), "2001:db8::1");
	}

	#[test]
	fn the_port_is_ignored() {
		let a = SourceIp::from_socket("203.0.113.7:1000".parse().unwrap());
		let b = SourceIp::from_socket("203.0.113.7:2000".parse().unwrap());
		assert_eq!(a, b);
	}
}
