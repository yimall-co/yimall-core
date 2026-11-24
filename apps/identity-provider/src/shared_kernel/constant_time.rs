//! Comparación de bytes en tiempo constante, hecha a mano (sin crates).

use std::hint::black_box;

/// Compara dos secuencias de bytes sin cortocircuitar en el primer byte
/// distinto, para no filtrar por temporización dónde difieren.
///
/// La longitud sí se compara de entrada: los hashes que se comparan tienen
/// ancho fijo, así que su longitud no es un dato secreto.
pub fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
	if a.len() != b.len() {
		return false;
	}
	let diff = a
		.iter()
		.zip(b.iter())
		.fold(0u8, |acc, (left, right)| acc | (left ^ right));
	// `black_box` impide que el compilador convierta el acumulado en un
	// cortocircuito.
	black_box(diff) == 0
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn equal_slices_match() {
		assert!(constant_time_eq(b"abcdef", b"abcdef"));
		assert!(constant_time_eq(b"", b""));
	}

	#[test]
	fn a_difference_in_any_position_does_not_match() {
		assert!(!constant_time_eq(b"abcdef", b"abcdeg"));
		assert!(!constant_time_eq(b"abcdef", b"zbcdef"));
		assert!(!constant_time_eq(b"abcdef", b"abXdef"));
	}

	#[test]
	fn different_lengths_do_not_match() {
		assert!(!constant_time_eq(b"abc", b"abcd"));
		assert!(!constant_time_eq(b"", b"a"));
	}
}
