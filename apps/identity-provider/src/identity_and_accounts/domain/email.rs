//! Correo de la cuenta (BR-002, sección 12): hasta 254 caracteres, único sin
//! distinguir mayúsculas.

use super::error::FieldRule;

/// Máximo de caracteres del correo (sección 12).
pub const MAX_EMAIL_CHARS: usize = 254;
const MAX_LOCAL_CHARS: usize = 64;
const MAX_LABEL_CHARS: usize = 63;
/// Caracteres permitidos en la parte local además de letras y dígitos
/// (RFC 5322 `atext`).
const LOCAL_SPECIALS: &str = "!#$%&'*+/=?^_`{|}~-";

/// Correo normalizado: sin espacios en los extremos y en minúsculas, de modo
/// que dos correos que solo difieren en mayúsculas son iguales.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Email(String);

impl Email {
	/// Valida y normaliza. Solo se admiten direcciones ASCII.
	pub fn parse(raw: &str) -> Result<Self, FieldRule> {
		let trimmed = raw.trim();
		if trimmed.is_empty() {
			return Err(FieldRule::Required);
		}
		if trimmed.chars().count() > MAX_EMAIL_CHARS {
			return Err(FieldRule::TooLong);
		}
		if !trimmed.is_ascii() || trimmed.chars().any(|c| c.is_ascii_whitespace()) {
			return Err(FieldRule::InvalidFormat);
		}
		let (local, domain) = trimmed.split_once('@').ok_or(FieldRule::InvalidFormat)?;
		if !valid_local(local) || !valid_domain(domain) {
			return Err(FieldRule::InvalidFormat);
		}
		Ok(Self(trimmed.to_ascii_lowercase()))
	}

	pub fn as_str(&self) -> &str {
		&self.0
	}
}

fn valid_local(local: &str) -> bool {
	!local.is_empty()
		&& local.len() <= MAX_LOCAL_CHARS
		&& !local.starts_with('.')
		&& !local.ends_with('.')
		&& !local.contains("..")
		&& local
			.chars()
			.all(|c| c.is_ascii_alphanumeric() || c == '.' || LOCAL_SPECIALS.contains(c))
}

fn valid_domain(domain: &str) -> bool {
	let labels: Vec<&str> = domain.split('.').collect();
	labels.len() >= 2
		&& labels.iter().all(|label| {
			!label.is_empty()
				&& label.len() <= MAX_LABEL_CHARS
				&& !label.starts_with('-')
				&& !label.ends_with('-')
				&& label.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
		})
}

#[cfg(test)]
mod tests {
	use super::*;

	// US-004: «ana.yimall.co» (sin @) se rechaza
	#[test]
	fn an_address_without_at_sign_is_invalid() {
		assert_eq!(Email::parse("ana.yimall.co"), Err(FieldRule::InvalidFormat));
	}

	// US-004: 255 caracteres se rechazan; 254 se aceptan (límite exacto)
	#[test]
	fn the_length_limit_is_254_characters() {
		// local de 64 + «@» + dominio de tres etiquetas (63 + 63 + `last`) y dos
		// puntos: 64 + 1 + 63 + 1 + 63 + 1 + last = 193 + last.
		let address = |last: usize| {
			format!(
				"{}@{}.{}.{}",
				"a".repeat(64),
				"b".repeat(63),
				"b".repeat(63),
				"b".repeat(last)
			)
		};
		assert_eq!(address(61).chars().count(), 254);
		assert!(Email::parse(&address(61)).is_ok());
		assert_eq!(address(62).chars().count(), 255);
		assert_eq!(Email::parse(&address(62)), Err(FieldRule::TooLong));
	}

	#[test]
	fn an_empty_address_is_required() {
		assert_eq!(Email::parse(""), Err(FieldRule::Required));
		assert_eq!(Email::parse("   "), Err(FieldRule::Required));
	}

	// Sección 12: único sin distinguir mayúsculas → se normaliza a minúsculas
	#[test]
	fn the_address_is_normalized_to_lowercase_and_trimmed() {
		let email = Email::parse("  Ana.Gomez@Yimall.CO ").unwrap();
		assert_eq!(email.as_str(), "ana.gomez@yimall.co");
		assert_eq!(email, Email::parse("ANA.GOMEZ@YIMALL.CO").unwrap());
	}

	#[test]
	fn malformed_addresses_are_rejected() {
		for bad in [
			"@yimall.co",
			"ana@",
			"ana@yimall",
			"ana@@yimall.co",
			"a b@yimall.co",
			".ana@yimall.co",
			"ana.@yimall.co",
			"a..na@yimall.co",
			"ana@-yimall.co",
			"ana@yimall..co",
			"ana@yimall.co.",
			"ánа@yimall.co",
		] {
			assert_eq!(Email::parse(bad), Err(FieldRule::InvalidFormat), "{bad:?}");
		}
	}

	#[test]
	fn plus_addressing_and_subdomains_are_valid() {
		assert!(Email::parse("ana+tienda@mail.yimall.co").is_ok());
	}
}
