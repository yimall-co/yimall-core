//! Repositories over PostgreSQL with the SeaORM entities of `entity/`; the
//! translation to the domain is in `codec.rs`. Raw SQL remains only for the
//! advisory lock and the batched purge.

use std::sync::Arc;

use async_trait::async_trait;
use sea_orm::sea_query::{Alias, Expr, ExprTrait, Func, LockBehavior, LockType, OnConflict};
use sea_orm::{
	ActiveValue::{NotSet, Set},
	ColumnTrait, ConnectionTrait, DbBackend, EntityTrait, QueryFilter, QueryOrder, QuerySelect,
	Statement,
};

use super::codec::{
	code_from_model, code_to_active, known_from_model, known_to_active, pending_from_model,
	pending_to_active, recovery_from_model, recovery_to_active, session_from_model,
	session_to_active, to_datetime, to_timestamp,
};
use super::entity::{
	email_code, email_code_send, known_browser, login_block, login_failure, password_recovery,
	pending_login, session,
};
use super::error::{constraint_of, corrupt};
use super::session::Session as PgSession;
use crate::authentication::domain::{
	AttemptKey, BROWSER_ACCOUNT_CONFLICT, BROWSER_SLOT_CONFLICT, BrowserIdHash, COOKIE_CONFLICT,
	EmailCode, EmailCodeRepository, KNOWN_BROWSER_SECS, KnownBrowser, KnownBrowserRepository,
	LockoutPolicy, LoginAttemptRepository, PENDING_LOGIN_SECS, PasswordRecovery, PendingLogin,
	PendingLoginHash, PendingLoginRepository, RECOVERY_SECS, RecoveryHash, RecoveryRepository,
	SendLimit, Session, SessionCookieHash, SessionId, SessionRepository, Subject,
};
use crate::shared_kernel::{DomainError, Timestamp};

/// Unique indexes of the sessions migration.
const COOKIE_INDEX: &str = "sessions_cookie_hash_key";
const BROWSER_ACCOUNT_INDEX: &str = "sessions_open_account_browser_key";
const BROWSER_SLOT_INDEX: &str = "sessions_open_browser_slot_key";

