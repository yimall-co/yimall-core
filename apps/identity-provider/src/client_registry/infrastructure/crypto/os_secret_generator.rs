//! Generador de secretos con la entropía del sistema operativo.

use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;

use crate::client_registry::application::ports::{
	ClientSecret, InitialAccessTokenValue, RegistrationAccessToken, SecretGenerator,
};
use crate::client_registry::domain::{ClientId, InitialAccessTokenId};
use crate::shared_kernel::DomainError;

const ALPHABET: &[u8; 62] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789";
/// Longitud del `client_id` y del id del initial access token.
const IDENTIFIER_LEN: usize = 32;
/// Bytes de entropía de secretos y tokens (256 bits).
const SECRET_BYTES: usize = 32;
/// Mayor múltiplo de 62 que cabe en un byte (62 * 4): los bytes por encima
/// se descartan para que cada carácter tenga la misma probabilidad.
const ACCEPT_BELOW: u8 = 248;

/// Genera identificadores, secretos y tokens con `getrandom` (CSPRNG del
/// sistema operativo).
#[derive(Debug, Clone, Copy, Default)]
pub struct OsSecretGenerator;

fn os_fill(buffer: &mut [u8]) -> Result<(), DomainError> {
	getrandom::fill(buffer)
		.map_err(|_| DomainError::unavailable("la fuente de entropía del sistema falló"))
}

/// Cadena alfanumérica de `len` caracteres por muestreo con rechazo (sin
/// sesgo de módulo). `fill` rellena el buffer con bytes aleatorios.
fn alphanumeric_from(
	len: usize,
	fill: &mut dyn FnMut(&mut [u8]) -> Result<(), DomainError>,
) -> Result<String, DomainError> {
	let mut out = String::with_capacity(len);
	let mut buffer = [0u8; 64];
	while out.len() < len {
		fill(&mut buffer)?;
		for &byte in &buffer {
			if byte < ACCEPT_BELOW {
				out.push(char::from(ALPHABET[usize::from(byte) % ALPHABET.len()]));
				if out.len() == len {
					break;
				}
			}
		}
	}
	Ok(out)
}

fn base64url_secret() -> Result<String, DomainError> {
	let mut bytes = [0u8; SECRET_BYTES];
	os_fill(&mut bytes)?;
	Ok(URL_SAFE_NO_PAD.encode(bytes))
}

impl SecretGenerator for OsSecretGenerator {
	fn client_id(&self) -> Result<ClientId, DomainError> {
		ClientId::parse(&alphanumeric_from(IDENTIFIER_LEN, &mut os_fill)?)
	}

	fn client_secret(&self) -> Result<ClientSecret, DomainError> {
		base64url_secret().map(ClientSecret::new)
	}

	fn registration_access_token(&self) -> Result<RegistrationAccessToken, DomainError> {
		base64url_secret().map(RegistrationAccessToken::new)
	}

	fn initial_access_token(&self) -> Result<InitialAccessTokenValue, DomainError> {
		base64url_secret().map(InitialAccessTokenValue::new)
	}

	fn initial_access_token_id(&self) -> Result<InitialAccessTokenId, DomainError> {
		InitialAccessTokenId::parse(&alphanumeric_from(IDENTIFIER_LEN, &mut os_fill)?)
	}
}

#[cfg(test)]
mod tests {
	use std::collections::HashSet;

	use super::*;

	fn is_base64url(value: &str) -> bool {
		value
			.bytes()
			.all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
	}

	// NFR-007: client_id alfanumérico de 32 caracteres, aleatorio
	#[test]
	fn nfr007_client_ids_are_32_alphanumeric_characters() {
		let generator = OsSecretGenerator;
		for _ in 0..50 {
			let id = generator.client_id().unwrap();
			assert_eq!(id.as_str().len(), 32);
			assert!(id.as_str().bytes().all(|b| b.is_ascii_alphanumeric()));
		}
	}

	// NFR-007 / BR-010: sin colisiones en una muestra grande
	#[test]
	fn nfr007_client_ids_do_not_collide_in_a_large_sample() {
		let generator = OsSecretGenerator;
		let ids: HashSet<String> = (0..2000)
			.map(|_| generator.client_id().unwrap().as_str().to_owned())
			.collect();
		assert_eq!(ids.len(), 2000);
	}

	// NFR-007: el muestreo descarta los bytes que sesgarían la distribución
	#[test]
	fn nfr007_sampling_rejects_biased_bytes_and_maps_the_rest_uniformly() {
		// 255 y 248 (>= 248 = 62 * 4) se descartan; 62 vuelve al índice 0.
		let mut feed = [255u8, 248, 0, 1, 61, 62, 247].into_iter();
		let sampled = alphanumeric_from(5, &mut |buffer: &mut [u8]| {
			for slot in buffer.iter_mut() {
				*slot = feed.next().unwrap_or(0);
			}
			Ok(())
		})
		.unwrap();
		assert_eq!(sampled, "AB9A9");
	}

	#[test]
	fn nfr007_every_accepted_byte_value_maps_to_each_character_equally() {
		let mut counts = [0usize; 62];
		for byte in 0u8..248 {
			counts[usize::from(byte) % 62] += 1;
		}
		assert!(counts.iter().all(|&count| count == 4));
	}

	// NFR-007: un fallo de la fuente de entropía es `Unavailable`
	#[test]
	fn an_entropy_failure_is_reported_as_unavailable() {
		let error = alphanumeric_from(4, &mut |_: &mut [u8]| {
			Err(DomainError::unavailable("sin entropía"))
		})
		.expect_err("debía fallar");
		assert!(matches!(error, DomainError::Unavailable { .. }));
	}

	// NFR-002 / NFR-009: secretos y tokens de 32 bytes en base64url sin relleno
	#[test]
	fn secrets_and_tokens_are_32_bytes_of_base64url_without_padding() {
		let generator = OsSecretGenerator;
		let values = [
			generator.client_secret().unwrap().expose().to_owned(),
			generator
				.registration_access_token()
				.unwrap()
				.expose()
				.to_owned(),
			generator
				.initial_access_token()
				.unwrap()
				.expose()
				.to_owned(),
		];
		for value in values {
			assert_eq!(value.len(), 43, "{value}");
			assert!(is_base64url(&value), "{value}");
		}
	}

	#[test]
	fn successive_secrets_are_different() {
		let generator = OsSecretGenerator;
		let a = generator.client_secret().unwrap();
		let b = generator.client_secret().unwrap();
		assert_ne!(a.expose(), b.expose());
		let a = generator.initial_access_token().unwrap();
		let b = generator.initial_access_token().unwrap();
		assert_ne!(a.expose(), b.expose());
	}

	// FR-089: el id del token es un identificador válido y distinto de su valor
	#[test]
	fn initial_access_token_ids_are_valid_and_distinct() {
		let generator = OsSecretGenerator;
		let a = generator.initial_access_token_id().unwrap();
		let b = generator.initial_access_token_id().unwrap();
		assert_ne!(a, b);
		assert_eq!(a.as_str().len(), 32);
	}

	#[test]
	fn the_adapter_is_usable_behind_the_port() {
		let generator: &dyn SecretGenerator = &OsSecretGenerator;
		assert!(generator.client_id().is_ok());
	}
}
