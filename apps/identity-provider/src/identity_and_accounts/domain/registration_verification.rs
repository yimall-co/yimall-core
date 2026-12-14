//! Verificación del correo en el autorregistro (BR-004, BR-005, FR-004 a
//! FR-007).
//!
//! Una cuenta pendiente tiene a lo sumo una verificación vigente: generar un
//! código nuevo (reenvío o reemplazo del alta) sustituye a la anterior, que
//! deja de valer. El código se guarda solo como hash y la verificación solo
//! vale con el token del navegador que hizo el alta.

use std::fmt;

use super::account_id::AccountId;
use super::email::Email;
use super::password::PasswordHash;
use super::token::TokenHash;
use crate::shared_kernel::Timestamp;

/// Vigencia del código: 10 minutos (BR-004).
pub const CODE_VALIDITY_SECS: i64 = 600;
/// Fallos tras los cuales el código se invalida (BR-004).
pub const MAX_FAILED_ATTEMPTS: u32 = 5;

/// Resultado de presentar un código.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SubmitOutcome {
	Accepted,
	/// Código incorrecto, caducado, usado o invalidado: el mismo rechazo
	/// para todos (FR-006).
	Rejected,
}

/// Datos con los que se rehidrata una verificación guardada.
pub struct RestoredVerification {
	pub account_id: AccountId,
	pub email: Email,
	pub code_hash: PasswordHash,
	pub browser_token_hash: TokenHash,
	pub issued_at: Timestamp,
	pub expires_at: Timestamp,
	pub failed_attempts: u32,
	pub consumed_at: Option<Timestamp>,
}

#[derive(Clone, PartialEq, Eq)]
pub struct RegistrationVerification {
	account_id: AccountId,
	/// Correo de destino del código: sobre él se cuentan los envíos.
	email: Email,
	code_hash: PasswordHash,
	browser_token_hash: TokenHash,
	issued_at: Timestamp,
	expires_at: Timestamp,
	failed_attempts: u32,
	consumed_at: Option<Timestamp>,
}

impl RegistrationVerification {
	/// Emite una verificación nueva. Al guardarla sustituye a la anterior de
	/// la misma cuenta, que deja de valer.
	pub fn issue(
		account_id: AccountId,
		email: Email,
		code_hash: PasswordHash,
		browser_token_hash: TokenHash,
		now: Timestamp,
	) -> Self {
		Self {
			account_id,
			email,
			code_hash,
			browser_token_hash,
			issued_at: now,
			expires_at: now.plus_secs(CODE_VALIDITY_SECS),
			failed_attempts: 0,
			consumed_at: None,
		}
	}

	pub fn restore(restored: RestoredVerification) -> Self {
		Self {
			account_id: restored.account_id,
			email: restored.email,
			code_hash: restored.code_hash,
			browser_token_hash: restored.browser_token_hash,
			issued_at: restored.issued_at,
			expires_at: restored.expires_at,
			failed_attempts: restored.failed_attempts,
			consumed_at: restored.consumed_at,
		}
	}

	/// ¿Se puede aceptar un código ahora? No usado, con menos de 5 fallos y
	/// dentro de los 10 minutos (el instante de caducidad ya no vale).
	pub fn is_usable(&self, now: Timestamp) -> bool {
		self.consumed_at.is_none()
			&& self.failed_attempts < MAX_FAILED_ATTEMPTS
			&& now.is_before(self.expires_at)
	}

	/// Presenta un código cuyo hash ya se comparó (`code_matches`). Un código
	/// correcto de una verificación no utilizable se rechaza igual que uno
	/// incorrecto y no cuenta como fallo; un incorrecto de una utilizable suma
	/// un fallo. Un correcto se consume: vale una sola vez.
	pub fn submit(&mut self, now: Timestamp, code_matches: bool) -> SubmitOutcome {
		if !self.is_usable(now) {
			return SubmitOutcome::Rejected;
		}
		if code_matches {
			self.consumed_at = Some(now);
			SubmitOutcome::Accepted
		} else {
			self.failed_attempts += 1;
			SubmitOutcome::Rejected
		}
	}

	/// ¿El token del navegador coincide? Comparación en tiempo constante.
	pub fn matches_browser(&self, token: &TokenHash) -> bool {
		self.browser_token_hash.matches(token)
	}

	pub fn account_id(&self) -> &AccountId {
		&self.account_id
	}

