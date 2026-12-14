//! TOTP según la RFC 6238 con los parámetros de la BR-009 de `authentication`:
//! HMAC-SHA-1, 6 dígitos, paso de 30 segundos y tolerancia de ±1 paso. El
//! secreto es un *Value Object* que se borra de la memoria al soltarlo y cuyo
//! `Debug` está redactado (NFR-006, NFR-008).

use std::fmt;

use hmac::digest::KeyInit;
use hmac::{Hmac, Mac};
use sha1::Sha1;
use thiserror::Error;
use zeroize::Zeroizing;

use super::base32;
use super::secret::SecretText;
use crate::shared_kernel::{Timestamp, constant_time_eq};

/// Dígitos del código (BR-009).
pub const TOTP_DIGITS: usize = 6;
/// Duración de un paso en segundos (BR-009).
pub const TOTP_PERIOD_SECS: i64 = 30;
/// Pasos aceptados a cada lado del actual (BR-009: ±1).
pub const TOTP_WINDOW_STEPS: i64 = 1;
/// Bytes del secreto que se genera (160 bits, el tamaño de la salida de
/// SHA-1, RFC 4226 §4).
pub const GENERATED_SECRET_BYTES: usize = 20;
/// Mínimo aceptado para un secreto recibido (128 bits, RFC 4226 §4 R6).
pub const MIN_SECRET_BYTES: usize = 16;
pub const MAX_SECRET_BYTES: usize = 64;

const MODULUS: u32 = 1_000_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
#[error("el secreto TOTP no es base32 válido o no tiene un tamaño admitido")]
pub struct InvalidTotpSecret;

#[derive(Clone)]
pub struct TotpSecret(Zeroizing<Vec<u8>>);

impl TotpSecret {
	/// Secreto nuevo de 160 bits con el generador del sistema.
	pub fn generate() -> Result<Self, getrandom::Error> {
		let mut bytes = Zeroizing::new(vec![0_u8; GENERATED_SECRET_BYTES]);
		getrandom::fill(&mut bytes)?;
		Ok(Self(bytes))
	}

	/// Secreto ya existente (descifrado o recibido): entre 16 y 64 bytes.
	pub fn from_bytes(bytes: Vec<u8>) -> Result<Self, InvalidTotpSecret> {
		let bytes = Zeroizing::new(bytes);
		if (MIN_SECRET_BYTES..=MAX_SECRET_BYTES).contains(&bytes.len()) {
			Ok(Self(bytes))
		} else {
			Err(InvalidTotpSecret)
		}
	}

	/// Secreto en base32 (RFC 4648), como lo entrega una aplicación de
	/// autenticación.
	pub fn from_base32(text: &str) -> Result<Self, InvalidTotpSecret> {
		Self::from_bytes(base32::decode(text.trim()).ok_or(InvalidTotpSecret)?)
	}

	/// El secreto en base32 sin relleno. Quien lo llama no debe registrarlo.
	pub fn to_base32(&self) -> SecretText {
		SecretText::new(base32::encode(&self.0))
	}

	/// Bytes del secreto, para cifrarlo en reposo.
	pub fn expose_bytes(&self) -> &[u8] {
		&self.0
	}

	/// Código del paso `step` (HOTP, RFC 4226 §5.3, con el paso como
	/// contador).
	pub fn code_at_step(&self, step: i64) -> SecretText {
		// HMAC acepta claves de cualquier tamaño: `new_from_slice` no falla.
		let mut mac = Hmac::<Sha1>::new_from_slice(&self.0)
			.unwrap_or_else(|_| unreachable!("HMAC acepta claves de cualquier longitud"));
		mac.update(&step.to_be_bytes());
		let digest = mac.finalize().into_bytes();
		// Truncado dinámico (RFC 4226 §5.3).
		let offset = usize::from(digest[digest.len() - 1] & 0x0f);
		let binary = u32::from_be_bytes([
			digest[offset] & 0x7f,
			digest[offset + 1],
			digest[offset + 2],
			digest[offset + 3],
		]);
		SecretText::new(format!("{:0width$}", binary % MODULUS, width = TOTP_DIGITS))
	}

