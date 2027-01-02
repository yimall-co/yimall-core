//! Consultas de lectura sobre PostgreSQL (`AccountQuery`,
//! `AdministratorQuery`).
//!
//! Leen el estado confirmado con sentencias sueltas (sin transacción abierta
//! y sin `FOR UPDATE`, ADR-002), así que nunca bloquean a quienes escriben.
//! La consulta de cuenta **no** selecciona el hash de la contraseña ni el
//! teléfono.

use async_trait::async_trait;
use sea_orm::{EntityTrait, QuerySelect};

use super::codec::{birth_date_from, to_timestamp};
use super::entity::account;
use super::error::{corrupt, storage_error};
use super::pool::PgPool;
use crate::identity_and_accounts::application::ports::{
	AccountClaims, AccountQuery, AccountView, AdministratorQuery,
};
use crate::identity_and_accounts::domain::{
	AccountId, AccountState, AdminRole, AdministratorStanding, Alias, Email, PersonName,
};
use crate::shared_kernel::DomainError;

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
}

#[async_trait]
impl AccountQuery for PostgresAccountQueries {
	async fn find_by_sub(&self, sub: &AccountId) -> Result<Option<AccountView>, DomainError> {
		let Some(row) = account::Entity::find_by_id(sub.as_str().to_owned())
			.into_partial_model::<account::ClaimsRow>()
			.one(self.pool.db())
			.await
			.map_err(|error| storage_error(&error))?
		else {
			return Ok(None);
		};
		Ok(Some(AccountView {
			state: AccountState::parse(&row.state).ok_or_else(corrupt)?,
			password_changed_at: row.password_changed_at.map(to_timestamp),
			claims: AccountClaims {
				sub: AccountId::restore(&row.sub).map_err(|_| corrupt())?,
				email: Email::parse(&row.email).map_err(|_| corrupt())?,
				email_verified: row.email_verified,
				given_name: PersonName::parse(&row.given_name).map_err(|_| corrupt())?,
				family_name: PersonName::parse(&row.family_name).map_err(|_| corrupt())?,
				birthdate: birth_date_from(row.birth_date)?,
				preferred_username: row
					.alias
					.map(|alias| Alias::parse(&alias))
					.transpose()
					.map_err(|_| corrupt())?,
				updated_at: to_timestamp(row.updated_at),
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
		let Some((state, admin_role)) = account::Entity::find_by_id(sub.as_str().to_owned())
			.select_only()
			.column(account::Column::State)
			.column(account::Column::AdminRole)
			.into_tuple::<(String, bool)>()
			.one(self.pool.db())
			.await
			.map_err(|error| storage_error(&error))?
		else {
			return Ok(None);
		};
		Ok(Some(AdministratorStanding {
			state: AccountState::parse(&state).ok_or_else(corrupt)?,
			role: AdminRole::from_flag(admin_role),
		}))
	}
}
