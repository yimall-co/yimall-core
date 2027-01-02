//! The QR code of the TOTP enrollment as inline SVG (FR-041). The text key
//! shown next to it is its accessible alternative.

use std::fmt::Write;

use qrcode::{Color, QrCode};

use super::markup::Html;

/// Light modules around the symbol that readers need.
const QUIET_ZONE: usize = 4;
/// Pixels per module.
const SCALE: usize = 4;

/// The dark modules of the code, as the path of an SVG of `side` units with
/// its quiet zone.
pub(in super::super) struct Symbol {
	pub side: usize,
	pub path: String,
}

/// `None` if the text does not fit in a QR code.
pub(in super::super) fn symbol(data: &str) -> Option<Symbol> {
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

/// `None` if the text does not fit in a QR code. The SVG uses presentation
/// attributes only (no styles) and contains nothing of `data` as text.
pub(super) fn svg(data: &str) -> Option<Html> {
	let Symbol { side, path } = symbol(data)?;
	let side = side as u64;
	let pixels = side * SCALE as u64;
	Some(Html::fill(
		"<svg class=\"qr\" xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 {} {}\" \
		 width=\"{}\" height=\"{}\" shape-rendering=\"crispEdges\" role=\"img\" \
		 aria-label=\"Código QR para la app autenticadora\">\
		 <rect width=\"{}\" height=\"{}\" fill=\"#ffffff\"/>\
		 <path fill=\"#000000\" d=\"{}\"/></svg>",
		&[&side, &side, &pixels, &pixels, &side, &side, &path],
	))
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn the_symbol_is_drawn_inline_without_the_data_as_text() {
		let uri = "otpauth://totp/Yimall:ana?secret=JBSWY3DPEHPK3PXP";
		let svg = svg(uri).unwrap().into_string();
		assert!(svg.starts_with("<svg") && svg.ends_with("</svg>"));
		assert!(svg.contains("role=\"img\"") && svg.contains("M4 4h1v1h-1z"));
		assert!(!svg.contains("JBSWY3DPEHPK3PXP") && !svg.contains("style="));
	}

	#[test]
	fn too_much_data_has_no_symbol() {
		assert!(svg(&"a".repeat(5_000)).is_none());
	}
}
