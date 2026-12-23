//! Repositorios PostgreSQL de segundos factores y códigos de respaldo
//! (US-012). Mismo estilo que `repositories.rs`: entidades SeaORM y secretos
//! solo como `bytea` cifrado o hash.

use std::sync::Arc;

use async_trait::async_trait;
use sea_orm::sea_query::OnConflict;
use sea_orm::{ColumnTrait, EntityTrait, QueryFilter, QueryOrder};

use super::codec::{
	backup_codes_from_models, backup_codes_to_active, factor_from_model, factor_to_active,
};
use super::entity::{backup_code, second_factor};
use super::repositories::advisory_lock;
use super::session::Session;
use crate::identity_and_accounts::domain::{
	AccountId, BackupCodeRepository, BackupCodeSet, FactorKind, SecondFactor,
	SecondFactorRepository,
};
use crate::shared_kernel::DomainError;

pub(super) struct PgSecondFactors {
	session: Arc<Session>,
}

impl PgSecondFactors {
	pub(super) fn new(session: Arc<Session>) -> Self {
		Self { session }
	}
}

#[async_trait]
impl SecondFactorRepository for PgSecondFactors {
	async fn lock_account(&mut self, account: &AccountId) -> Result<(), DomainError> {
		advisory_lock(&self.session, format!("account_factors:{account}")).await
	}

	async fn find(
		&mut self,
		account: &AccountId,
		kind: FactorKind,
	) -> Result<Option<SecondFactor>, DomainError> {
		let row = self.session.track(
			second_factor::Entity::find()
				.filter(second_factor::Column::AccountId.eq(account.as_str()))
				.filter(second_factor::Column::Kind.eq(kind.as_str()))
				.one(self.session.txn())
				.await,
		)?;
		row.map(factor_from_model).transpose()
	}

	async fn list(&mut self, account: &AccountId) -> Result<Vec<SecondFactor>, DomainError> {
		let rows = self.session.track(
			second_factor::Entity::find()
				.filter(second_factor::Column::AccountId.eq(account.as_str()))
				.order_by_asc(second_factor::Column::Kind)
				.all(self.session.txn())
				.await,
		)?;
		rows.into_iter().map(factor_from_model).collect()
	}

	async fn save(&mut self, factor: &SecondFactor) -> Result<(), DomainError> {
		use second_factor::Column;
		let on_conflict = OnConflict::columns([Column::AccountId, Column::Kind])
			.update_columns([
				Column::Status,
				Column::SecretEncrypted,
				Column::LastAcceptedStep,
				Column::CreatedAt,
				Column::ConfirmedAt,
			])
			.to_owned();
		self.session.track(
			second_factor::Entity::insert(factor_to_active(factor)?)
				.on_conflict(on_conflict)
				.exec_without_returning(self.session.txn())
				.await,
		)?;
		Ok(())
	}
}

pub(super) struct PgBackupCodes {
	session: Arc<Session>,
}

impl PgBackupCodes {
	pub(super) fn new(session: Arc<Session>) -> Self {
		Self { session }
	}
}

#[async_trait]
impl BackupCodeRepository for PgBackupCodes {
	async fn find(&mut self, account: &AccountId) -> Result<Option<BackupCodeSet>, DomainError> {
		let rows = self.session.track(
			backup_code::Entity::find()
				.filter(backup_code::Column::AccountId.eq(account.as_str()))
				.order_by_asc(backup_code::Column::Slot)
				.all(self.session.txn())
				.await,
		)?;
		backup_codes_from_models(account, rows)
	}

	async fn save(&mut self, set: &BackupCodeSet) -> Result<(), DomainError> {
		let s = &self.session;
		let rows = backup_codes_to_active(set)?;
		s.track(
			backup_code::Entity::delete_many()
				.filter(backup_code::Column::AccountId.eq(set.account_id().as_str()))
				.exec(s.txn())
				.await,
		)?;
		for row in rows {
			s.track(
				backup_code::Entity::insert(row)
					.exec_without_returning(s.txn())
					.await,
			)?;
		}
		Ok(())
	}
}
