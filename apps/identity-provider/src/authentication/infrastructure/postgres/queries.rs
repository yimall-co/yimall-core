//! Read queries over PostgreSQL (`SessionQueries`).
//!
//! They read the committed state with single statements (no open transaction
//! and no `FOR UPDATE`, ADR-002), so they never block writers. Validity is
//! decided by the domain (`Session::is_valid_at`), not duplicated in SQL.

use async_trait::async_trait;
use sea_orm::{
	ColumnTrait, EntityTrait, QueryFilter, QueryOrder, QuerySelect, prelude::DateTimeUtc,
};

use super::codec::{known_from_model, session_from_model, to_datetime, to_timestamp};
use super::entity::{known_browser, login_block, session};
use super::error::storage_error;
use super::pool::PgPool;
use crate::authentication::application::ports::{LockoutQueries, SessionQueries, SessionView};
use crate::authentication::domain::{
	AttemptKey, BrowserIdHash, SessionCookieHash, SlotCookie, Subject,
};
use crate::shared_kernel::{DomainError, Timestamp};

#[derive(Clone)]
pub struct PostgresSessionQueries {
	pool: PgPool,
}

impl PostgresSessionQueries {
	pub fn new(pool: PgPool) -> Self {
		Self { pool }
	}
}

#[async_trait]
impl SessionQueries for PostgresSessionQueries {
	async fn find_valid_by_cookie(
		&self,
		cookie: &SessionCookieHash,
		now: Timestamp,
	) -> Result<Option<SessionView>, DomainError> {
		let row = session::Entity::find()
			.filter(session::Column::CookieHash.eq(cookie.as_str()))
			.filter(session::Column::ClosedAt.is_null())
			.one(self.pool.db())
			.await
			.map_err(|error| storage_error(&error))?;
		let Some(row) = row else {
			return Ok(None);
		};
		let session = session_from_model(row)?;
		Ok(session.is_valid_at(now).then(|| SessionView::of(&session)))
	}

	async fn valid_sessions_of_cookies(
		&self,
		cookies: &[SlotCookie],
		now: Timestamp,
	) -> Result<Vec<SessionView>, DomainError> {
		if cookies.is_empty() {
			return Ok(Vec::new());
		}
		let rows = session::Entity::find()
			.filter(
				session::Column::CookieHash
					.is_in(cookies.iter().map(|cookie| cookie.hash.as_str())),
			)
			.filter(session::Column::ClosedAt.is_null())
			.order_by_asc(session::Column::CreatedAt)
			.order_by_asc(session::Column::Sid)
			.all(self.pool.db())
			.await
			.map_err(|error| storage_error(&error))?;
		let mut views = Vec::new();
		for row in rows {
			let session = session_from_model(row)?;
			// The slot must match too: the hash alone is not enough.
			if session.is_valid_at(now) && cookies.iter().any(|cookie| cookie.opens(&session)) {
				views.push(SessionView::of(&session));
			}
		}
		Ok(views)
	}

	async fn is_known_browser(
		&self,
		sub: &Subject,
		browser: &BrowserIdHash,
		now: Timestamp,
	) -> Result<bool, DomainError> {
		let row = known_browser::Entity::find()
			.filter(known_browser::Column::Sub.eq(sub.as_str()))
			.filter(known_browser::Column::BrowserIdHash.eq(browser.as_str()))
			.one(self.pool.db())
			.await
			.map_err(|error| storage_error(&error))?;
		row.map(known_from_model)
			.transpose()
			.map(|known| known.is_some_and(|k| k.is_known_at(now)))
	}
}

/// Lockout reads: one statement over the committed state, no locks.
#[derive(Clone)]
pub struct PostgresLockoutQueries {
	pool: PgPool,
}

impl PostgresLockoutQueries {
	pub fn new(pool: PgPool) -> Self {
		Self { pool }
	}
}

#[async_trait]
impl LockoutQueries for PostgresLockoutQueries {
	async fn blocked_until(
		&self,
		key: &AttemptKey,
		now: Timestamp,
	) -> Result<Option<Timestamp>, DomainError> {
		use login_block::Column;
		let until = login_block::Entity::find()
			.select_only()
			.column(Column::BlockedUntil)
			.filter(Column::IdentifierHash.eq(key.identifier().as_str()))
			.filter(Column::Ip.eq(key.ip().to_string()))
			.filter(Column::BlockedUntil.gt(to_datetime(now)?))
			.into_tuple::<DateTimeUtc>()
			.one(self.pool.db())
			.await
			.map_err(|error| storage_error(&error))?;
		Ok(until.map(to_timestamp))
	}
}
