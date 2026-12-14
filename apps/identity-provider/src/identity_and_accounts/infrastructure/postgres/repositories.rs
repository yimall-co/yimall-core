//! Repositorios sobre PostgreSQL. SQL crudo parametrizado a través de SeaORM:
//! los instantes viajan como segundos de época (`to_timestamp` al escribir,
//! `extract(epoch …)` al leer) y los valores nunca se interpolan en el SQL.

use std::sync::Arc;

use async_trait::async_trait;
use sea_orm::{ConnectionTrait, DbBackend, QueryResult, Statement, Value};

use super::error::constraint_of;
use super::session::Session;
use crate::identity_and_accounts::domain::{
	ALIAS_CONFLICT, Account, AccountId, AccountOrigin, AccountRepository, AccountState, AdminRole,
	Alias, BirthDate, Email, PasswordHash, PersonName, Phone, Profile,
	RegistrationAttemptRepository, RegistrationVerification, RestoredAccount, RestoredVerification,
	SendReservation, SourceIp, TermsAcceptance, TokenHash, VerificationRepository,
	VerificationSendRepository, WindowUsage,
};
use crate::shared_kernel::{DomainError, Timestamp};

/// Índices únicos de la migración de cuentas.
const ALIAS_INDEX: &str = "accounts_alias_key_occupied";
const EMAIL_INDEX: &str = "accounts_email_key";

pub(super) fn statement(sql: &str, values: impl IntoIterator<Item = Value>) -> Statement {
	Statement::from_sql_and_values(DbBackend::Postgres, sql, values)
}

pub(super) fn corrupt() -> DomainError {
	DomainError::unavailable("un registro guardado no tiene un formato válido")
}

pub(super) fn ts(secs: i64) -> Timestamp {
	Timestamp::from_epoch_secs(secs)
}

/// Candado consultivo de transacción. La clave lleva el esquema para que dos
/// instalaciones en la misma base no se bloqueen entre sí.
pub(super) async fn advisory_lock(session: &Session, key: String) -> Result<(), DomainError> {
	session.track(
		session
			.txn()
			.execute_raw(statement(
				"SELECT pg_advisory_xact_lock(hashtextextended(current_schema() || ':' || $1::text, 0))",
				[key.into()],
			))
			.await,
	)?;
	Ok(())
}

