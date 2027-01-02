//! Cambio de correo pendiente de verificar (FR-024, FR-025, BR-004, BR-012).
//!
//! Una cuenta tiene a lo sumo uno: pedir otro, o reenviar el código, sustituye
//! al anterior. Solo vale en la sesión de la propia cuenta, así que no necesita
//! un token de navegador.

use std::fmt;

use super::account_id::AccountId;
use super::email::Email;
use super::password::PasswordHash;
use super::registration_verification::{CODE_VALIDITY_SECS, MAX_FAILED_ATTEMPTS, SubmitOutcome};
use crate::shared_kernel::Timestamp;

/// Datos con los que se rehidrata uno guardado.
pub struct RestoredEmailChange {
	pub account_id: AccountId,
	pub new_email: Email,
	pub code_hash: PasswordHash,
	pub issued_at: Timestamp,
	pub expires_at: Timestamp,
	pub failed_attempts: u32,
}

#[derive(Clone, PartialEq, Eq)]
pub struct EmailChange {
	account_id: AccountId,
	new_email: Email,
	code_hash: PasswordHash,
	issued_at: Timestamp,
	expires_at: Timestamp,
	failed_attempts: u32,
}

impl EmailChange {
	/// Nace con los intentos agotados: su código solo vale tras [`Self::delivered`].
	/// Quien pide códigos que no salen no gana intentos para adivinarlos.
	pub fn issue(
		account_id: AccountId,
		new_email: Email,
		code_hash: PasswordHash,
		now: Timestamp,
	) -> Self {
		Self {
			account_id,
			new_email,
			code_hash,
			issued_at: now,
			expires_at: now.plus_secs(CODE_VALIDITY_SECS),
			failed_attempts: MAX_FAILED_ATTEMPTS,
		}
	}

	/// El código llegó a quien tiene el correo nuevo. Se llama una sola vez, al
	/// terminar su envío.
	pub fn delivered(&mut self) {
		self.failed_attempts = 0;
	}

	pub fn restore(restored: RestoredEmailChange) -> Self {
		Self {
			account_id: restored.account_id,
			new_email: restored.new_email,
			code_hash: restored.code_hash,
			issued_at: restored.issued_at,
			expires_at: restored.expires_at,
			failed_attempts: restored.failed_attempts,
		}
	}

	/// Presenta un código cuyo hash ya se comparó. Aceptado, quien llama lo
	/// elimina: vale una sola vez. Un fallo cuenta para el límite de 5.
	pub fn submit(&mut self, now: Timestamp, code_matches: bool) -> SubmitOutcome {
		if self.failed_attempts >= MAX_FAILED_ATTEMPTS || !now.is_before(self.expires_at) {
			return SubmitOutcome::Rejected;
		}
		if code_matches {
			return SubmitOutcome::Accepted;
		}
		self.failed_attempts += 1;
		SubmitOutcome::Rejected
	}

	pub fn account_id(&self) -> &AccountId {
		&self.account_id
	}

	pub fn new_email(&self) -> &Email {
		&self.new_email
	}

	pub fn code_hash(&self) -> &PasswordHash {
		&self.code_hash
	}

	pub fn issued_at(&self) -> Timestamp {
		self.issued_at
	}

	pub fn expires_at(&self) -> Timestamp {
		self.expires_at
	}

	pub fn failed_attempts(&self) -> u32 {
		self.failed_attempts
	}
}

impl fmt::Debug for EmailChange {
	fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
		f.debug_struct("EmailChange")
			.field("account_id", &self.account_id)
			.field("failed_attempts", &self.failed_attempts)
			.finish_non_exhaustive()
	}
}
