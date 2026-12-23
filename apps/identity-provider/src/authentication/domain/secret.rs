//! Secret text: codes and links. It is wiped from memory on drop and neither
//! `Debug` nor `Display` ever reveals the content (NFR-007).

use std::fmt;

use zeroize::Zeroizing;

#[derive(Clone)]
pub struct SecretText(Zeroizing<String>);

impl SecretText {
	pub fn new(value: impl Into<String>) -> Self {
		Self(Zeroizing::new(value.into()))
	}

	/// The only access to the content; the caller must not log it.
	pub fn expose(&self) -> &str {
		&self.0
	}
}

impl fmt::Debug for SecretText {
	fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
		f.write_str("<redacted>")
	}
}

impl fmt::Display for SecretText {
	fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
		f.write_str("<redacted>")
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn debug_and_display_never_reveal_the_content() {
		let secret = SecretText::new("493027");
		assert_eq!(format!("{secret:?}"), "<redacted>");
		assert_eq!(format!("{secret}"), "<redacted>");
		assert_eq!(secret.expose(), "493027");
	}
}