fn usage(session: &Session, row: Option<QueryResult>) -> Result<WindowUsage, DomainError> {
	let Some(row) = row else {
		return Ok(WindowUsage::EMPTY);
	};
	let count: i64 = session.track(row.try_get_by("n"))?;
	let oldest: Option<i64> = session.track(row.try_get_by("oldest"))?;
	Ok(WindowUsage {
		count: u32::try_from(count).map_err(|_| corrupt())?,
		oldest: oldest.map(ts),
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

	/// Una cuenta por una de sus claves únicas (`column` es una constante del
	/// código, nunca un dato recibido).
	async fn fetch(&self, column: &str, value: String) -> Result<Option<Account>, DomainError> {
		let row = self.session.track(
			self.session
				.txn()
				.query_one_raw(statement(
					&format!(
						"SELECT sub, state, origin, email, email_verified, admin_role, given_name, \
						 family_name, to_char(birth_date, 'YYYY-MM-DD') AS birth_date, alias, phone, \
						 password_hash, terms_version, \
						 extract(epoch FROM terms_accepted_at)::bigint AS terms_accepted_at, \
						 extract(epoch FROM created_at)::bigint AS created_at, \
						 extract(epoch FROM updated_at)::bigint AS updated_at \
						 FROM accounts WHERE {column} = $1"
					),
					[value.into()],
				))
				.await,
		)?;
		row.map(|row| self.account_from(&row)).transpose()
	}

	fn account_from(&self, row: &QueryResult) -> Result<Account, DomainError> {
		let s = &self.session;
		let text = |column: &str| s.track(row.try_get_by::<String, _>(column));
		let optional = |column: &str| s.track(row.try_get_by::<Option<String>, _>(column));
		let secs = |column: &str| s.track(row.try_get_by::<i64, _>(column));
		let profile = Profile::restore(
			Email::parse(&text("email")?).map_err(|_| corrupt())?,
			PersonName::parse(&text("given_name")?).map_err(|_| corrupt())?,
			PersonName::parse(&text("family_name")?).map_err(|_| corrupt())?,
			BirthDate::parse(&text("birth_date")?).map_err(|_| corrupt())?,
			optional("alias")?
				.map(|alias| Alias::parse(&alias))
				.transpose()
				.map_err(|_| corrupt())?,
			optional("phone")?
				.map(|phone| Phone::parse(&phone))
				.transpose()
				.map_err(|_| corrupt())?,
		);
		Ok(Account::restore(RestoredAccount {
			id: AccountId::restore(&text("sub")?).map_err(|_| corrupt())?,
			state: AccountState::parse(&text("state")?).ok_or_else(corrupt)?,
			origin: AccountOrigin::parse(&text("origin")?).ok_or_else(corrupt)?,
			email_verified: s.track(row.try_get_by::<bool, _>("email_verified"))?,
			admin_role: AdminRole::from_flag(s.track(row.try_get_by::<bool, _>("admin_role"))?),
			profile,
			password_hash: PasswordHash::restore(&text("password_hash")?).map_err(|_| corrupt())?,
			terms: TermsAcceptance::new(text("terms_version")?, ts(secs("terms_accepted_at")?)),
			created_at: ts(secs("created_at")?),
			updated_at: ts(secs("updated_at")?),
		}))
	}
}

#[async_trait]
impl AccountRepository for PgAccounts {
	async fn lock_email(&mut self, email: &Email) -> Result<(), DomainError> {
		advisory_lock(&self.session, format!("account_email:{}", email.as_str())).await
	}

	async fn find_by_email(&mut self, email: &Email) -> Result<Option<Account>, DomainError> {
		self.fetch("email", email.as_str().to_owned()).await
	}

	async fn find_by_id(&mut self, id: &AccountId) -> Result<Option<Account>, DomainError> {
		self.fetch("sub", id.as_str().to_owned()).await
	}

	async fn alias_taken(
		&mut self,
		alias: &Alias,
		except: Option<&AccountId>,
	) -> Result<bool, DomainError> {
		let row = self.session.track(
			self.session
				.txn()
				.query_one_raw(statement(
					"SELECT 1 AS taken FROM accounts \
					 WHERE alias_key = $1 AND state <> 'deleted' \
					 AND ($2::text IS NULL OR sub <> $2::text) LIMIT 1",
					[
						alias.uniqueness_key().into(),
						except.map(|id| id.as_str().to_owned()).into(),
					],
				))
				.await,
		)?;
		Ok(row.is_some())
	}

	async fn save(&mut self, account: &Account) -> Result<(), DomainError> {
		let profile = account.profile();
		let result = self
			.session
			.txn()
			.execute_raw(statement(
				"INSERT INTO accounts (sub, state, origin, email, email_verified, admin_role, \
				 given_name, family_name, birth_date, alias, alias_key, phone, password_hash, terms_version, \
				 terms_accepted_at, created_at, updated_at) \
				 VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9::date, $10, $11, $12, $13, $14, \
				 to_timestamp($15::bigint), to_timestamp($16::bigint), to_timestamp($17::bigint)) \
				 ON CONFLICT (sub) DO UPDATE SET state = EXCLUDED.state, origin = EXCLUDED.origin, \
				 email = EXCLUDED.email, email_verified = EXCLUDED.email_verified, \
				 admin_role = EXCLUDED.admin_role, given_name = EXCLUDED.given_name, family_name = EXCLUDED.family_name, \
				 birth_date = EXCLUDED.birth_date, alias = EXCLUDED.alias, \
				 alias_key = EXCLUDED.alias_key, phone = EXCLUDED.phone, \
				 password_hash = EXCLUDED.password_hash, terms_version = EXCLUDED.terms_version, \
				 terms_accepted_at = EXCLUDED.terms_accepted_at, updated_at = EXCLUDED.updated_at",
				[
					account.id().as_str().to_owned().into(),
					account.state().as_str().to_owned().into(),
					account.origin().as_str().to_owned().into(),
					profile.email().as_str().to_owned().into(),
					account.email_verified().into(),
					account.admin_role().is_granted().into(),
					profile.given_name().as_str().to_owned().into(),
					profile.family_name().as_str().to_owned().into(),
					profile.birth_date().date().to_iso().into(),
					profile.alias().map(|a| a.as_str().to_owned()).into(),
					profile.alias().map(Alias::uniqueness_key).into(),
					profile.phone().map(|p| p.as_str().to_owned()).into(),
					account.password_hash().as_phc().to_owned().into(),
					account.terms().version().to_owned().into(),
					account.terms().accepted_at().epoch_secs().into(),
					account.created_at().epoch_secs().into(),
					account.updated_at().epoch_secs().into(),
				],
			))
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
		let s = &self.session;
		let row = s.track(
			s.txn()
				.query_one_raw(statement(
					"SELECT account_id, email, code_hash, browser_token_hash, \
					 extract(epoch FROM issued_at)::bigint AS issued_at, \
					 extract(epoch FROM expires_at)::bigint AS expires_at, \
					 failed_attempts, extract(epoch FROM consumed_at)::bigint AS consumed_at \
					 FROM registration_verifications WHERE browser_token_hash = $1",
					[token.as_str().to_owned().into()],
				))
				.await,
		)?;
		let Some(row) = row else {
			return Ok(None);
		};
		let text = |column: &str| s.track(row.try_get_by::<String, _>(column));
		let failed: i32 = s.track(row.try_get_by("failed_attempts"))?;
		let consumed: Option<i64> = s.track(row.try_get_by("consumed_at"))?;
		Ok(Some(RegistrationVerification::restore(
			RestoredVerification {
				account_id: AccountId::restore(&text("account_id")?).map_err(|_| corrupt())?,
				email: Email::parse(&text("email")?).map_err(|_| corrupt())?,
				code_hash: PasswordHash::restore(&text("code_hash")?).map_err(|_| corrupt())?,
				browser_token_hash: TokenHash::restore(&text("browser_token_hash")?)
					.map_err(|_| corrupt())?,
				issued_at: ts(s.track(row.try_get_by::<i64, _>("issued_at"))?),
				expires_at: ts(s.track(row.try_get_by::<i64, _>("expires_at"))?),
				failed_attempts: u32::try_from(failed).map_err(|_| corrupt())?,
				consumed_at: consumed.map(ts),
			},
		)))
	}

	async fn save(&mut self, verification: &RegistrationVerification) -> Result<(), DomainError> {
		self.session.track(
			self.session
				.txn()
				.execute_raw(statement(
					"INSERT INTO registration_verifications (account_id, email, code_hash, \
					 browser_token_hash, issued_at, expires_at, failed_attempts, consumed_at) \
					 VALUES ($1, $2, $3, $4, to_timestamp($5::bigint), to_timestamp($6::bigint), \
					 $7, to_timestamp($8::bigint)) \
					 ON CONFLICT (account_id) DO UPDATE SET email = EXCLUDED.email, \
					 code_hash = EXCLUDED.code_hash, \
					 browser_token_hash = EXCLUDED.browser_token_hash, \
					 issued_at = EXCLUDED.issued_at, expires_at = EXCLUDED.expires_at, \
					 failed_attempts = EXCLUDED.failed_attempts, consumed_at = EXCLUDED.consumed_at",
					[
						verification.account_id().as_str().to_owned().into(),
						verification.email().as_str().to_owned().into(),
						verification.code_hash().as_phc().to_owned().into(),
						verification.browser_token_hash().as_str().to_owned().into(),
						verification.issued_at().epoch_secs().into(),
						verification.expires_at().epoch_secs().into(),
						i32::try_from(verification.failed_attempts())
							.unwrap_or(i32::MAX)
							.into(),
						verification.consumed_at().map(|at| at.epoch_secs()).into(),
					],
				))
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
		let s = &self.session;
		s.track(
			s.txn()
				.execute_raw(statement(
					"DELETE FROM verification_sends WHERE email = $1 \
					 AND sent_at <= to_timestamp($2::bigint)",
					[email.as_str().to_owned().into(), since.epoch_secs().into()],
				))
				.await,
		)?;
		let row = s.track(
			s.txn()
				.query_one_raw(statement(
					"SELECT count(*)::bigint AS n, \
					 extract(epoch FROM min(sent_at))::bigint AS oldest \
					 FROM verification_sends WHERE email = $1",
					[email.as_str().to_owned().into()],
				))
				.await,
		)?;
		usage(s, row)
	}

	async fn reserve(
		&mut self,
		email: &Email,
		at: Timestamp,
	) -> Result<SendReservation, DomainError> {
		let s = &self.session;
		let row = s.track(
			s.txn()
				.query_one_raw(statement(
					"INSERT INTO verification_sends (email, sent_at) \
					 VALUES ($1, to_timestamp($2::bigint)) RETURNING id",
					[email.as_str().to_owned().into(), at.epoch_secs().into()],
				))
				.await,
		)?;
		let row = row.ok_or_else(corrupt)?;
		Ok(SendReservation(s.track(row.try_get_by::<i64, _>("id"))?))
	}

	async fn release(&mut self, reservation: SendReservation) -> Result<(), DomainError> {
		self.session.track(
			self.session
				.txn()
				.execute_raw(statement(
					"DELETE FROM verification_sends WHERE id = $1",
					[reservation.0.into()],
				))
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
		let s = &self.session;
		advisory_lock(s, format!("registration_ip:{ip}")).await?;
		// Purga de todos los vencidos (índice por `attempted_at`).
		s.track(
			s.txn()
				.execute_raw(statement(
					"DELETE FROM registration_attempts WHERE attempted_at <= to_timestamp($1::bigint)",
					[since.epoch_secs().into()],
				))
				.await,
		)?;
		let row = s.track(
			s.txn()
				.query_one_raw(statement(
					"SELECT count(*)::bigint AS n, \
					 extract(epoch FROM min(attempted_at))::bigint AS oldest \
					 FROM registration_attempts WHERE ip = $1",
					[ip.to_string().into()],
				))
				.await,
		)?;
		usage(s, row)
	}

	async fn record(&mut self, ip: &SourceIp, at: Timestamp) -> Result<(), DomainError> {
		self.session.track(
			self.session
				.txn()
				.execute_raw(statement(
					"INSERT INTO registration_attempts (ip, attempted_at) \
					 VALUES ($1, to_timestamp($2::bigint))",
					[ip.to_string().into(), at.epoch_secs().into()],
				))
				.await,
		)?;
		Ok(())
	}
}
