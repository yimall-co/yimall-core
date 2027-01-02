//! The QR code of the TOTP enrollment (FR-041), as the path that the interface
//! draws. The text key next to it is its accessible alternative.

use std::fmt::Write;

use qrcode::{Color, QrCode};

/// Light modules around the symbol that readers need.
const QUIET_ZONE: usize = 4;

/// The dark modules of the code, as the path of an SVG of `side` units with
/// its quiet zone.
pub(super) struct Symbol {
	pub side: usize,
	pub path: String,
}

/// `None` if the text does not fit in a QR code.
pub(super) fn symbol(data: &str) -> Option<Symbol> {
	let code = QrCode::new(data.as_bytes()).ok()?;
	let width = code.width();
	let mut path = String::new();
	for (index, color) in code.to_colors().into_iter().enumerate() {
		if color == Color::Dark {
			let (x, y) = (index % width + QUIET_ZONE, index / width + QUIET_ZONE);
			let _ = write!(path, "M{x} {y}h1v1h-1z");
		}
	}
	Some(Symbol {
		side: width + 2 * QUIET_ZONE,
		path,
	})
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn the_symbol_keeps_its_quiet_zone() {
		let uri = "otpauth://totp/Yimall:ana?secret=JBSWY3DPEHPK3PXP";
		let symbol = symbol(uri).unwrap();
		assert!(symbol.path.starts_with("M4 4h1v1h-1z"));
		assert!(symbol.side > 2 * QUIET_ZONE);
	}

	#[test]
	fn too_much_data_has_no_symbol() {
		assert!(symbol(&"a".repeat(5_000)).is_none());
	}
}
