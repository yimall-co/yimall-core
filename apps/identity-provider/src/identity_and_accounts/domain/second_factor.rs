//! Segundo factor de una cuenta (US-012: FR-040, FR-041, FR-088, FR-089;
//! BR-029). Un factor `totp` guarda su secreto **cifrado** y el último paso
//! TOTP aceptado; uno `correo` no guarda secreto (lo genera y comprueba
//! `authentication`, US-012 «fuera del alcance»).

use thiserror::Error;

use super::account_id::AccountId;
use super::encrypted_secret::EncryptedSecret;
use crate::shared_kernel::Timestamp;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum FactorKind {
	Totp,
	Email,
}

impl FactorKind {
	pub fn as_str(self) -> &'static str {
		match self {
			Self::Totp => "totp",
			Self::Email => "email",
		}
	}

	pub fn parse(raw: &str) -> Option<Self> {
		match raw {
			"totp" => Some(Self::Totp),
			"email" => Some(Self::Email),
			_ => None,
		}
	}
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FactorStatus {
	/// Inscrito pero sin confirmar con un primer código válido.
	Pending,
	Active,
}

impl FactorStatus {
	pub fn as_str(self) -> &'static str {
		match self {
			Self::Pending => "pending",
			Self::Active => "active",
		}
	}

	pub fn parse(raw: &str) -> Option<Self> {
		match raw {
			"pending" => Some(Self::Pending),
			"active" => Some(Self::Active),
			_ => None,
		}
	}
}

/// Eventos de dominio de los factores y los códigos de respaldo. Solo se
/// acumulan; publicarlos es T-05. No llevan secretos ni códigos.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FactorEvent {
	/// Un factor pasó a estar activo (guardado o confirmado).
	FactorStored {
		account_id: AccountId,
		kind: FactorKind,
		at: Timestamp,
	},
	BackupCodesIssued {
		account_id: AccountId,
		at: Timestamp,
	},
	BackupCodeUsed {
		account_id: AccountId,
		at: Timestamp,
	},
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum FactorError {
	#[error("el factor no está pendiente de confirmar")]
	NotPending,
	#[error("el factor no es un TOTP activo")]
	NotActiveTotp,
	/// El paso no es posterior al último aceptado (FR-089).
	#[error("el paso TOTP ya se aceptó")]
	StepAlreadyAccepted,
}

/// Datos con los que se rehidrata un factor guardado.
pub struct RestoredFactor {
	pub account_id: AccountId,
	pub kind: FactorKind,
	pub status: FactorStatus,
	pub secret: Option<EncryptedSecret>,
	pub last_accepted_step: Option<i64>,
	pub created_at: Timestamp,
	pub confirmed_at: Option<Timestamp>,
}

#[derive(Debug, Clone)]
pub struct SecondFactor {
	account_id: AccountId,
	kind: FactorKind,
	status: FactorStatus,
	secret: Option<EncryptedSecret>,
	last_accepted_step: Option<i64>,
	created_at: Timestamp,
	confirmed_at: Option<Timestamp>,
	events: Vec<FactorEvent>,
}

impl SecondFactor {
	/// TOTP recién inscrito: queda pendiente hasta confirmarlo con un código
	/// válido del secreto.
	pub fn begin_totp_enrollment(
		account_id: AccountId,
		secret: EncryptedSecret,
		now: Timestamp,
	) -> Self {
		Self {
			account_id,
			kind: FactorKind::Totp,
			status: FactorStatus::Pending,
			secret: Some(secret),
			last_accepted_step: None,
			created_at: now,
			confirmed_at: None,
			events: Vec::new(),
		}
	}

	/// TOTP que `authentication` ya confirmó y entrega con el paso del código
	/// usado (FR-041, FR-089): nace activo y ese paso queda aceptado.
	pub fn store_totp(
		account_id: AccountId,
		secret: EncryptedSecret,
		accepted_step: i64,
		now: Timestamp,
	) -> Self {
		let mut factor = Self::begin_totp_enrollment(account_id, secret, now);
		factor.activate(Some(accepted_step), now);
		factor
	}

	/// Factor de código por correo: sin secreto, nace activo.
	pub fn store_email(account_id: AccountId, now: Timestamp) -> Self {
		let mut factor = Self {
			account_id,
			kind: FactorKind::Email,
			status: FactorStatus::Pending,
			secret: None,
			last_accepted_step: None,
			created_at: now,
			confirmed_at: None,
			events: Vec::new(),
		};
		factor.activate(None, now);
		factor
	}

	pub fn restore(restored: RestoredFactor) -> Self {
		Self {
			account_id: restored.account_id,
			kind: restored.kind,
			status: restored.status,
			secret: restored.secret,
			last_accepted_step: restored.last_accepted_step,
			created_at: restored.created_at,
			confirmed_at: restored.confirmed_at,
			events: Vec::new(),
		}
	}

	fn activate(&mut self, accepted_step: Option<i64>, now: Timestamp) {
		self.status = FactorStatus::Active;
		self.last_accepted_step = accepted_step;
		self.confirmed_at = Some(now);
		self.events.push(FactorEvent::FactorStored {
			account_id: self.account_id.clone(),
			kind: self.kind,
			at: now,
		});
	}

	/// Confirma la inscripción con el paso del primer código válido; ese
	/// código cuenta como ya aceptado (FR-089).
	pub fn confirm_totp(&mut self, accepted_step: i64, now: Timestamp) -> Result<(), FactorError> {
		if self.kind != FactorKind::Totp || self.status != FactorStatus::Pending {
			return Err(FactorError::NotPending);
		}
		self.activate(Some(accepted_step), now);
		Ok(())
	}

