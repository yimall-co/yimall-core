//! Contraseña candidata, política de contraseñas y hash almacenado
//! (BR-013, BR-026, FR-029; BR-010 de `authentication`).

use std::fmt;

use thiserror::Error;

use super::error::{PasswordRejection, PasswordRule};
use super::secret::SecretText;

pub const MIN_PASSWORD_CHARS: usize = 8;
pub const MAX_PASSWORD_CHARS: usize = 64;

/// Contraseña en claro que se evalúa, guarda o verifica. Se borra de la
/// memoria al soltarla y su `Debug` está redactado.
#[derive(Debug, Clone)]
pub struct CandidatePassword(SecretText);

impl CandidatePassword {
	/// Constructor de negocio: aplica las reglas estáticas de la política
	/// (longitud, mayúscula, minúscula, número y símbolo) y devuelve **todas**
	/// las incumplidas. La comprobación de contraseñas filtradas depende de un
	/// puerto externo y la hace la capa de aplicación.
	pub fn validate(raw: &str) -> Result<Self, PasswordRejection> {
		let mut rules = Vec::new();
		let length = raw.chars().count();
		if !(MIN_PASSWORD_CHARS..=MAX_PASSWORD_CHARS).contains(&length) {
			rules.push(PasswordRule::Length);
		}
		if !raw.chars().any(char::is_uppercase) {
			rules.push(PasswordRule::MissingUppercase);
		}
		if !raw.chars().any(char::is_lowercase) {
			rules.push(PasswordRule::MissingLowercase);
		}
		if !raw.chars().any(|c| c.is_ascii_digit()) {
			rules.push(PasswordRule::MissingDigit);
		}
		if !raw.chars().any(is_symbol) {
			rules.push(PasswordRule::MissingSymbol);
		}
		if rules.is_empty() {
			Ok(Self(SecretText::new(raw)))
		} else {
			Err(PasswordRejection::new(rules))
		}
	}

	/// Candidata **sin** aplicar la política, solo para verificar una
	/// contraseña ya guardada: una credencial anterior a una política más
	/// estricta debe poder seguir verificándose.
	pub fn for_verification(raw: &str) -> Self {
		Self(SecretText::new(raw))
	}

	/// Único acceso al contenido (lo usa el hasher y la lista de filtradas).
	pub fn expose(&self) -> &str {
		self.0.expose()
	}
}

/// Símbolo: ni letra, ni número, ni espacio, ni carácter de control.
fn is_symbol(c: char) -> bool {
	!c.is_alphanumeric() && !c.is_whitespace() && !c.is_control()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
#[error("el hash de la contraseña no tiene el formato PHC de Argon2id")]
pub struct InvalidPasswordHash;

/// Hash Argon2id de una contraseña en formato PHC (BR-026). Su `Debug` está
/// redactado y no implementa `Display`.
#[derive(Clone, PartialEq, Eq)]
pub struct PasswordHash(String);

impl PasswordHash {
	/// Rehidrata un hash guardado o recién calculado por un
	/// `PasswordHasher`: comprueba solo la forma (`$argon2id$…`).
	pub fn restore(phc: &str) -> Result<Self, InvalidPasswordHash> {
		let valid = phc.starts_with("$argon2id$")
			&& phc.len() <= 512
			&& phc.chars().all(|c| c.is_ascii_graphic());
		valid
			.then(|| Self(phc.to_owned()))
			.ok_or(InvalidPasswordHash)
	}

	/// Cadena PHC, para persistirla o verificarla.
	pub fn as_phc(&self) -> &str {
		&self.0
	}
}

impl fmt::Debug for PasswordHash {
	fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
		f.write_str("PasswordHash(<redacted>)")
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	fn rules_of(raw: &str) -> Vec<PasswordRule> {
		CandidatePassword::validate(raw)
			.expect_err("debía incumplir")
			.rules()
			.to_vec()
	}

	// US-004: «Ab#1» incumple la longitud; «camion#2026» falta mayúscula;
	// «Camion2026» falta símbolo
	#[test]
	fn each_policy_rule_is_reported() {
		assert_eq!(rules_of("Ab#1"), vec![PasswordRule::Length]);
		assert_eq!(
			rules_of("camion#2026"),
			vec![PasswordRule::MissingUppercase]
		);
		assert_eq!(rules_of("Camion2026"), vec![PasswordRule::MissingSymbol]);
		assert_eq!(
			rules_of("CAMION#2026"),
			vec![PasswordRule::MissingLowercase]
		);
		assert_eq!(rules_of("Camion#xxxx"), vec![PasswordRule::MissingDigit]);
	}

	// FR-029: se indican todas las reglas incumplidas
	#[test]
	fn all_broken_rules_are_reported_together() {
		assert_eq!(
			rules_of("abc"),
			vec![
				PasswordRule::Length,
				PasswordRule::MissingUppercase,
				PasswordRule::MissingDigit,
				PasswordRule::MissingSymbol
			]
		);
		assert_eq!(rules_of("").len(), 5);
	}

	#[test]
	fn the_length_bounds_are_8_and_64_characters() {
		let pad = |n: usize| format!("Aa1#{}", "x".repeat(n - 4));
		assert!(CandidatePassword::validate(&pad(8)).is_ok());
		assert!(CandidatePassword::validate(&pad(64)).is_ok());
		assert_eq!(rules_of(&pad(7)), vec![PasswordRule::Length]);
		assert_eq!(rules_of(&pad(65)), vec![PasswordRule::Length]);
	}

	#[test]
	fn length_counts_characters_not_bytes() {
		// 8 caracteres, 11 bytes
		assert!(CandidatePassword::validate("Ñandú#12").is_ok());
	}

	#[test]
	fn a_space_is_not_a_symbol() {
		assert_eq!(rules_of("Camion 2026"), vec![PasswordRule::MissingSymbol]);
	}

	#[test]
	fn the_candidate_and_the_hash_never_reveal_their_content() {
		let candidate = CandidatePassword::validate("Camion#2026").unwrap();
		assert!(!format!("{candidate:?}").contains("Camion"));
		let hash =
			PasswordHash::restore("$argon2id$v=19$m=19456,t=2,p=1$c2FsdHNhbHQ$aGFzaA").unwrap();
		assert!(!format!("{hash:?}").contains("argon2id"));
		assert!(!format!("{hash:?}").contains("aGFzaA"));
	}

	#[test]
	fn restore_accepts_only_argon2id_phc_strings() {
		for bad in [
			"",
			"plain-text",
			"$argon2i$v=19$m=1,t=1,p=1$c2FsdA$aGFzaA",
			"$argon2id$ con espacio",
		] {
			assert_eq!(
				PasswordHash::restore(bad),
				Err(InvalidPasswordHash),
				"{bad}"
			);
		}
	}

	#[test]
	fn verification_candidates_skip_the_policy() {
		assert_eq!(CandidatePassword::for_verification("abc").expose(), "abc");
	}
}
