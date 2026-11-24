//! Clasificación de direcciones IP para la defensa SSRF (D-20).

use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};

/// `true` si la dirección no es un destino público legítimo para consultar
/// un `jwks_uri`: sin especificar, loopback, privada, link-local, CGNAT,
/// ULA, multicast, documentación, reservada o una forma IPv6 que embebe una
/// IPv4 prohibida (mapeada, compatible, NAT64, 6to4).
pub(super) fn is_forbidden_address(ip: IpAddr) -> bool {
	match ip {
		IpAddr::V4(v4) => is_forbidden_v4(v4),
		IpAddr::V6(v6) => is_forbidden_v6(v6),
	}
}

fn is_forbidden_v4(ip: Ipv4Addr) -> bool {
	let [a, b, c, _] = ip.octets();
	ip.is_unspecified()
		|| ip.is_loopback()
		|| ip.is_private()
		|| ip.is_link_local()
		|| ip.is_broadcast()
		|| ip.is_multicast()
		// 0.0.0.0/8 ("esta red").
		|| a == 0
		// 100.64.0.0/10: espacio compartido de CGNAT (RFC 6598).
		|| (a == 100 && (64..=127).contains(&b))
		// 192.0.0.0/24: asignaciones del protocolo IETF.
		|| (a == 192 && b == 0 && c == 0)
		// 192.0.2.0/24, 198.51.100.0/24 y 203.0.113.0/24: documentación.
		|| (a == 192 && b == 0 && c == 2)
		|| (a == 198 && b == 51 && c == 100)
		|| (a == 203 && b == 0 && c == 113)
		// 198.18.0.0/15: pruebas de rendimiento.
		|| (a == 198 && (b == 18 || b == 19))
		// 240.0.0.0/4: reservadas.
		|| a >= 240
}

fn is_forbidden_v6(ip: Ipv6Addr) -> bool {
	let segments = ip.segments();
	let [s0, s1, ..] = segments;
	if ip.is_unspecified() || ip.is_loopback() || ip.is_multicast() {
		return true;
	}
	// ::ffff:a.b.c.d (mapeada), ::a.b.c.d (compatible, obsoleta) y
	// 64:ff9b::a.b.c.d (NAT64) llevan una IPv4 en los últimos 32 bits.
	let embedded_v4 = || {
		let [.., hi, lo] = segments;
		let [hi_a, hi_b] = hi.to_be_bytes();
		let [lo_a, lo_b] = lo.to_be_bytes();
		Ipv4Addr::new(hi_a, hi_b, lo_a, lo_b)
	};
	let prefix_is_zero = segments[..5].iter().all(|segment| *segment == 0);
	if prefix_is_zero && (segments[5] == 0xffff || segments[5] == 0) {
		return segments[5] == 0 || is_forbidden_v4(embedded_v4());
	}
	if s0 == 0x0064 && s1 == 0xff9b && segments[2..6].iter().all(|segment| *segment == 0) {
		return is_forbidden_v4(embedded_v4());
	}
	// 2002::/16 (6to4): la IPv4 va en los bits 16–47.
	if s0 == 0x2002 {
		let [a, b] = segments[1].to_be_bytes();
		let [c, d] = segments[2].to_be_bytes();
		return is_forbidden_v4(Ipv4Addr::new(a, b, c, d));
	}
	// fc00::/7 (ULA), fe80::/10 (link-local), fec0::/10 (site-local, obsoleta).
	(s0 & 0xfe00) == 0xfc00
		|| (s0 & 0xffc0) == 0xfe80
		|| (s0 & 0xffc0) == 0xfec0
		// 2001:db8::/32 (documentación) y 2001::/32 (Teredo).
		|| (s0 == 0x2001 && (s1 == 0x0db8 || s1 == 0))
}
