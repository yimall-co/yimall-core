//! Código de verificación de 6 dígitos (BR-004, FR-003).

use super::password::CandidatePassword;
use super::secret::SecretText;

pub const CODE_DIGITS: usize = 6;
const CODE_SPACE: u32 = 1_000_000;
/// Mayor múltiplo de 10^6 que cabe en un `u32`: los sorteos por encima se
/// descartan (muestreo por rechazo) para que `% 10^6` no tenga sesgo.
const UNBIASED_LIMIT: u32 = (u32::MAX / CODE_SPACE) * CODE_SPACE;

/// Código en claro: solo vive en memoria y en el correo. `Debug` redactado.
#[derive(Clone)]
pub struct VerificationCode(SecretText);

impl VerificationCode {
	/// Genera un código uniforme en `000000..=999999` con `getrandom`.
	pub fn generate() -> Result<Self, getrandom::Error> {
		Self::from_draws(|| {
			let mut bytes = [0_u8; 4];
			getrandom::fill(&mut bytes)?;
			Ok(u32::from_le_bytes(bytes))
		})
	}

	fn from_draws(
		mut draw: impl FnMut() -> Result<u32, getrandom::Error>,
	) -> Result<Self, getrandom::Error> {
		loop {
			let value = draw()?;
			if value < UNBIASED_LIMIT {
				return Ok(Self(SecretText::new(format!(
					"{:0width$}",
					value % CODE_SPACE,
					width = CODE_DIGITS
				))));
			}
		}
	}

	/// ¿Tiene la forma de un código (exactamente 6 dígitos ASCII)?
	pub fn is_well_formed(raw: &str) -> bool {
		raw.len() == CODE_DIGITS && raw.bytes().all(|b| b.is_ascii_digit())
	}

	pub fn expose(&self) -> &str {
		self.0.expose()
	}

	/// Forma en la que el `PasswordHasher` lo guarda y lo verifica.
	pub fn as_candidate(&self) -> CandidatePassword {
		CandidatePassword::for_verification(self.0.expose())
	}
}

impl std::fmt::Debug for VerificationCode {
	fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
		f.write_str("VerificationCode(<redacted>)")
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	fn code_from(draws: &[u32]) -> String {
		let mut iter = draws.iter().copied();
		VerificationCode::from_draws(|| Ok(iter.next().expect("sorteos suficientes")))
			.unwrap()
			.expose()
			.to_owned()
	}

	#[test]
	fn a_generated_code_has_six_digits() {
		for _ in 0..50 {
			let code = VerificationCode::generate().unwrap();
			assert!(VerificationCode::is_well_formed(code.expose()));
		}
	}

	#[test]
	fn the_code_is_zero_padded_and_covers_the_whole_range() {
		assert_eq!(code_from(&[0]), "000000");
		assert_eq!(code_from(&[42]), "000042");
		assert_eq!(code_from(&[999_999]), "999999");
		assert_eq!(code_from(&[1_000_000]), "000000");
	}

	// Sin sesgo: un sorteo del tramo final (que repartiría mal) se descarta
	#[test]
	fn a_draw_above_the_unbiased_limit_is_rejected_and_redrawn() {
		assert_eq!(UNBIASED_LIMIT, 4_294_000_000);
		assert_eq!(code_from(&[UNBIASED_LIMIT, u32::MAX, 123_456]), "123456");
		assert_eq!(code_from(&[UNBIASED_LIMIT - 1]), "999999");
	}

	#[test]
	fn well_formed_means_exactly_six_ascii_digits() {
		assert!(VerificationCode::is_well_formed("493027"));
		for bad in ["", "49302", "4930270", "49302a", "49 027", "４９３０２７"] {
			assert!(!VerificationCode::is_well_formed(bad), "{bad:?}");
		}
	}

	#[test]
	fn debug_never_reveals_the_code() {
		let code = VerificationCode::generate().unwrap();
		assert!(!format!("{code:?}").contains(code.expose()));
	}
}