	/// El paso cuyo código es `presented`, si está dentro de la tolerancia
	/// alrededor de `now` y es **posterior** al último paso aceptado
	/// (RFC 6238 §5.2: un código no se acepta dos veces; el último paso
	/// aceptado también cierra los anteriores). `None` si no vale.
	pub fn accepted_step(
		&self,
		presented: &str,
		now: Timestamp,
		last_accepted: Option<i64>,
	) -> Option<i64> {
		if !is_well_formed_code(presented) {
			return None;
		}
		let current = step_of(now);
		let mut accepted = None;
		// Se recorren siempre los tres pasos, sin cortar al primer acierto,
		// para que el tiempo no dependa de cuál coincide.
		for step in (current - TOTP_WINDOW_STEPS)..=(current + TOTP_WINDOW_STEPS) {
			if step < 0 {
				continue;
			}
			let expected = self.code_at_step(step);
			let matches = constant_time_eq(expected.expose().as_bytes(), presented.as_bytes());
			let fresh = last_accepted.is_none_or(|last| step > last);
			if matches && fresh {
				accepted = accepted.max(Some(step));
			}
		}
		accepted
	}

	/// URI `otpauth://` para inscribir el secreto en una aplicación de
	/// autenticación (formato de Google Authenticator).
	pub fn provisioning_uri(&self, issuer: &str, account_label: &str) -> SecretText {
		SecretText::new(format!(
			"otpauth://totp/{issuer_enc}:{label}?secret={secret}&issuer={issuer_enc}\
			 &algorithm=SHA1&digits={TOTP_DIGITS}&period={TOTP_PERIOD_SECS}",
			issuer_enc = percent_encode(issuer),
			label = percent_encode(account_label),
			secret = base32::encode(&self.0),
		))
	}
}

impl fmt::Debug for TotpSecret {
	fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
		f.write_str("TotpSecret(<redacted>)")
	}
}

/// Codificación porcentual de todo lo que no sea un carácter no reservado
/// (RFC 3986 §2.3).
fn percent_encode(text: &str) -> String {
	let mut out = String::with_capacity(text.len());
	for byte in text.bytes() {
		if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'.' | b'_' | b'~') {
			out.push(char::from(byte));
		} else {
			out.push_str(&format!("%{byte:02X}"));
		}
	}
	out
}

/// Paso de 30 s que contiene el instante `now`.
pub fn step_of(now: Timestamp) -> i64 {
	now.epoch_secs().div_euclid(TOTP_PERIOD_SECS)
}

/// ¿Tiene la forma de un código (exactamente 6 dígitos ASCII)?
pub fn is_well_formed_code(raw: &str) -> bool {
	raw.len() == TOTP_DIGITS && raw.bytes().all(|b| b.is_ascii_digit())
}

#[cfg(test)]
mod tests {
	use super::*;

	/// Secreto del Apéndice B de la RFC 6238 (SHA-1).
	fn rfc_secret() -> TotpSecret {
		TotpSecret::from_bytes(b"12345678901234567890".to_vec()).unwrap()
	}

	fn at(secs: i64) -> Timestamp {
		Timestamp::from_epoch_secs(secs)
	}

	// Apéndice B de la RFC 6238, SHA-1. Los códigos de 8 dígitos de la RFC
	// acaban en estos de 6 (mismo valor truncado, módulo 10^6).
	const RFC_6238: [(i64, &str); 6] = [
		(59, "287082"),
		(1_111_111_109, "081804"),
		(1_111_111_111, "050471"),
		(1_234_567_890, "005924"),
		(2_000_000_000, "279037"),
		(20_000_000_000, "353130"),
	];

	#[test]
	fn matches_the_rfc_6238_sha1_vectors() {
		for (secs, expected) in RFC_6238 {
			assert_eq!(
				rfc_secret().code_at_step(step_of(at(secs))).expose(),
				expected,
				"T = {secs}"
			);
		}
	}

	#[test]
	fn the_step_is_the_floor_of_the_time_over_thirty_seconds() {
		assert_eq!(step_of(at(59)), 1);
		assert_eq!(step_of(at(60)), 2);
		assert_eq!(step_of(at(29)), 0);
		assert_eq!(step_of(at(1_111_111_109)), 37_037_036);
	}

