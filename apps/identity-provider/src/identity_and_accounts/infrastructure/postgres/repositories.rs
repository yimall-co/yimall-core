//! Repositorios sobre PostgreSQL con las entidades SeaORM de `entity/`; la
//! traducción al dominio está en `codec.rs`.

use std::sync::Arc;

use async_trait::async_trait;
use sea_orm::sea_query::{Expr, ExprTrait, OnConflict};
use sea_orm::{
	ActiveValue::{NotSet, Set},
	ColumnTrait, Condition, ConnectionTrait, DbBackend, EntityTrait, QueryFilter, QuerySelect,
	Statement,
};

use super::codec::{
	account_from_model, account_to_active, erased_from_model, erased_to_active, to_datetime,
	to_timestamp, verification_from_model, verification_to_active,
};
use super::entity::{
	account, erased_account, registration_attempt, registration_verification, verification_send,
};
use super::error::{constraint_of, corrupt};
use super::session::Session;
use crate::identity_and_accounts::domain::{
	ALIAS_CONFLICT, Account, AccountId, AccountRepository, AccountState, Alias, Email,
	ErasedAccount, RegistrationAttemptRepository, RegistrationVerification, SendReservation,
	SourceIp, TokenHash, VerificationRepository, VerificationSendRepository, WindowUsage,
};
use crate::shared_kernel::{DomainError, Timestamp};

use super::codec::{email_change_from_model, email_change_to_active};
use super::entity::email_change;
use crate::identity_and_accounts::domain::{EmailChange, EmailChangeRepository};

/// Índices únicos de la migración de cuentas.
const ALIAS_INDEX: &str = "accounts_alias_key_occupied";
const EMAIL_INDEX: &str = "accounts_email_key";

/// Candado consultivo de transacción. La clave lleva el esquema para que dos
/// instalaciones en la misma base no se bloqueen entre sí. SQL a mano: el ORM
/// no expresa los candados consultivos.
pub(super) async fn advisory_lock(session: &Session, key: String) -> Result<(), DomainError> {
	session.track(
		session
			.txn()
			.execute_raw(Statement::from_sql_and_values(
				DbBackend::Postgres,
				"SELECT pg_advisory_xact_lock(hashtextextended(current_schema() || ':' || $1::text, 0))",
				[key.into()],
			))
			.await,
	)?;
	Ok(())
}

/// Recuento y marca más antigua de una ventana deslizante.
fn usage(
	row: Option<(i64, Option<sea_orm::prelude::DateTimeUtc>)>,
) -> Result<WindowUsage, DomainError> {
	let Some((count, oldest)) = row else {
		return Ok(WindowUsage::EMPTY);
	};
	Ok(WindowUsage {
		count: u32::try_from(count).map_err(|_| corrupt())?,
		oldest: oldest.map(to_timestamp),
	})
}

// --- Cuentas ---

pub(super) struct PgAccounts {
	session: Arc<Session>,
}

impl PgAccounts {
	pub(super) fn new(session: Arc<Session>) -> Self {
		Self { session }
	}

	/// Una cuenta por una de sus claves únicas.
	async fn fetch(
		&self,
		column: account::Column,
		value: &str,
	) -> Result<Option<Account>, DomainError> {
		let row = self.session.track(
			account::Entity::find()
				.filter(column.eq(value))
				.one(self.session.txn())
				.await,
		)?;
		row.map(account_from_model).transpose()
	}

	/// ¿Alguna cuenta con el rol `admin` cumple además `condition`?
	async fn any_administrator(&self, condition: Condition) -> Result<bool, DomainError> {
		let row = self.session.track(
			account::Entity::find()
				.select_only()
				.column(account::Column::Sub)
				.filter(account::Column::AdminRole.eq(true))
				.filter(condition)
				.into_tuple::<String>()
				.one(self.session.txn())
				.await,
		)?;
		Ok(row.is_some())
	}
}

#[async_trait]
impl AccountRepository for PgAccounts {
	async fn lock_email(&mut self, email: &Email) -> Result<(), DomainError> {
		advisory_lock(&self.session, format!("account_email:{}", email.as_str())).await
	}

	async fn lock_administrators(&mut self) -> Result<(), DomainError> {
		advisory_lock(&self.session, "administrators".to_owned()).await
	}

	async fn has_administrator(&mut self) -> Result<bool, DomainError> {
		self.any_administrator(Condition::all()).await
	}

	async fn has_active_administrator_other_than(
		&mut self,
		id: &AccountId,
	) -> Result<bool, DomainError> {
		self.any_administrator(
			Condition::all()
				.add(account::Column::State.eq(AccountState::Active.as_str()))
				.add(account::Column::Sub.ne(id.as_str())),
		)
		.await
	}

	async fn find_by_email(&mut self, email: &Email) -> Result<Option<Account>, DomainError> {
		self.fetch(account::Column::Email, email.as_str()).await
	}

	async fn find_by_id(&mut self, id: &AccountId) -> Result<Option<Account>, DomainError> {
		self.fetch(account::Column::Sub, id.as_str()).await
	}

