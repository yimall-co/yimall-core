//! Códigos de respaldo (US-012: FR-042, FR-043, FR-044; BR-026; decisión 12
//! del ODD): 10 códigos de 10 caracteres base32 (50 bits), mostrados una sola
//! vez, guardados solo como hash Argon2id y de un solo uso. Regenerar los
//! reemplaza todos.

use std::collections::HashSet;
use std::fmt;

use thiserror::Error;

use super::account_id::AccountId;
use super::base32::ALPHABET;
use super::password::{CandidatePassword, PasswordHash};
use super::second_factor::FactorEvent;
use super::secret::SecretText;
use crate::shared_kernel::Timestamp;

/// Códigos de un conjunto (FR-042).
pub const BACKUP_CODE_COUNT: usize = 10;
/// Caracteres de cada código.
pub const BACKUP_CODE_LEN: usize = 10;

/// Código de respaldo en claro: solo vive en memoria y en la respuesta que lo
/// muestra una vez. Se borra al soltarlo y su `Debug` está redactado.
#[derive(Clone)]
pub struct BackupCodeValue(SecretText);

impl BackupCodeValue {
	/// Interpreta lo que presenta el usuario: recorta espacios y acepta
	/// minúsculas; exige exactamente 10 caracteres del alfabeto base32.
	pub fn parse(raw: &str) -> Option<Self> {
		let code = raw.trim().to_ascii_uppercase();
		let well_formed =
			code.len() == BACKUP_CODE_LEN && code.bytes().all(|b| ALPHABET.contains(&b));
		well_formed.then(|| Self(SecretText::new(code)))
	}

	/// Un conjunto de 10 códigos distintos con el generador del sistema.
	pub fn generate_batch() -> Result<Vec<Self>, getrandom::Error> {
		let mut seen = HashSet::new();
		let mut codes = Vec::with_capacity(BACKUP_CODE_COUNT);
		while codes.len() < BACKUP_CODE_COUNT {
			let code = Self::generate_one()?;
			if seen.insert(code.expose().to_owned()) {
				codes.push(code);
			}
		}
		Ok(codes)
	}

	fn generate_one() -> Result<Self, getrandom::Error> {
		let mut bytes = [0_u8; BACKUP_CODE_LEN];
		getrandom::fill(&mut bytes)?;
		// 256 es múltiplo de 32: `& 0x1f` no introduce sesgo.
		let code: String = bytes
			.iter()
			.map(|b| char::from(ALPHABET[usize::from(b & 0x1f)]))
			.collect();
		Ok(Self(SecretText::new(code)))
	}

	pub fn expose(&self) -> &str {
		self.0.expose()
	}

	/// Forma en la que el `PasswordHasher` lo guarda y lo verifica.
	pub fn as_candidate(&self) -> CandidatePassword {
		CandidatePassword::for_verification(self.0.expose())
	}
}

impl fmt::Debug for BackupCodeValue {
	fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
		f.write_str("BackupCodeValue(<redacted>)")
	}
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum BackupCodeError {
	#[error("un conjunto de códigos de respaldo tiene exactamente 10 códigos")]
	WrongCount,
	#[error("el código de respaldo ya se usó")]
	AlreadyUsed,
	#[error("no existe ese código de respaldo")]
	UnknownSlot,
}

/// Un código guardado: solo su hash y si ya se usó.
#[derive(Debug, Clone)]
pub struct BackupCodeEntry {
	hash: PasswordHash,
	used_at: Option<Timestamp>,
}

impl BackupCodeEntry {
	pub fn restore(hash: PasswordHash, used_at: Option<Timestamp>) -> Self {
		Self { hash, used_at }
	}

	pub fn hash(&self) -> &PasswordHash {
		&self.hash
	}

	pub fn used_at(&self) -> Option<Timestamp> {
		self.used_at
	}

	pub fn is_used(&self) -> bool {
		self.used_at.is_some()
	}
}

/// Los 10 códigos de respaldo de una cuenta.
#[derive(Debug, Clone)]
pub struct BackupCodeSet {
	account_id: AccountId,
	issued_at: Timestamp,
	entries: Vec<BackupCodeEntry>,
	events: Vec<FactorEvent>,
}

impl BackupCodeSet {
	/// Conjunto nuevo a partir de los hashes de los 10 códigos mostrados;
	/// reemplaza al anterior (FR-042).
	pub fn issue(
		account_id: AccountId,
		hashes: Vec<PasswordHash>,
		now: Timestamp,
	) -> Result<Self, BackupCodeError> {
		if hashes.len() != BACKUP_CODE_COUNT {
			return Err(BackupCodeError::WrongCount);
		}
		Ok(Self {
			events: vec![FactorEvent::BackupCodesIssued {
				account_id: account_id.clone(),
				at: now,
			}],
			account_id,
			issued_at: now,
			entries: hashes
				.into_iter()
				.map(|hash| BackupCodeEntry::restore(hash, None))
				.collect(),
		})
	}

	pub fn restore(
		account_id: AccountId,
		issued_at: Timestamp,
		entries: Vec<BackupCodeEntry>,
	) -> Result<Self, BackupCodeError> {
		if entries.len() != BACKUP_CODE_COUNT {
			return Err(BackupCodeError::WrongCount);
		}
		Ok(Self {
			account_id,
			issued_at,
			entries,
			events: Vec::new(),
		})
	}

