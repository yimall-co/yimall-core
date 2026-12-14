//! Consultas de lectura sobre PostgreSQL (`AccountQuery`,
//! `AdministratorQuery`).
//!
//! Leen el estado confirmado con sentencias sueltas (sin transacción abierta
//! y sin `FOR UPDATE`, ADR-002), así que nunca bloquean a quienes escriben.
//! La consulta de cuenta **no** selecciona el hash de la contraseña ni el
//! teléfono.

use async_trait::async_trait;
use sea_orm::{ConnectionTrait, DbBackend, QueryResult, Statement};

use super::error::storage_error;
use super::pool::PgPool;
use crate::identity_and_accounts::application::ports::{
	AccountClaims, AccountQuery, AccountView, AdministratorQuery,
};
use crate::identity_and_accounts::domain::{
	AccountId, AccountState, AdminRole, AdministratorStanding, Alias, BirthDate, Email, PersonName,
};
use crate::shared_kernel::{DomainError, Timestamp};

#[derive(Clone)]
pub struct PostgresAccountQueries {
	pool: PgPool,
}

impl PostgresAccountQueries {
	pub fn new(pool: PgPool) -> Self {
		Self { pool }
	}

	pub(super) fn pool(&self) -> &PgPool {
		&self.pool
	}

	async fn one(&self, sql: &str, sub: &AccountId) -> Result<Option<QueryResult>, DomainError> {
		self.pool
			.db()
			.query_one_raw(Statement::from_sql_and_values(
				DbBackend::Postgres,
				sql,
				[sub.as_str().to_owned().into()],
			))
			.await
			.map_err(|error| storage_error(&error))
	}
}

fn corrupt() -> DomainError {
	DomainError::unavailable("un registro guardado no tiene un formato válido")
}

fn column<T: sea_orm::TryGetable>(row: &QueryResult, name: &str) -> Result<T, DomainError> {
	row.try_get_by::<T, _>(name).map_err(|_| corrupt())
}

#[async_trait]
impl AccountQuery for PostgresAccountQueries {
	async fn find_by_sub(&self, sub: &AccountId) -> Result<Option<AccountView>, DomainError> {
		let Some(row) = self
			.one(
				"SELECT sub, state, email, email_verified, given_name, family_name, \
				 to_char(birth_date, 'YYYY-MM-DD') AS birth_date, alias, \
				 extract(epoch FROM updated_at)::bigint AS updated_at \
				 FROM accounts WHERE sub = $1",
				sub,
			)
			.await?
		else {
			return Ok(None);
		};
		Ok(Some(AccountView {
			state: AccountState::parse(&column::<String>(&row, "state")?).ok_or_else(corrupt)?,
			claims: AccountClaims {
				sub: AccountId::restore(&column::<String>(&row, "sub")?).map_err(|_| corrupt())?,
				email: Email::parse(&column::<String>(&row, "email")?).map_err(|_| corrupt())?,
				email_verified: column(&row, "email_verified")?,
				given_name: PersonName::parse(&column::<String>(&row, "given_name")?)
					.map_err(|_| corrupt())?,
				family_name: PersonName::parse(&column::<String>(&row, "family_name")?)
					.map_err(|_| corrupt())?,
				birthdate: BirthDate::parse(&column::<String>(&row, "birth_date")?)
					.map_err(|_| corrupt())?,
				preferred_username: column::<Option<String>>(&row, "alias")?
					.map(|alias| Alias::parse(&alias))
					.transpose()
					.map_err(|_| corrupt())?,
				updated_at: Timestamp::from_epoch_secs(column(&row, "updated_at")?),
			},
		}))
	}
}

#[async_trait]
impl AdministratorQuery for PostgresAccountQueries {
	async fn standing_by_sub(
		&self,
		sub: &AccountId,
	) -> Result<Option<AdministratorStanding>, DomainError> {
		let Some(row) = self
			.one("SELECT state, admin_role FROM accounts WHERE sub = $1", sub)
			.await?
		else {
			return Ok(None);
		};
		Ok(Some(AdministratorStanding {
			state: AccountState::parse(&column::<String>(&row, "state")?).ok_or_else(corrupt)?,
			role: AdminRole::from_flag(column(&row, "admin_role")?),
		}))
	}
}
