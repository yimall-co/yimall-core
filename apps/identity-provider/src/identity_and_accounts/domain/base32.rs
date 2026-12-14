//! Base32 de la RFC 4648 (alfabeto `A-Z2-7`, **sin relleno**), a mano y sin
//! dependencias. Sirve al secreto TOTP (URI `otpauth://`) y a los códigos de
//! respaldo.

pub(super) const ALPHABET: &[u8; 32] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZ234567";

/// Codifica sin relleno `=`.
pub fn encode(bytes: &[u8]) -> String {
	let mut out = String::with_capacity(bytes.len().div_ceil(5) * 8);
	let mut buffer: u32 = 0;
	let mut bits: u32 = 0;
	for byte in bytes {
		buffer = (buffer << 8) | u32::from(*byte);
		bits += 8;
		while bits >= 5 {
			bits -= 5;
			out.push(char::from(ALPHABET[((buffer >> bits) & 0x1f) as usize]));
		}
		buffer &= (1 << bits) - 1;
	}
	if bits > 0 {
		out.push(char::from(
			ALPHABET[((buffer << (5 - bits)) & 0x1f) as usize],
		));
	}
	out
}

/// Decodifica base32 sin relleno (se tolera el relleno `=` final y las
/// minúsculas). Rechaza símbolos fuera del alfabeto, longitudes imposibles y
/// bits sobrantes distintos de cero (forma no canónica).
pub fn decode(text: &str) -> Option<Vec<u8>> {
	let symbols = text.trim_end_matches('=').as_bytes();
	// Con 1, 3 o 6 símbolos sobrantes en el último bloque no hay bytes
	// enteros que los expliquen.
	if matches!(symbols.len() % 8, 1 | 3 | 6) {
		return None;
	}
	let mut out = Vec::with_capacity(symbols.len() * 5 / 8);
	let mut buffer: u32 = 0;
	let mut bits: u32 = 0;
	for symbol in symbols {
		let value = match symbol {
			b'A'..=b'Z' => symbol - b'A',
			b'a'..=b'z' => symbol - b'a',
			b'2'..=b'7' => symbol - b'2' + 26,
			_ => return None,
		};
		buffer = (buffer << 5) | u32::from(value);
		bits += 5;
		if bits >= 8 {
			bits -= 8;
			out.push(u8::try_from((buffer >> bits) & 0xff).ok()?);
			buffer &= (1 << bits) - 1;
		}
	}
	// Forma canónica: los bits sobrantes son cero.
	(buffer == 0).then_some(out)
}

#[cfg(test)]
mod tests {
	use super::*;

	// Vectores de la RFC 4648, sección 10 (sin el relleno).
	const VECTORS: [(&str, &str); 7] = [
		("", ""),
		("f", "MY"),
		("fo", "MZXQ"),
		("foo", "MZXW6"),
		("foob", "MZXW6YQ"),
		("fooba", "MZXW6YTB"),
		("foobar", "MZXW6YTBOI"),
	];

	#[test]
	fn encodes_the_rfc_4648_vectors_without_padding() {
		for (plain, encoded) in VECTORS {
			assert_eq!(encode(plain.as_bytes()), encoded, "{plain:?}");
		}
	}

	#[test]
	fn decodes_the_rfc_4648_vectors() {
		for (plain, encoded) in VECTORS {
			assert_eq!(decode(encoded).unwrap(), plain.as_bytes(), "{encoded:?}");
		}
	}

	#[test]
	fn tolerates_lowercase_and_trailing_padding() {
		assert_eq!(decode("mzxw6ytboi").unwrap(), b"foobar");
		assert_eq!(decode("MZXW6===").unwrap(), b"foo");
		assert_eq!(decode("MY======").unwrap(), b"f");
	}

	#[test]
	fn rejects_symbols_outside_the_alphabet_and_impossible_lengths() {
		for bad in [
			"MZXW1", "MZXW6!", "MZ XW6", "M", "MZX", "MZXW6Y", "=MY", "MY=A",
		] {
			assert!(decode(bad).is_none(), "{bad:?}");
		}
	}

	#[test]
	fn rejects_non_canonical_trailing_bits() {
		// «MZ» sería «f» con los bits sobrantes en cero; «MX» los lleva a uno.
		assert!(decode("MX").is_none());
		assert!(decode("MY").is_some());
	}

	#[test]
	fn round_trips_every_byte_value_and_length() {
		let data: Vec<u8> = (0..=255).collect();
		for len in 0..data.len() {
			assert_eq!(decode(&encode(&data[..len])).unwrap(), &data[..len]);
		}
	}
}