	async fn alias_taken(
		&mut self,
		alias: &Alias,
		except: Option<&AccountId>,
	) -> Result<bool, DomainError> {
		// `deleted` va como constante y no como parámetro para que el
		// planificador pueda usar el índice parcial del alias.
		let occupied = Condition::all()
			.add(account::Column::AliasKey.eq(alias.uniqueness_key()))
			.add(
				Expr::col(account::Column::State)
					.ne(Expr::Constant(AccountState::Deleted.as_str().into())),
			)
			.add_option(except.map(|id| account::Column::Sub.ne(id.as_str())));
		let row = self.session.track(
			account::Entity::find()
				.select_only()
				.column(account::Column::Sub)
				.filter(occupied)
				.into_tuple::<String>()
				.one(self.session.txn())
				.await,
		)?;
		Ok(row.is_some())
	}

	async fn save(&mut self, account: &Account) -> Result<(), DomainError> {
		use account::Column;
		// Todas las columnas salvo la clave y el instante de alta.
		let on_conflict = OnConflict::column(Column::Sub)
			.update_columns([
				Column::State,
				Column::Origin,
				Column::Email,
				Column::EmailVerified,
				Column::AdminRole,
				Column::DeletionDueAt,
				Column::StateBeforeDeletion,
				Column::CancelLinkHash,
				Column::PasswordChangedAt,
				Column::GivenName,
				Column::FamilyName,
				Column::BirthDate,
				Column::Alias,
				Column::AliasKey,
				Column::Phone,
				Column::PasswordHash,
				Column::TermsVersion,
				Column::TermsAcceptedAt,
				Column::UpdatedAt,
			])
			.to_owned();
		let result = account::Entity::insert(account_to_active(account)?)
			.on_conflict(on_conflict)
			.exec_without_returning(self.session.txn())
			.await;
		if let Err(error) = &result {
			let conflict = match constraint_of(error).as_deref() {
				Some(ALIAS_INDEX) => Some(ALIAS_CONFLICT),
				Some(EMAIL_INDEX) => Some("email"),
				_ => None,
			};
			if let Some(detail) = conflict {
				self.session.mark_failed();
				return Err(DomainError::conflict(detail));
			}
		}
		self.session.track(result)?;
		Ok(())
	}

	/// Los factores, los códigos de respaldo y la verificación caen con la
	/// cuenta (`ON DELETE CASCADE` dentro del esquema).
	async fn erase(
		&mut self,
		account: &Account,
		erased: &ErasedAccount,
	) -> Result<(), DomainError> {
		let s = &self.session;
		s.track(
			erased_account::Entity::insert(erased_to_active(erased)?)
				.exec_without_returning(s.txn())
				.await,
		)?;
		s.track(
			verification_send::Entity::delete_many()
				.filter(verification_send::Column::Email.eq(account.email().as_str()))
				.exec(s.txn())
				.await,
		)?;
		s.track(
			account::Entity::delete_by_id(account.id().as_str().to_owned())
				.exec(s.txn())
				.await,
		)?;
		Ok(())
	}

	async fn find_by_cancel_link(
		&mut self,
		link: &TokenHash,
	) -> Result<Option<Account>, DomainError> {
		self.fetch(account::Column::CancelLinkHash, link.as_str())
			.await
	}

	async fn find_erased(&mut self, id: &AccountId) -> Result<Option<ErasedAccount>, DomainError> {
		let row = self.session.track(
			erased_account::Entity::find_by_id(id.as_str().to_owned())
				.one(self.session.txn())
				.await,
		)?;
		row.map(erased_from_model).transpose()
	}
}

// --- Cambios de correo ---

pub(super) struct PgEmailChanges {
	session: Arc<Session>,
}

impl PgEmailChanges {
	pub(super) fn new(session: Arc<Session>) -> Self {
		Self { session }
	}
}

#[async_trait]
impl EmailChangeRepository for PgEmailChanges {
	async fn find(&mut self, account: &AccountId) -> Result<Option<EmailChange>, DomainError> {
		let row = self.session.track(
			email_change::Entity::find_by_id(account.as_str().to_owned())
				.one(self.session.txn())
				.await,
		)?;
		row.map(email_change_from_model).transpose()
	}

	async fn save(&mut self, change: &EmailChange) -> Result<(), DomainError> {
		use email_change::Column;
		let on_conflict = OnConflict::column(Column::AccountId)
			.update_columns([
				Column::NewEmail,
				Column::CodeHash,
				Column::IssuedAt,
				Column::ExpiresAt,
				Column::FailedAttempts,
			])
			.to_owned();
		self.session.track(
			email_change::Entity::insert(email_change_to_active(change)?)
				.on_conflict(on_conflict)
				.exec_without_returning(self.session.txn())
				.await,
		)?;
		Ok(())
	}