	/// Marca como usado el código de la posición `slot` (FR-043). Un código ya
	/// usado no vuelve a valer (FR-044).
	pub fn mark_used(&mut self, slot: usize, now: Timestamp) -> Result<(), BackupCodeError> {
		let entry = self
			.entries
			.get_mut(slot)
			.ok_or(BackupCodeError::UnknownSlot)?;
		if entry.is_used() {
			return Err(BackupCodeError::AlreadyUsed);
		}
		entry.used_at = Some(now);
		self.events.push(FactorEvent::BackupCodeUsed {
			account_id: self.account_id.clone(),
			at: now,
		});
		Ok(())
	}

	pub fn pull_events(&mut self) -> Vec<FactorEvent> {
		std::mem::take(&mut self.events)
	}

	pub fn account_id(&self) -> &AccountId {
		&self.account_id
	}

	pub fn issued_at(&self) -> Timestamp {
		self.issued_at
	}

	pub fn entries(&self) -> &[BackupCodeEntry] {
		&self.entries
	}

	pub fn unused_count(&self) -> usize {
		self.entries.iter().filter(|e| !e.is_used()).count()
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	fn hash(n: usize) -> PasswordHash {
		PasswordHash::restore(&format!("$argon2id$v=19$m=19456,t=2,p=1$c2FsdA${n:04}")).unwrap()
	}

	fn hashes() -> Vec<PasswordHash> {
		(0..BACKUP_CODE_COUNT).map(hash).collect()
	}

	fn now() -> Timestamp {
		Timestamp::from_epoch_secs(500)
	}

	#[test]
	fn a_batch_has_ten_distinct_codes_of_ten_base32_characters() {
		let batch = BackupCodeValue::generate_batch().unwrap();
		assert_eq!(batch.len(), BACKUP_CODE_COUNT);
		let distinct: HashSet<&str> = batch.iter().map(BackupCodeValue::expose).collect();
		assert_eq!(distinct.len(), BACKUP_CODE_COUNT);
		for code in &batch {
			assert_eq!(code.expose().len(), BACKUP_CODE_LEN);
			assert!(code.expose().bytes().all(|b| ALPHABET.contains(&b)));
			assert!(BackupCodeValue::parse(code.expose()).is_some());
		}
	}

	#[test]
	fn generated_characters_cover_the_whole_alphabet_without_gaps() {
		// 40 lotes × 100 caracteres: cada símbolo debe aparecer (P(falta) ≈ 0).
		let mut seen = HashSet::new();
		for _ in 0..40 {
			for code in BackupCodeValue::generate_batch().unwrap() {
				seen.extend(code.expose().bytes());
			}
		}
		assert_eq!(seen.len(), ALPHABET.len());
	}

	#[test]
	fn parse_trims_uppercases_and_checks_the_shape() {
		assert_eq!(
			BackupCodeValue::parse("  abcdefgh23 ").unwrap().expose(),
			"ABCDEFGH23"
		);
		for bad in [
			"",
			"ABCDEFGH2",
			"ABCDEFGH234",
			"ABCDEFGH21",
			"ABCDEFGH2-",
			"ÁBCDEFGH23",
		] {
			assert!(BackupCodeValue::parse(bad).is_none(), "{bad:?}");
		}
	}

	#[test]
	fn debug_is_redacted() {
		let code = BackupCodeValue::parse("ABCDEFGH23").unwrap();
		assert_eq!(format!("{code:?}"), "BackupCodeValue(<redacted>)");
	}

	#[test]
	fn a_set_needs_exactly_ten_hashes() {
		let account = AccountId::generate().unwrap();
		for count in [0, 9, 11] {
			let hashes = (0..count).map(hash).collect();
			assert_eq!(
				BackupCodeSet::issue(account.clone(), hashes, now()).unwrap_err(),
				BackupCodeError::WrongCount
			);
		}
		assert!(BackupCodeSet::issue(account, hashes(), now()).is_ok());
	}

	#[test]
	fn issuing_records_the_event_and_starts_with_ten_unused_codes() {
		let account = AccountId::generate().unwrap();
		let mut set = BackupCodeSet::issue(account.clone(), hashes(), now()).unwrap();
		assert_eq!(set.unused_count(), BACKUP_CODE_COUNT);
		assert_eq!(
			set.pull_events(),
			vec![FactorEvent::BackupCodesIssued {
				account_id: account,
				at: now()
			}]
		);
	}

	#[test]
	fn a_code_is_used_once() {
		let mut set =
			BackupCodeSet::issue(AccountId::generate().unwrap(), hashes(), now()).unwrap();
		set.pull_events();
		set.mark_used(3, now().plus_secs(1)).unwrap();
		assert_eq!(set.unused_count(), BACKUP_CODE_COUNT - 1);
		assert_eq!(set.entries()[3].used_at(), Some(now().plus_secs(1)));
		assert_eq!(
			set.mark_used(3, now().plus_secs(2)),
			Err(BackupCodeError::AlreadyUsed)
		);
		assert_eq!(
			set.mark_used(BACKUP_CODE_COUNT, now()),
			Err(BackupCodeError::UnknownSlot)
		);
		assert_eq!(set.pull_events().len(), 1);
	}

	#[test]
	fn restore_requires_ten_entries_and_keeps_the_used_marks() {
		let account = AccountId::generate().unwrap();
		let entries: Vec<_> = (0..BACKUP_CODE_COUNT)
			.map(|n| BackupCodeEntry::restore(hash(n), (n == 0).then_some(now())))
			.collect();
		let set = BackupCodeSet::restore(account.clone(), now(), entries).unwrap();
		assert_eq!(set.unused_count(), BACKUP_CODE_COUNT - 1);
		assert!(
			BackupCodeSet::restore(
				account,
				now(),
				vec![BackupCodeEntry::restore(hash(0), None)]
			)
			.is_err()
		);
	}
}