/// Advisory transaction lock. The key carries the schema so two installations
/// in the same database do not block each other. Raw SQL (ADR-005): SeaORM
/// does not express advisory locks.
async fn advisory_lock(session: &PgSession, key: String) -> Result<(), DomainError> {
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

// --- Sessions ---

/// Deletes at most `limit` rows of `table` that match `expired`, whose only
/// parameter is the instant `cutoff`. A row another transaction holds is
/// skipped, not waited for: the next run takes it. `table` and `expired` are
/// literals of this module, never input.
///
/// Raw SQL (ADR-005): SeaORM expresses neither `ctid` nor `ARRAY(subquery)`,
/// which makes the locking subquery run once; an `IN (subquery ... LIMIT)` may
/// be re-evaluated per row and delete more than `limit`.
async fn delete_batch(
	session: &PgSession,
	table: &'static str,
	expired: &'static str,
	cutoff: Timestamp,
	limit: usize,
) -> Result<u64, DomainError> {
	let limit = i64::try_from(limit).unwrap_or(i64::MAX);
	let result = session.track(
		session
			.txn()
			.execute_raw(Statement::from_sql_and_values(
				DbBackend::Postgres,
				format!(
					"DELETE FROM {table} WHERE ctid = ANY(ARRAY(SELECT ctid FROM {table} \
					 WHERE {expired} LIMIT $2 FOR UPDATE SKIP LOCKED))"
				),
				[cutoff.epoch_secs().into(), limit.into()],
			))
			.await,
	)?;
	Ok(result.rows_affected())
}

pub(super) struct PgSessions {
	session: Arc<PgSession>,
}

impl PgSessions {
	pub(super) fn new(session: Arc<PgSession>) -> Self {
		Self { session }
	}

	/// Sessions selected `FOR UPDATE` by one of their columns.
	async fn fetch(
		&self,
		condition: sea_orm::sea_query::Expr,
	) -> Result<Vec<Session>, DomainError> {
		let rows = self.session.track(
			session::Entity::find()
				.filter(condition)
				.order_by_asc(session::Column::CreatedAt)
				.order_by_asc(session::Column::Sid)
				.lock_exclusive()
				.all(self.session.txn())
				.await,
		)?;
		rows.into_iter().map(session_from_model).collect()
	}
}

#[async_trait]
impl SessionRepository for PgSessions {
	async fn lock_browser(&mut self, browser: &BrowserIdHash) -> Result<(), DomainError> {
		advisory_lock(&self.session, format!("browser:{}", browser.as_str())).await
	}

	async fn find_by_id(&mut self, sid: &SessionId) -> Result<Option<Session>, DomainError> {
		Ok(self
			.fetch(session::Column::Sid.eq(sid.as_str()))
			.await?
			.into_iter()
			.next())
	}

	async fn find_by_cookie(
		&mut self,
		cookie: &SessionCookieHash,
	) -> Result<Option<Session>, DomainError> {
		Ok(self
			.fetch(session::Column::CookieHash.eq(cookie.as_str()))
			.await?
			.into_iter()
			.next())
	}

	async fn open_of_browser(
		&mut self,
		browser: &BrowserIdHash,
	) -> Result<Vec<Session>, DomainError> {
		self.fetch(
			session::Column::BrowserIdHash
				.eq(browser.as_str())
				.and(session::Column::ClosedAt.is_null()),
		)
		.await
	}

	async fn open_of_subject(&mut self, sub: &Subject) -> Result<Vec<Session>, DomainError> {
		self.fetch(
			session::Column::Sub
				.eq(sub.as_str())
				.and(session::Column::ClosedAt.is_null()),
		)
		.await
	}

	async fn save(&mut self, session: &Session) -> Result<(), DomainError> {
		use session::Column;
		// Everything but `sid`, `sub`, `slot` and `created_at`.
		let on_conflict = OnConflict::column(Column::Sid)
			.update_columns([
				Column::CookieHash,
				Column::Acr,
				Column::Amr,
				Column::Remember,
				Column::AuthTime,
				Column::LastSeenAt,
				Column::ExpiresAt,
				Column::Ip,
				Column::UserAgent,
				Column::ClosedAt,
				Column::CloseCause,
				Column::BrowserIdHash,
			])
			.to_owned();
		let result = session::Entity::insert(session_to_active(session)?)
			.on_conflict(on_conflict)
			.exec_without_returning(self.session.txn())
			.await;
		if let Err(error) = &result {
			let conflict = match constraint_of(error).as_deref() {
				Some(COOKIE_INDEX) => Some(COOKIE_CONFLICT),
				Some(BROWSER_ACCOUNT_INDEX) => Some(BROWSER_ACCOUNT_CONFLICT),
				Some(BROWSER_SLOT_INDEX) => Some(BROWSER_SLOT_CONFLICT),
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

	async fn delete(&mut self, sid: &SessionId) -> Result<bool, DomainError> {
		let result = self.session.track(
			session::Entity::delete_many()
				.filter(session::Column::Sid.eq(sid.as_str()))
				.exec(self.session.txn())
				.await,
		)?;
		Ok(result.rows_affected > 0)
	}

	async fn pending_removal(
		&mut self,
		now: Timestamp,
		limit: usize,
	) -> Result<Vec<Session>, DomainError> {
		use session::Column;
		let due = Column::ClosedAt
			.is_not_null()
			.or(Column::ExpiresAt.lt(to_datetime(now)?));
		let rows = self.session.track(
			session::Entity::find()
				.filter(due)
				.order_by_asc(Column::CreatedAt)
				.order_by_asc(Column::Sid)
				.limit(u64::try_from(limit).unwrap_or(u64::MAX))
				.lock_with_behavior(LockType::Update, LockBehavior::SkipLocked)
				.all(self.session.txn())
				.await,
		)?;
		rows.into_iter().map(session_from_model).collect()
	}
}

// --- Known browsers ---

pub(super) struct PgKnownBrowsers {
	session: Arc<PgSession>,
}

impl PgKnownBrowsers {
	pub(super) fn new(session: Arc<PgSession>) -> Self {
		Self { session }
	}
}

#[async_trait]
impl KnownBrowserRepository for PgKnownBrowsers {
	async fn find(
		&mut self,
		sub: &Subject,
		browser: &BrowserIdHash,
	) -> Result<Option<KnownBrowser>, DomainError> {
		let row = self.session.track(
			known_browser::Entity::find()
				.filter(known_browser::Column::Sub.eq(sub.as_str()))
				.filter(known_browser::Column::BrowserIdHash.eq(browser.as_str()))
				.lock_exclusive()
				.one(self.session.txn())
				.await,
		)?;
		row.map(known_from_model).transpose()
	}

	async fn save(&mut self, known: &KnownBrowser) -> Result<(), DomainError> {
		use known_browser::Column;
		let on_conflict = OnConflict::columns([Column::Sub, Column::BrowserIdHash])
			.update_column(Column::LastAuthenticatedAt)
			.to_owned();
		self.session.track(
			known_browser::Entity::insert(known_to_active(known)?)
				.on_conflict(on_conflict)
				.exec_without_returning(self.session.txn())
				.await,
		)?;
		Ok(())
	}

	async fn purge_expired(&mut self, now: Timestamp, limit: usize) -> Result<u64, DomainError> {
		delete_batch(
			&self.session,
			"known_browsers",
			"last_authenticated_at < to_timestamp($1::bigint)",
			now.plus_secs(-KNOWN_BROWSER_SECS),
			limit,
		)
		.await
	}
}

// --- Login attempts ---

pub(super) struct PgLoginAttempts {
	session: Arc<PgSession>,
}

impl PgLoginAttempts {
	pub(super) fn new(session: Arc<PgSession>) -> Self {
		Self { session }
	}
}

#[async_trait]
impl LoginAttemptRepository for PgLoginAttempts {
	async fn lock_pair(&mut self, key: &AttemptKey) -> Result<(), DomainError> {
		advisory_lock(
			&self.session,
			format!("attempts:{}:{}", key.identifier().as_str(), key.ip()),
		)
		.await
	}

	async fn add_failure(&mut self, key: &AttemptKey, at: Timestamp) -> Result<(), DomainError> {
		let row = login_failure::ActiveModel {
			id: NotSet,
			identifier_hash: Set(key.identifier().as_str().to_owned()),
			ip: Set(key.ip().to_string()),
			failed_at: Set(to_datetime(at)?),
		};
		self.session.track(
			login_failure::Entity::insert(row)
				.exec_without_returning(self.session.txn())
				.await,
		)?;
		Ok(())
	}

	async fn count_failures_after(
		&mut self,
		key: &AttemptKey,
		since: Timestamp,
	) -> Result<usize, DomainError> {
		use login_failure::Column;
		let count = self
			.session
			.track(
				login_failure::Entity::find()
					.select_only()
					.column_as(Column::Id.count(), "failures")
					.filter(Column::IdentifierHash.eq(key.identifier().as_str()))
					.filter(Column::Ip.eq(key.ip().to_string()))
					.filter(Column::FailedAt.gt(to_datetime(since)?))
					.into_tuple::<i64>()
					.one(self.session.txn())
					.await,
			)?
			.ok_or_else(corrupt)?;
		usize::try_from(count).map_err(|_| corrupt())
	}

	async fn prune_failures(
		&mut self,
		key: &AttemptKey,
		until: Timestamp,
	) -> Result<u64, DomainError> {
		use login_failure::Column;
		let result = self.session.track(
			login_failure::Entity::delete_many()
				.filter(Column::IdentifierHash.eq(key.identifier().as_str()))
				.filter(Column::Ip.eq(key.ip().to_string()))
				.filter(Column::FailedAt.lte(to_datetime(until)?))
				.exec(self.session.txn())
				.await,
		)?;
		Ok(result.rows_affected)
	}

	async fn block(&mut self, key: &AttemptKey, until: Timestamp) -> Result<(), DomainError> {
		use login_block::{Column, Entity};
		// A block is never shortened: the later end wins.
		let latest = Func::greatest([
			Expr::col((Entity, Column::BlockedUntil)),
			Expr::col((Alias::new("excluded"), Column::BlockedUntil)),
		]);
		let on_conflict = OnConflict::columns([Column::IdentifierHash, Column::Ip])
			.value(Column::BlockedUntil, latest)
			.to_owned();
		let row = login_block::ActiveModel {
			identifier_hash: Set(key.identifier().as_str().to_owned()),
			ip: Set(key.ip().to_string()),
			blocked_until: Set(to_datetime(until)?),
		};
		self.session.track(
			Entity::insert(row)
				.on_conflict(on_conflict)
				.exec_without_returning(self.session.txn())
				.await,
		)?;
		Ok(())
	}

	async fn purge_expired(&mut self, now: Timestamp, limit: usize) -> Result<u64, DomainError> {
		let failures = delete_batch(
			&self.session,
			"login_failures",
			"failed_at <= to_timestamp($1::bigint)",
			LockoutPolicy::window_start(now),
			limit,
		)
		.await?;
		let blocks = delete_batch(
			&self.session,
			"login_blocks",
			"blocked_until <= to_timestamp($1::bigint)",
			now,
			limit,
		)
		.await?;
		Ok(failures + blocks)
	}
}

// --- Pending logins ---

pub(super) struct PgPendingLogins {
	session: Arc<PgSession>,
}

impl PgPendingLogins {
	pub(super) fn new(session: Arc<PgSession>) -> Self {
		Self { session }
	}
}

#[async_trait]
impl PendingLoginRepository for PgPendingLogins {
	async fn save(&mut self, pending: &PendingLogin) -> Result<(), DomainError> {
		self.session.track(
			pending_login::Entity::insert(pending_to_active(pending)?)
				.exec_without_returning(self.session.txn())
				.await,
		)?;
		Ok(())
	}

	async fn find(&mut self, hash: &PendingLoginHash) -> Result<Option<PendingLogin>, DomainError> {
		let row = self.session.track(
			pending_login::Entity::find()
				.filter(pending_login::Column::HandleHash.eq(hash.as_str()))
				.lock_exclusive()
				.one(self.session.txn())
				.await,
		)?;
		row.map(pending_from_model).transpose()
	}

	async fn delete(&mut self, hash: &PendingLoginHash) -> Result<bool, DomainError> {
		let result = self.session.track(
			pending_login::Entity::delete_many()
				.filter(pending_login::Column::HandleHash.eq(hash.as_str()))
				.exec(self.session.txn())
				.await,
		)?;
		Ok(result.rows_affected > 0)
	}

	async fn delete_of_account(
		&mut self,
		sub: &Subject,
		until: Option<Timestamp>,
	) -> Result<(), DomainError> {
		use pending_login::Column;
		let mut delete = pending_login::Entity::delete_many().filter(Column::Sub.eq(sub.as_str()));
		if let Some(until) = until {
			delete = delete.filter(Column::CreatedAt.lte(to_datetime(until)?));
		}
		self.session.track(delete.exec(self.session.txn()).await)?;
		Ok(())
	}

	async fn purge_expired(&mut self, now: Timestamp, limit: usize) -> Result<u64, DomainError> {
		delete_batch(
			&self.session,
			"pending_logins",
			"created_at <= to_timestamp($1::bigint)",
			now.plus_secs(-PENDING_LOGIN_SECS),
			limit,
		)
		.await
	}
}

// --- Password recoveries ---

pub(super) struct PgRecoveries {
	session: Arc<PgSession>,
}

impl PgRecoveries {
	pub(super) fn new(session: Arc<PgSession>) -> Self {
		Self { session }
	}
}

#[async_trait]
impl RecoveryRepository for PgRecoveries {
	async fn save(&mut self, recovery: &PasswordRecovery) -> Result<(), DomainError> {
		use password_recovery::Column;
		let on_conflict = OnConflict::column(Column::HandleHash)
			.update_columns([Column::Stage, Column::SecondFactorVerified])
			.to_owned();
		self.session.track(
			password_recovery::Entity::insert(recovery_to_active(recovery)?)
				.on_conflict(on_conflict)
				.exec_without_returning(self.session.txn())
				.await,
		)?;
		Ok(())
	}

	async fn find(&mut self, hash: &RecoveryHash) -> Result<Option<PasswordRecovery>, DomainError> {
		let row = self.session.track(
			password_recovery::Entity::find()
				.filter(password_recovery::Column::HandleHash.eq(hash.as_str()))
				.lock_exclusive()
				.one(self.session.txn())
				.await,
		)?;
		row.map(recovery_from_model).transpose()
	}

	async fn delete(&mut self, hash: &RecoveryHash) -> Result<bool, DomainError> {
		let result = self.session.track(
			password_recovery::Entity::delete_many()
				.filter(password_recovery::Column::HandleHash.eq(hash.as_str()))
				.exec(self.session.txn())
				.await,
		)?;
		Ok(result.rows_affected > 0)
	}

	async fn purge_expired(&mut self, now: Timestamp, limit: usize) -> Result<u64, DomainError> {
		delete_batch(
			&self.session,
			"password_recoveries",
			"created_at <= to_timestamp($1::bigint)",
			now.plus_secs(-RECOVERY_SECS),
			limit,
		)
		.await
	}
}

// --- Email codes ---

pub(super) struct PgEmailCodes {
	session: Arc<PgSession>,
}

impl PgEmailCodes {
	pub(super) fn new(session: Arc<PgSession>) -> Self {
		Self { session }
	}
}

#[async_trait]
impl EmailCodeRepository for PgEmailCodes {
	async fn lock_account(&mut self, sub: &Subject) -> Result<(), DomainError> {
		advisory_lock(&self.session, format!("email_code:{}", sub.as_str())).await
	}

	async fn find(&mut self, sub: &Subject) -> Result<Option<EmailCode>, DomainError> {
		let row = self.session.track(
			email_code::Entity::find()
				.filter(email_code::Column::Sub.eq(sub.as_str()))
				.lock_exclusive()
				.one(self.session.txn())
				.await,
		)?;
		row.map(|row| code_from_model(sub, row)).transpose()
	}

	async fn save(&mut self, code: &EmailCode) -> Result<(), DomainError> {
		use email_code::Column;
		let on_conflict = OnConflict::column(Column::Sub)
			.update_columns([
				Column::Purpose,
				Column::CodeHash,
				Column::IssuedAt,
				Column::Attempts,
			])
			.to_owned();
		self.session.track(
			email_code::Entity::insert(code_to_active(code)?)
				.on_conflict(on_conflict)
				.exec_without_returning(self.session.txn())
				.await,
		)?;
		Ok(())
	}

	async fn delete(&mut self, sub: &Subject) -> Result<bool, DomainError> {
		let result = self.session.track(
			email_code::Entity::delete_many()
				.filter(email_code::Column::Sub.eq(sub.as_str()))
				.exec(self.session.txn())
				.await,
		)?;
		Ok(result.rows_affected > 0)
	}

	async fn record_send(&mut self, sub: &Subject, at: Timestamp) -> Result<(), DomainError> {
		let row = email_code_send::ActiveModel {
			id: NotSet,
			sub: Set(sub.as_str().to_owned()),
			sent_at: Set(to_datetime(at)?),
		};
		self.session.track(
			email_code_send::Entity::insert(row)
				.exec_without_returning(self.session.txn())
				.await,
		)?;
		Ok(())
	}

	async fn sends_after(
		&mut self,
		sub: &Subject,
		since: Timestamp,
	) -> Result<Vec<Timestamp>, DomainError> {
		use email_code_send::Column;
		let rows = self.session.track(
			email_code_send::Entity::find()
				.filter(Column::Sub.eq(sub.as_str()))
				.filter(Column::SentAt.gt(to_datetime(since)?))
				.order_by_asc(Column::SentAt)
				.order_by_asc(Column::Id)
				.all(self.session.txn())
				.await,
		)?;
		Ok(rows
			.into_iter()
			.map(|row| to_timestamp(row.sent_at))
			.collect())
	}

	async fn purge_expired(&mut self, now: Timestamp, limit: usize) -> Result<u64, DomainError> {
		// An exhausted code is deleted when its last attempt fails: the
		// attempts condition is only a safety net.
		let codes = delete_batch(
			&self.session,
			"email_codes",
			"issued_at <= to_timestamp($1::bigint) OR attempts >= 5",
			now.plus_secs(-crate::authentication::domain::CODE_VALID_SECS),
			limit,
		)
		.await?;
		let sends = delete_batch(
			&self.session,
			"email_code_sends",
			"sent_at <= to_timestamp($1::bigint)",
			SendLimit::window_start(now),
			limit,
		)
		.await?;
		Ok(codes + sends)
	}
}
