//! Proxies de los que se acepta la IP del cliente (BR-029).

use std::net::IpAddr;

/// Una dirección o un rango `dirección/prefijo`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Network {
	base: IpAddr,
	prefix: u8,
}

impl Network {
	fn parse(text: &str) -> Option<Self> {
		let (address, prefix) = match text.split_once('/') {
			Some((address, prefix)) => (address, Some(prefix)),
			None => (text, None),
		};
		let base: IpAddr = address.parse().ok()?;
		// Una IPv4 escrita como IPv6 nunca coincidiría con la canónica.
		if base.to_canonical() != base {
			return None;
		}
		let widest = if base.is_ipv4() { 32 } else { 128 };
		let prefix = match prefix {
			Some(prefix) => prefix.parse().ok().filter(|bits| *bits <= widest)?,
			None => widest,
		};
		Some(Self { base, prefix })
	}

	fn contains(&self, ip: IpAddr) -> bool {
		match (self.base, ip) {
			(IpAddr::V4(base), IpAddr::V4(ip)) => {
				let mask = u32::MAX
					.checked_shl(32 - u32::from(self.prefix))
					.unwrap_or(0);
				base.to_bits() & mask == ip.to_bits() & mask
			}
			(IpAddr::V6(base), IpAddr::V6(ip)) => {
				let mask = u128::MAX
					.checked_shl(128 - u32::from(self.prefix))
					.unwrap_or(0);
				base.to_bits() & mask == ip.to_bits() & mask
			}
			_ => false,
		}
	}
}

/// Por omisión no hay ninguno: la cabecera se ignora siempre (FR-089).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TrustedProxies(Vec<Network>);

impl TrustedProxies {
	/// Direcciones o rangos separados por comas; `None` si alguno no es válido
	/// o no hay ninguno.
	pub fn parse(list: &str) -> Option<Self> {
		list.split(',')
			.map(|entry| Network::parse(entry.trim()))
			.collect::<Option<Vec<_>>>()
			.map(Self)
	}

	/// Un socket dual presenta las IPv4 como IPv6: se compara la canónica.
	pub fn trusts(&self, peer: IpAddr) -> bool {
		let peer = peer.to_canonical();
		self.0.iter().any(|network| network.contains(peer))
	}
}