	async fn delete(&mut self, account: &AccountId) -> Result<(), DomainError> {
		self.session.track(
			email_change::Entity::delete_by_id(account.as_str().to_owned())
				.exec(self.session.txn())
				.await,
		)?;
		Ok(())
	}
}

// --- Verificaciones ---

pub(super) struct PgVerifications {
	session: Arc<Session>,
}

impl PgVerifications {
	pub(super) fn new(session: Arc<Session>) -> Self {
		Self { session }
	}
}

#[async_trait]
impl VerificationRepository for PgVerifications {
	async fn find_by_browser_token(
		&mut self,
		token: &TokenHash,
	) -> Result<Option<RegistrationVerification>, DomainError> {
		let row = self.session.track(
			registration_verification::Entity::find()
				.filter(registration_verification::Column::BrowserTokenHash.eq(token.as_str()))
				.one(self.session.txn())
				.await,
		)?;
		row.map(verification_from_model).transpose()
	}

	async fn save(&mut self, verification: &RegistrationVerification) -> Result<(), DomainError> {
		use registration_verification::Column;
		let on_conflict = OnConflict::column(Column::AccountId)
			.update_columns([
				Column::Email,
				Column::CodeHash,
				Column::BrowserTokenHash,
				Column::IssuedAt,
				Column::ExpiresAt,
				Column::FailedAttempts,
				Column::ConsumedAt,
			])
			.to_owned();
		self.session.track(
			registration_verification::Entity::insert(verification_to_active(verification)?)
				.on_conflict(on_conflict)
				.exec_without_returning(self.session.txn())
				.await,
		)?;
		Ok(())
	}
}

// --- Contador de envíos por correo ---

pub(super) struct PgSends {
	session: Arc<Session>,
}

impl PgSends {
	pub(super) fn new(session: Arc<Session>) -> Self {
		Self { session }
	}
}

#[async_trait]
impl VerificationSendRepository for PgSends {
	async fn window(
		&mut self,
		email: &Email,
		since: Timestamp,
	) -> Result<WindowUsage, DomainError> {
		use verification_send::{Column, Entity};
		let s = &self.session;
		s.track(
			Entity::delete_many()
				.filter(Column::Email.eq(email.as_str()))
				.filter(Column::SentAt.lte(to_datetime(since)?))
				.exec(s.txn())
				.await,
		)?;
		let row = s.track(
			Entity::find()
				.select_only()
				.column_as(Column::Id.count(), "n")
				.column_as(Column::SentAt.min(), "oldest")
				.filter(Column::Email.eq(email.as_str()))
				.into_tuple()
				.one(s.txn())
				.await,
		)?;
		usage(row)
	}

	async fn reserve(
		&mut self,
		email: &Email,
		at: Timestamp,
	) -> Result<SendReservation, DomainError> {
		let row = verification_send::ActiveModel {
			id: NotSet,
			email: Set(email.as_str().to_owned()),
			sent_at: Set(to_datetime(at)?),
		};
		let saved = self.session.track(
			verification_send::Entity::insert(row)
				.exec_with_returning(self.session.txn())
				.await,
		)?;
		Ok(SendReservation(saved.id))
	}

	async fn release(&mut self, reservation: SendReservation) -> Result<(), DomainError> {
		self.session.track(
			verification_send::Entity::delete_many()
				.filter(verification_send::Column::Id.eq(reservation.0))
				.exec(self.session.txn())
				.await,
		)?;
		Ok(())
	}
}

// --- Intentos de autorregistro por IP ---

pub(super) struct PgAttempts {
	session: Arc<Session>,
}

impl PgAttempts {
	pub(super) fn new(session: Arc<Session>) -> Self {
		Self { session }
	}
}

#[async_trait]
impl RegistrationAttemptRepository for PgAttempts {
	async fn lock_window(
		&mut self,
		ip: &SourceIp,
		since: Timestamp,
	) -> Result<WindowUsage, DomainError> {
		use registration_attempt::{Column, Entity};
		let s = &self.session;
		advisory_lock(s, format!("registration_ip:{ip}")).await?;
		// Purga de todos los vencidos (índice por `attempted_at`).
		s.track(
			Entity::delete_many()
				.filter(Column::AttemptedAt.lte(to_datetime(since)?))
				.exec(s.txn())
				.await,
		)?;
		let row = s.track(
			Entity::find()
				.select_only()
				.column_as(Column::Id.count(), "n")
				.column_as(Column::AttemptedAt.min(), "oldest")
				.filter(Column::Ip.eq(ip.to_string()))
				.into_tuple()
				.one(s.txn())
				.await,
		)?;
		usage(row)
	}

	async fn record(&mut self, ip: &SourceIp, at: Timestamp) -> Result<(), DomainError> {
		let row = registration_attempt::ActiveModel {
			id: NotSet,
			ip: Set(ip.to_string()),
			attempted_at: Set(to_datetime(at)?),
		};
		self.session.track(
			registration_attempt::Entity::insert(row)
				.exec_without_returning(self.session.txn())
				.await,
		)?;
		Ok(())
	}
}