	pub fn email(&self) -> &Email {
		&self.email
	}

	pub fn code_hash(&self) -> &PasswordHash {
		&self.code_hash
	}

	pub fn browser_token_hash(&self) -> &TokenHash {
		&self.browser_token_hash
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

	pub fn consumed_at(&self) -> Option<Timestamp> {
		self.consumed_at
	}
}

impl fmt::Debug for RegistrationVerification {
	fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
		f.debug_struct("RegistrationVerification")
			.field("account_id", &self.account_id)
			.field("failed_attempts", &self.failed_attempts)
			.finish_non_exhaustive()
	}
}

#[cfg(test)]
mod tests {
	use super::*;
	use crate::identity_and_accounts::domain::BrowserToken;

	fn at(secs: i64) -> Timestamp {
		Timestamp::from_epoch_secs(secs)
	}

	fn verification() -> RegistrationVerification {
		RegistrationVerification::issue(
			AccountId::generate().unwrap(),
			Email::parse("ana@yimall.co").unwrap(),
			PasswordHash::restore("$argon2id$v=19$m=19456,t=2,p=1$c2FsdA$aGFzaA").unwrap(),
			BrowserToken::generate().unwrap().hash(),
			at(1_000),
		)
	}

	// US-002 «Código válido» a los 5 minutos
	#[test]
	fn a_correct_code_within_ten_minutes_is_accepted() {
		let mut v = verification();
		assert_eq!(v.submit(at(1_300), true), SubmitOutcome::Accepted);
		assert_eq!(v.consumed_at(), Some(at(1_300)));
	}

	// BR-004: 10 minutos; el último segundo vale, el instante de caducidad no
	#[test]
	fn the_code_expires_exactly_ten_minutes_after_issue() {
		assert_eq!(verification().expires_at(), at(1_600));
		assert!(verification().is_usable(at(1_599)));
		assert!(!verification().is_usable(at(1_600)));
		let mut late = verification();
		assert_eq!(late.submit(at(1_660), true), SubmitOutcome::Rejected);
		assert!(late.consumed_at().is_none());
	}

	// US-002: código incorrecto suma un fallo
	#[test]
	fn a_wrong_code_counts_one_failure_and_is_rejected() {
		let mut v = verification();
		assert_eq!(v.submit(at(1_001), false), SubmitOutcome::Rejected);
		assert_eq!(v.failed_attempts(), 1);
		assert!(v.is_usable(at(1_002)));
	}

	// BR-004, US-002: tras 5 códigos incorrectos ni el correcto vale
	#[test]
	fn five_failures_invalidate_the_code_even_for_the_right_one() {
		let mut v = verification();
		for attempt in 0..4 {
			v.submit(at(1_001 + attempt), false);
			assert!(v.is_usable(at(1_100)), "tras {} fallos", attempt + 1);
		}
		v.submit(at(1_010), false);
		assert_eq!(v.failed_attempts(), 5);
		assert!(!v.is_usable(at(1_011)));
		assert_eq!(v.submit(at(1_012), true), SubmitOutcome::Rejected);
		assert!(v.consumed_at().is_none());
		assert_eq!(v.failed_attempts(), 5, "un código bloqueado no suma fallos");
	}

	// BR-004, US-002: un solo uso
	#[test]
	fn a_code_is_single_use() {
		let mut v = verification();
		assert_eq!(v.submit(at(1_100), true), SubmitOutcome::Accepted);
		assert_eq!(v.submit(at(1_101), true), SubmitOutcome::Rejected);
	}

	// FR-005: solo vale en el navegador que hizo el alta
	#[test]
	fn only_the_issuing_browser_token_matches() {
		let token = BrowserToken::generate().unwrap();
		let v = RegistrationVerification::issue(
			AccountId::generate().unwrap(),
			Email::parse("ana@yimall.co").unwrap(),
			PasswordHash::restore("$argon2id$v=19$m=19456,t=2,p=1$c2FsdA$aGFzaA").unwrap(),
			token.hash(),
			at(0),
		);
		assert!(v.matches_browser(&token.hash()));
		assert!(!v.matches_browser(&BrowserToken::generate().unwrap().hash()));
	}

	#[test]
	fn debug_never_shows_hashes_or_the_email() {
		let rendered = format!("{:?}", verification());
		assert!(!rendered.contains("argon2id"));
		assert!(!rendered.contains("ana@yimall.co"));
	}
}
