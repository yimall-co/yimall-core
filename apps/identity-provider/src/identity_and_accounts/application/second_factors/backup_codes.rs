//! Generación de los códigos de respaldo (FR-042, decisión 12 del ODD).

use std::sync::Arc;

use super::{FactorsError, active_account, caller, entropy_failure, record_factor_events};
use crate::identity_and_accounts::application::ports::{Clock, PasswordHasher, UnitOfWork};
use crate::identity_and_accounts::domain::{
	AccountId, AuditKind, BackupCodeSet, BackupCodeValue, RequestContext,
};

/// Genera 10 códigos de respaldo y reemplaza los anteriores (FR-042: solo
/// los nuevos son válidos). Devuelve los códigos en claro **una sola vez**;
/// se guardan solo como hash Argon2id.
#[derive(Clone)]
pub struct GenerateBackupCodes {
	clock: Arc<dyn Clock>,
	hasher: Arc<dyn PasswordHasher>,
	unit_of_work: Arc<dyn UnitOfWork>,
}

impl GenerateBackupCodes {
	pub fn new(
		clock: Arc<dyn Clock>,
		hasher: Arc<dyn PasswordHasher>,
		unit_of_work: Arc<dyn UnitOfWork>,
	) -> Self {
		Self {
			clock,
			hasher,
			unit_of_work,
		}
	}

	pub async fn execute(
		&self,
		account_id: &AccountId,
	) -> Result<Vec<BackupCodeValue>, FactorsError> {
		self.execute_with_context(account_id, &RequestContext::none())
			.await
	}

	/// Como [`GenerateBackupCodes::execute`], con la IP y el navegador que van
	/// a la auditoría (`backup_codes_generated`, misma transacción).
	pub async fn execute_with_context(
		&self,
		account_id: &AccountId,
		context: &RequestContext,
	) -> Result<Vec<BackupCodeValue>, FactorsError> {
		let codes = BackupCodeValue::generate_batch().map_err(entropy_failure)?;
		// El hash (caro) se calcula antes de abrir la transacción.
		let mut hashes = Vec::with_capacity(codes.len());
		for code in &codes {
			hashes.push(self.hasher.hash(&code.as_candidate()).await?);
		}

		let mut tx = self.unit_of_work.begin().await?;
		tx.second_factors().lock_account(account_id).await?;
		active_account(tx.as_mut(), account_id)
			.await?
			.ok_or(FactorsError::AccountNotActive)?;
		let mut set =
			BackupCodeSet::issue(account_id.clone(), hashes, self.clock.now()).map_err(|_| {
				FactorsError::Unavailable(crate::shared_kernel::DomainError::unavailable(
					"el conjunto de códigos de respaldo no es válido",
				))
			})?;
		tx.backup_codes().save(&set).await?;
		record_factor_events(
			tx.as_mut(),
			set.pull_events(),
			AuditKind::SecondFactorEnrolled,
			&caller(),
			context,
		)
		.await?;
		tx.commit().await?;
		Ok(codes)
	}
}