	#[test]
	fn accepts_the_current_previous_and_next_step_only() {
		let secret = rfc_secret();
		let now = at(1_111_111_111); // paso 37 037 037
		let step = step_of(now);
		for offset in [-1, 0, 1] {
			let code = secret.code_at_step(step + offset);
			assert_eq!(
				secret.accepted_step(code.expose(), now, None),
				Some(step + offset),
				"desfase {offset}"
			);
		}
		for offset in [-2, 2] {
			let code = secret.code_at_step(step + offset);
			assert_eq!(
				secret.accepted_step(code.expose(), now, None),
				None,
				"desfase {offset}"
			);
		}
	}

	#[test]
	fn a_step_already_accepted_or_older_is_not_accepted_again() {
		let secret = rfc_secret();
		let now = at(1_111_111_111);
		let step = step_of(now);
		let code = secret.code_at_step(step);
		assert_eq!(secret.accepted_step(code.expose(), now, Some(step)), None);
		assert_eq!(
			secret.accepted_step(code.expose(), now, Some(step + 1)),
			None
		);
		assert_eq!(
			secret.accepted_step(code.expose(), now, Some(step - 1)),
			Some(step)
		);
		// Aceptado el paso siguiente, el del paso actual ya no vale.
		let previous = secret.code_at_step(step - 1);
		assert_eq!(
			secret.accepted_step(previous.expose(), now, Some(step)),
			None
		);
	}

	#[test]
	fn rejects_malformed_codes_without_panicking() {
		let secret = rfc_secret();
		let now = at(59);
		for bad in [
			"",
			"28708",
			"2870822",
			"28708a",
			" 287082",
			"２８７０８２",
			"287 082",
		] {
			assert_eq!(secret.accepted_step(bad, now, None), None, "{bad:?}");
		}
		assert_eq!(secret.accepted_step("287082", now, None), Some(1));
	}

	#[test]
	fn handles_the_start_of_the_epoch_without_negative_steps() {
		let secret = rfc_secret();
		let code = secret.code_at_step(0);
		assert_eq!(secret.accepted_step(code.expose(), at(0), None), Some(0));
	}

	#[test]
	fn the_secret_is_redacted_and_round_trips_through_base32() {
		let secret = rfc_secret();
		assert_eq!(format!("{secret:?}"), "TotpSecret(<redacted>)");
		let text = secret.to_base32();
		assert_eq!(text.expose(), "GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ");
		assert_eq!(
			TotpSecret::from_base32(text.expose())
				.unwrap()
				.expose_bytes(),
			secret.expose_bytes()
		);
	}

	#[test]
	fn secrets_outside_the_size_range_or_not_base32_are_rejected() {
		assert!(TotpSecret::from_bytes(vec![1; MIN_SECRET_BYTES - 1]).is_err());
		assert!(TotpSecret::from_bytes(vec![1; MIN_SECRET_BYTES]).is_ok());
		assert!(TotpSecret::from_bytes(vec![1; MAX_SECRET_BYTES]).is_ok());
		assert!(TotpSecret::from_bytes(vec![1; MAX_SECRET_BYTES + 1]).is_err());
		assert!(TotpSecret::from_base32("no es base32!").is_err());
		assert!(TotpSecret::from_base32("MZXW6").is_err(), "demasiado corto");
	}

	#[test]
	fn generated_secrets_are_160_bits_and_different() {
		let (a, b) = (
			TotpSecret::generate().unwrap(),
			TotpSecret::generate().unwrap(),
		);
		assert_eq!(a.expose_bytes().len(), GENERATED_SECRET_BYTES);
		assert_ne!(a.expose_bytes(), b.expose_bytes());
	}

	#[test]
	fn the_provisioning_uri_carries_the_parameters_and_escapes_the_label() {
		let uri = rfc_secret().provisioning_uri("Yimall", "ana+1@yimall.co");
		assert_eq!(
			uri.expose(),
			"otpauth://totp/Yimall:ana%2B1%40yimall.co?secret=GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ\
			 &issuer=Yimall&algorithm=SHA1&digits=6&period=30"
		);
		assert_eq!(format!("{uri:?}"), "<redacted>");
	}
}
