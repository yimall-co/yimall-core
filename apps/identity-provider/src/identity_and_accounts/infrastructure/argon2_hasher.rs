//! Hash de contraseñas con Argon2id (BR-026, NFR-004, RFC 9106).

use argon2::password_hash::Error as PhcError;
use argon2::{
	ARGON2ID_IDENT, Algorithm, Argon2, Params, PasswordHasher as _, PasswordVerifier as _, Version,
};
use async_trait::async_trait;
use thiserror::Error;

use crate::identity_and_accounts::application::ports::{PasswordHashError, PasswordHasher};
use crate::identity_and_accounts::domain::{CandidatePassword, PasswordHash};

/// Longitud de la sal aleatoria, en bytes (recomendada por RFC 9106).
const SALT_BYTES: usize = 16;

/// Parámetros de Argon2id. Por omisión y como mínimo, los de BR-026 y
/// NFR-004 (que coinciden con la recomendación de OWASP): 19 MiB, 2
/// iteraciones y paralelismo 1.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Argon2Settings {
	memory_kib: u32,
	iterations: u32,
	parallelism: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum Argon2SettingsError {
	/// Un valor queda por debajo del mínimo de la SPEC o no es un número.
	#[error("el parámetro {0} de Argon2id no es válido o queda por debajo del mínimo")]
	Invalid(&'static str),
}

impl Argon2Settings {
	/// 19 MiB (BR-026).
	pub const MIN_MEMORY_KIB: u32 = 19 * 1024;
	pub const MIN_ITERATIONS: u32 = 2;
	pub const MIN_PARALLELISM: u32 = 1;

	pub const MEMORY_VAR: &'static str = "IDP_PASSWORD_ARGON2_MEMORY_KIB";
	pub const ITERATIONS_VAR: &'static str = "IDP_PASSWORD_ARGON2_ITERATIONS";
	pub const PARALLELISM_VAR: &'static str = "IDP_PASSWORD_ARGON2_PARALLELISM";

	/// Valida que cada parámetro cumpla el mínimo de BR-026 y que la
	/// combinación la acepte Argon2.
	pub fn new(
		memory_kib: u32,
		iterations: u32,
		parallelism: u32,
	) -> Result<Self, Argon2SettingsError> {
		if memory_kib < Self::MIN_MEMORY_KIB {
			return Err(Argon2SettingsError::Invalid("memoria"));
		}
		if iterations < Self::MIN_ITERATIONS {
			return Err(Argon2SettingsError::Invalid("iteraciones"));
		}
		if parallelism < Self::MIN_PARALLELISM {
			return Err(Argon2SettingsError::Invalid("paralelismo"));
		}
		Params::new(memory_kib, iterations, parallelism, None)
			.map_err(|_| Argon2SettingsError::Invalid("combinación"))?;
		Ok(Self {
			memory_kib,
			iterations,
			parallelism,
		})
	}

	/// Lee los parámetros con una función de consulta (p. ej. variables de
	/// entorno). Lo ausente o vacío toma el valor por omisión; lo que no es un
	/// entero válido es un error (no se ignora en silencio).
	pub fn from_lookup(
		lookup: impl Fn(&str) -> Option<String>,
	) -> Result<Self, Argon2SettingsError> {
		let read = |var: &str, default: u32, name: &'static str| match lookup(var)
			.filter(|raw| !raw.trim().is_empty())
		{
			None => Ok(default),
			Some(raw) => raw
				.trim()
				.parse::<u32>()
				.map_err(|_| Argon2SettingsError::Invalid(name)),
		};
		Self::new(
			read(Self::MEMORY_VAR, Self::MIN_MEMORY_KIB, "memoria")?,
			read(Self::ITERATIONS_VAR, Self::MIN_ITERATIONS, "iteraciones")?,
			read(Self::PARALLELISM_VAR, Self::MIN_PARALLELISM, "paralelismo")?,
		)
	}

	pub fn memory_kib(&self) -> u32 {
		self.memory_kib
	}

	pub fn iterations(&self) -> u32 {
		self.iterations
	}

	pub fn parallelism(&self) -> u32 {
		self.parallelism
	}

	fn params(&self) -> Result<Params, PasswordHashError> {
		Params::new(self.memory_kib, self.iterations, self.parallelism, None)
			.map_err(|_| PasswordHashError::Unavailable)
	}
}

impl Default for Argon2Settings {
	fn default() -> Self {
		Self {
			memory_kib: Self::MIN_MEMORY_KIB,
			iterations: Self::MIN_ITERATIONS,
			parallelism: Self::MIN_PARALLELISM,
		}
	}
}

/// `PasswordHasher` con Argon2id y sal aleatoria (`getrandom`). El cálculo,
/// intensivo en CPU y memoria, corre en un hilo de bloqueo para no frenar el
/// ejecutor asíncrono.
#[derive(Debug, Clone, Default)]
pub struct Argon2idPasswordHasher {
	settings: Argon2Settings,
}

impl Argon2idPasswordHasher {
	pub fn new(settings: Argon2Settings) -> Self {
		Self { settings }
	}

	pub fn settings(&self) -> Argon2Settings {
		self.settings
	}

	fn hash_blocking(
		settings: Argon2Settings,
		password: &str,
	) -> Result<PasswordHash, PasswordHashError> {
		let mut salt = [0_u8; SALT_BYTES];
		getrandom::fill(&mut salt).map_err(|_| PasswordHashError::Unavailable)?;
		let argon2 = Argon2::new(Algorithm::Argon2id, Version::V0x13, settings.params()?);
		let phc = argon2
			.hash_password_with_salt(password.as_bytes(), &salt)
			.map_err(|_| PasswordHashError::Unavailable)?;
		PasswordHash::restore(&phc.to_string()).map_err(|_| PasswordHashError::Unavailable)
	}

	fn verify_blocking(password: &str, hash: &str) -> Result<bool, PasswordHashError> {
		match Argon2::default().verify_password(password.as_bytes(), hash) {
			Ok(()) => Ok(true),
			Err(PhcError::PasswordInvalid) => Ok(false),
			Err(_) => Err(PasswordHashError::MalformedHash),
		}
	}
}

#[async_trait]
impl PasswordHasher for Argon2idPasswordHasher {
	async fn hash(&self, password: &CandidatePassword) -> Result<PasswordHash, PasswordHashError> {
		let settings = self.settings;
		let password = password.clone();
		tokio::task::spawn_blocking(move || Self::hash_blocking(settings, password.expose()))
			.await
			.map_err(|_| PasswordHashError::Unavailable)?
	}

	async fn verify(
		&self,
		password: &CandidatePassword,
		hash: &PasswordHash,
	) -> Result<bool, PasswordHashError> {
		let password = password.clone();
		let phc = hash.as_phc().to_owned();
		tokio::task::spawn_blocking(move || Self::verify_blocking(password.expose(), &phc))
			.await
			.map_err(|_| PasswordHashError::Unavailable)?
	}

	fn needs_rehash(&self, hash: &PasswordHash) -> bool {
		let Ok(parsed) = argon2::PasswordHash::new(hash.as_phc()) else {
			return true;
		};
		let Ok(stored) = Params::try_from(&parsed) else {
			return true;
		};
		parsed.algorithm != ARGON2ID_IDENT
			|| parsed.version != Some(Version::V0x13.into())
			|| stored.m_cost() < self.settings.memory_kib
			|| stored.t_cost() < self.settings.iterations
			|| stored.p_cost() != self.settings.parallelism
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	fn candidate(raw: &str) -> CandidatePassword {
		CandidatePassword::for_verification(raw)
	}

	fn hasher() -> Argon2idPasswordHasher {
		Argon2idPasswordHasher::default()
	}

	// BR-026, NFR-004: Argon2id con 19 MiB, 2 iteraciones y paralelismo 1
	#[tokio::test]
	async fn hashes_with_argon2id_and_the_spec_minimum_parameters() {
		let hash = hasher().hash(&candidate("Camion#2026")).await.unwrap();
		assert!(
			hash.as_phc().starts_with("$argon2id$v=19$m=19456,t=2,p=1$"),
			"formato PHC inesperado"
		);
		assert!(!hash.as_phc().contains("Camion"));
	}

	#[tokio::test]
	async fn verifies_the_right_password_and_rejects_a_wrong_one() {
		let hasher = hasher();
		let hash = hasher.hash(&candidate("Camion#2026")).await.unwrap();
		assert_eq!(
			hasher.verify(&candidate("Camion#2026"), &hash).await,
			Ok(true)
		);
		assert_eq!(
			hasher.verify(&candidate("Camion#2027"), &hash).await,
			Ok(false)
		);
		assert_eq!(hasher.verify(&candidate(""), &hash).await, Ok(false));
	}

	// La sal es aleatoria y única por hash
	#[tokio::test]
	async fn the_same_password_hashes_differently_each_time() {
		let hasher = hasher();
		let first = hasher.hash(&candidate("Camion#2026")).await.unwrap();
		let second = hasher.hash(&candidate("Camion#2026")).await.unwrap();
		assert_ne!(first, second);
	}

	#[tokio::test]
	async fn a_stored_hash_that_cannot_be_parsed_is_malformed_not_a_mismatch() {
		let bogus = PasswordHash::restore("$argon2id$esto-no-es-un-hash").unwrap();
		assert_eq!(
			hasher().verify(&candidate("Camion#2026"), &bogus).await,
			Err(PasswordHashError::MalformedHash)
		);
	}

	// Rehash: sube la memoria o las iteraciones → los hashes anteriores
	// necesitan rehash; con los mismos parámetros no
	#[tokio::test]
	async fn needs_rehash_when_the_configured_parameters_grow() {
		let hash = hasher().hash(&candidate("Camion#2026")).await.unwrap();
		assert!(!hasher().needs_rehash(&hash));
		for stronger in [
			Argon2Settings::new(Argon2Settings::MIN_MEMORY_KIB + 1024, 2, 1).unwrap(),
			Argon2Settings::new(Argon2Settings::MIN_MEMORY_KIB, 3, 1).unwrap(),
			Argon2Settings::new(Argon2Settings::MIN_MEMORY_KIB, 2, 2).unwrap(),
		] {
			assert!(Argon2idPasswordHasher::new(stronger).needs_rehash(&hash));
		}
	}

	#[test]
	fn an_unparsable_or_foreign_hash_needs_rehash() {
		for phc in [
			"$argon2id$esto-no-es-un-hash",
			"$argon2id$v=16$m=19456,t=2,p=1$c2FsdHNhbHRzYWx0$aGFzaGhhc2hoYXNoaGFzaA",
		] {
			assert!(
				hasher().needs_rehash(&PasswordHash::restore(phc).unwrap()),
				"{phc}"
			);
		}
	}

	// Un hash con parámetros superiores a los configurados no se degrada
	#[tokio::test]
	async fn a_stronger_stored_hash_with_the_same_parallelism_is_kept() {
		let strong = Argon2idPasswordHasher::new(
			Argon2Settings::new(Argon2Settings::MIN_MEMORY_KIB + 1024, 3, 1).unwrap(),
		);
		let hash = strong.hash(&candidate("Camion#2026")).await.unwrap();
		assert!(!hasher().needs_rehash(&hash));
		assert_eq!(
			hasher().verify(&candidate("Camion#2026"), &hash).await,
			Ok(true)
		);
	}

	#[test]
	fn settings_below_the_spec_minimum_are_rejected() {
		for (m, t, p) in [
			(Argon2Settings::MIN_MEMORY_KIB - 1, 2, 1),
			(Argon2Settings::MIN_MEMORY_KIB, 1, 1),
			(Argon2Settings::MIN_MEMORY_KIB, 2, 0),
		] {
			assert!(Argon2Settings::new(m, t, p).is_err(), "{m} {t} {p}");
		}
		assert_eq!(
			Argon2Settings::default(),
			Argon2Settings::new(19_456, 2, 1).unwrap()
		);
	}

	#[test]
	fn settings_come_from_configuration_with_secure_defaults() {
		let none = Argon2Settings::from_lookup(|_| None).unwrap();
		assert_eq!(none, Argon2Settings::default());
		let custom = Argon2Settings::from_lookup(|var| match var {
			Argon2Settings::MEMORY_VAR => Some("32768".into()),
			Argon2Settings::ITERATIONS_VAR => Some(" 3 ".into()),
			_ => None,
		})
		.unwrap();
		assert_eq!(
			(
				custom.memory_kib(),
				custom.iterations(),
				custom.parallelism()
			),
			(32768, 3, 1)
		);
		// Vacío (`VAR=` en un archivo de entorno) equivale a ausente
		for blank in ["", "  "] {
			assert_eq!(
				Argon2Settings::from_lookup(|_| Some(blank.into())),
				Ok(Argon2Settings::default())
			);
		}
		assert!(Argon2Settings::from_lookup(|_| Some("abc".into())).is_err());
		assert!(Argon2Settings::from_lookup(|_| Some("1".into())).is_err());
	}
}