	/// Anota un paso aceptado de un TOTP activo; debe ser posterior al último
	/// (FR-089).
	pub fn record_accepted_step(&mut self, step: i64) -> Result<(), FactorError> {
		if self.kind != FactorKind::Totp || self.status != FactorStatus::Active {
			return Err(FactorError::NotActiveTotp);
		}
		if self.last_accepted_step.is_some_and(|last| step <= last) {
			return Err(FactorError::StepAlreadyAccepted);
		}
		self.last_accepted_step = Some(step);
		Ok(())
	}

	pub fn pull_events(&mut self) -> Vec<FactorEvent> {
		std::mem::take(&mut self.events)
	}

	pub fn account_id(&self) -> &AccountId {
		&self.account_id
	}

	pub fn kind(&self) -> FactorKind {
		self.kind
	}

	pub fn status(&self) -> FactorStatus {
		self.status
	}

	pub fn is_active(&self) -> bool {
		self.status == FactorStatus::Active
	}

	/// Secreto cifrado (solo los TOTP lo tienen).
	pub fn secret(&self) -> Option<&EncryptedSecret> {
		self.secret.as_ref()
	}

	pub fn last_accepted_step(&self) -> Option<i64> {
		self.last_accepted_step
	}

	pub fn created_at(&self) -> Timestamp {
		self.created_at
	}

	pub fn confirmed_at(&self) -> Option<Timestamp> {
		self.confirmed_at
	}
}

#[cfg(test)]
mod tests {
	use super::*;
	use crate::identity_and_accounts::domain::encrypted_secret::NONCE_LEN;

	fn id() -> AccountId {
		AccountId::generate().unwrap()
	}

	fn secret() -> EncryptedSecret {
		EncryptedSecret::seal([1; NONCE_LEN], &[2; 40]).unwrap()
	}

	fn now() -> Timestamp {
		Timestamp::from_epoch_secs(1_000)
	}

	#[test]
	fn a_new_totp_enrollment_is_pending_and_has_no_accepted_step() {
		let factor = SecondFactor::begin_totp_enrollment(id(), secret(), now());
		assert_eq!(factor.status(), FactorStatus::Pending);
		assert!(!factor.is_active());
		assert_eq!(factor.last_accepted_step(), None);
		assert_eq!(factor.confirmed_at(), None);
	}

	#[test]
	fn confirming_activates_and_marks_the_confirming_step_as_accepted() {
		let account = id();
		let mut factor = SecondFactor::begin_totp_enrollment(account.clone(), secret(), now());
		factor.confirm_totp(42, now().plus_secs(5)).unwrap();
		assert!(factor.is_active());
		assert_eq!(factor.last_accepted_step(), Some(42));
		assert_eq!(factor.confirmed_at(), Some(now().plus_secs(5)));
		assert_eq!(
			factor.pull_events(),
			vec![FactorEvent::FactorStored {
				account_id: account,
				kind: FactorKind::Totp,
				at: now().plus_secs(5)
			}]
		);
		assert!(factor.pull_events().is_empty());
		assert_eq!(factor.confirm_totp(43, now()), Err(FactorError::NotPending));
	}

	#[test]
	fn a_stored_totp_is_active_and_keeps_the_given_step() {
		let factor = SecondFactor::store_totp(id(), secret(), 7, now());
		assert!(factor.is_active());
		assert_eq!(factor.last_accepted_step(), Some(7));
	}

	#[test]
	fn the_email_factor_has_no_secret_and_is_active() {
		let factor = SecondFactor::store_email(id(), now());
		assert!(factor.is_active());
		assert!(factor.secret().is_none());
		assert_eq!(factor.kind(), FactorKind::Email);
	}

	#[test]
	fn accepted_steps_must_strictly_increase() {
		let mut factor = SecondFactor::store_totp(id(), secret(), 10, now());
		assert_eq!(
			factor.record_accepted_step(10),
			Err(FactorError::StepAlreadyAccepted)
		);
		assert_eq!(
			factor.record_accepted_step(9),
			Err(FactorError::StepAlreadyAccepted)
		);
		factor.record_accepted_step(11).unwrap();
		assert_eq!(factor.last_accepted_step(), Some(11));
	}

	#[test]
	fn only_an_active_totp_records_steps() {
		let mut pending = SecondFactor::begin_totp_enrollment(id(), secret(), now());
		assert_eq!(
			pending.record_accepted_step(1),
			Err(FactorError::NotActiveTotp)
		);
		let mut email = SecondFactor::store_email(id(), now());
		assert_eq!(
			email.record_accepted_step(1),
			Err(FactorError::NotActiveTotp)
		);
		assert_eq!(email.confirm_totp(1, now()), Err(FactorError::NotPending));
	}

	#[test]
	fn kinds_and_statuses_round_trip_through_their_text() {
		for kind in [FactorKind::Totp, FactorKind::Email] {
			assert_eq!(FactorKind::parse(kind.as_str()), Some(kind));
		}
		for status in [FactorStatus::Pending, FactorStatus::Active] {
			assert_eq!(FactorStatus::parse(status.as_str()), Some(status));
		}
		assert_eq!(FactorKind::parse("sms"), None);
		assert_eq!(FactorStatus::parse("x"), None);
	}

	#[test]
	fn debug_never_prints_the_sealed_secret() {
		let factor = SecondFactor::store_totp(id(), secret(), 7, now());
		let text = format!("{factor:?}");
		assert!(text.contains("EncryptedSecret(<redacted>)"));
	}
}
