//! Repositorios PostgreSQL de segundos factores y códigos de respaldo
//! (US-012). Mismo estilo que `repositories.rs`: SQL parametrizado, instantes
//! como segundos de época y secretos solo como `bytea` cifrado o hash.

use std::sync::Arc;

use async_trait::async_trait;
use sea_orm::ConnectionTrait;

use super::repositories::{advisory_lock, corrupt, statement, ts};
use super::session::Session;
use crate::identity_and_accounts::domain::{
	AccountId, BACKUP_CODE_COUNT, BackupCodeEntry, BackupCodeRepository, BackupCodeSet,
	EncryptedSecret, FactorKind, FactorStatus, PasswordHash, RestoredFactor, SecondFactor,
	SecondFactorRepository,
};
use crate::shared_kernel::{DomainError, Timestamp};

const FACTOR_COLUMNS: &str = "account_id, kind, status, secret_encrypted, last_accepted_step, \
	extract(epoch FROM created_at)::bigint AS created_at, \
	extract(epoch FROM confirmed_at)::bigint AS confirmed_at";

pub(super) struct PgSecondFactors {
	session: Arc<Session>,
}

impl PgSecondFactors {
	pub(super) fn new(session: Arc<Session>) -> Self {
		Self { session }
	}

	fn factor_from(&self, row: &sea_orm::QueryResult) -> Result<SecondFactor, DomainError> {
		let s = &self.session;
		let text = |column: &str| s.track(row.try_get_by::<String, _>(column));
		let secret: Option<Vec<u8>> = s.track(row.try_get_by("secret_encrypted"))?;
		let confirmed: Option<i64> = s.track(row.try_get_by("confirmed_at"))?;
		Ok(SecondFactor::restore(RestoredFactor {
			account_id: AccountId::restore(&text("account_id")?).map_err(|_| corrupt())?,
			kind: FactorKind::parse(&text("kind")?).ok_or_else(corrupt)?,
			status: FactorStatus::parse(&text("status")?).ok_or_else(corrupt)?,
			secret: secret
				.map(EncryptedSecret::restore)
				.transpose()
				.map_err(|_| corrupt())?,
			last_accepted_step: s.track(row.try_get_by("last_accepted_step"))?,
			created_at: ts(s.track(row.try_get_by::<i64, _>("created_at"))?),
			confirmed_at: confirmed.map(ts),
		}))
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
		let s = &self.session;
		let row = s.track(
			s.txn()
				.query_one_raw(statement(
					&format!(
						"SELECT {FACTOR_COLUMNS} FROM second_factors \
						 WHERE account_id = $1 AND kind = $2"
					),
					[
						account.as_str().to_owned().into(),
						kind.as_str().to_owned().into(),
					],
				))
				.await,
		)?;
		row.map(|row| self.factor_from(&row)).transpose()
	}

	async fn list(&mut self, account: &AccountId) -> Result<Vec<SecondFactor>, DomainError> {
		let s = &self.session;
		let rows = s.track(
			s.txn()
				.query_all_raw(statement(
					&format!(
						"SELECT {FACTOR_COLUMNS} FROM second_factors \
						 WHERE account_id = $1 ORDER BY kind"
					),
					[account.as_str().to_owned().into()],
				))
				.await,
		)?;
		rows.iter().map(|row| self.factor_from(row)).collect()
	}

	async fn save(&mut self, factor: &SecondFactor) -> Result<(), DomainError> {
		let s = &self.session;
		s.track(
			s.txn()
				.execute_raw(statement(
					"INSERT INTO second_factors (account_id, kind, status, secret_encrypted, \
					 last_accepted_step, created_at, confirmed_at) \
					 VALUES ($1, $2, $3, $4, $5, to_timestamp($6::bigint), to_timestamp($7::bigint)) \
					 ON CONFLICT (account_id, kind) DO UPDATE SET status = EXCLUDED.status, \
					 secret_encrypted = EXCLUDED.secret_encrypted, \
					 last_accepted_step = EXCLUDED.last_accepted_step, \
					 created_at = EXCLUDED.created_at, confirmed_at = EXCLUDED.confirmed_at",
					[
						factor.account_id().as_str().to_owned().into(),
						factor.kind().as_str().to_owned().into(),
						factor.status().as_str().to_owned().into(),
						factor.secret().map(|s| s.as_bytes().to_vec()).into(),
						factor.last_accepted_step().into(),
						factor.created_at().epoch_secs().into(),
						factor.confirmed_at().map(|at| at.epoch_secs()).into(),
					],
				))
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
		let s = &self.session;
		let rows = s.track(
			s.txn()
				.query_all_raw(statement(
					"SELECT code_hash, extract(epoch FROM issued_at)::bigint AS issued_at, \
					 extract(epoch FROM used_at)::bigint AS used_at \
					 FROM backup_codes WHERE account_id = $1 ORDER BY slot",
					[account.as_str().to_owned().into()],
				))
				.await,
		)?;
		if rows.is_empty() {
			return Ok(None);
		}
		let mut issued_at: Option<Timestamp> = None;
		let mut entries = Vec::with_capacity(BACKUP_CODE_COUNT);
		for row in &rows {
			let hash: String = s.track(row.try_get_by("code_hash"))?;
			let used: Option<i64> = s.track(row.try_get_by("used_at"))?;
			issued_at = Some(ts(s.track(row.try_get_by::<i64, _>("issued_at"))?));
			entries.push(BackupCodeEntry::restore(
				PasswordHash::restore(&hash).map_err(|_| corrupt())?,
				used.map(ts),
			));
		}
		let issued_at = issued_at.ok_or_else(corrupt)?;
		BackupCodeSet::restore(account.clone(), issued_at, entries)
			.map(Some)
			.map_err(|_| corrupt())
	}

	async fn save(&mut self, set: &BackupCodeSet) -> Result<(), DomainError> {
		let s = &self.session;
		s.track(
			s.txn()
				.execute_raw(statement(
					"DELETE FROM backup_codes WHERE account_id = $1",
					[set.account_id().as_str().to_owned().into()],
				))
				.await,
		)?;
		for (slot, entry) in set.entries().iter().enumerate() {
			let slot = i16::try_from(slot).map_err(|_| corrupt())?;
			s.track(
				s.txn()
					.execute_raw(statement(
						"INSERT INTO backup_codes (account_id, slot, code_hash, issued_at, used_at) \
						 VALUES ($1, $2, $3, to_timestamp($4::bigint), to_timestamp($5::bigint))",
						[
							set.account_id().as_str().to_owned().into(),
							slot.into(),
							entry.hash().as_phc().to_owned().into(),
							set.issued_at().epoch_secs().into(),
							entry.used_at().map(|at| at.epoch_secs()).into(),
						],
					))
					.await,
			)?;
		}
		Ok(())
	}
}
