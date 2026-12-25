//! Reads of the committed state, without transaction or `FOR UPDATE`
//! (ADR-002), and the purge of the expired transient state.

use std::collections::BTreeSet;

use async_trait::async_trait;
use sea_orm::sea_query::{Alias, Expr, Func, Order, SelectStatement, UnionType};
use sea_orm::{
	ColumnTrait, Condition, ConnectionTrait, DbErr, EntityTrait, FromQueryResult, PaginatorTrait,
	QueryFilter, QuerySelect, QueryTrait, Select,
};

use super::codec::{
	access_from_model, attempts_from_model, family_from_model, logout_from_model,
	pending_from_model, storable, strings, to_datetime, to_timestamp,
};
use super::entity::{
	access_token, authorization_code, logout_request, pending_request, refresh_family,
	refresh_token, token_attempt, used_assertion,
};
use super::error::{corrupt, storage_error};
use super::pool::PgPool;
use crate::authorization::application::ports::{
	ADMIN_PAGE_SIZE, CodeOwner, CodeQueries, HousekeepingStore, PendingRequestQueries, PurgeReport,
	TokenAttemptQueries, TokenPage, TokenQueries, TokenSummary,
};
use crate::authorization::domain::{
	AccessToken, AttemptKey, ClientId, CodeHash, FAILURE_WINDOW_SECS, Jti, LogoutRequest,
	PENDING_REQUEST_SECS, PendingAuthorizationRequest, PendingRequestHash, RefreshFamily,
	RefreshTokenHash, ScopeSet, SessionId, Subject, TokenFilter, TokenKind,
};
use crate::shared_kernel::{DomainError, Timestamp};

#[derive(Clone)]
pub struct PostgresQueries {
	pool: PgPool,
}

impl PostgresQueries {
	pub fn new(pool: PgPool) -> Self {
		Self { pool }
	}
}

fn failed(error: DbErr) -> DomainError {
	storage_error(&error)
}

/// A row of the union of active access tokens and families.
#[derive(FromQueryResult)]
struct SummaryRow {
	identifier: String,
	kind: String,
	client_id: String,
	sub: String,
	scopes: String,
	audience: serde_json::Value,
	issued_at: sea_orm::prelude::DateTimeUtc,
	expires_at: sea_orm::prelude::DateTimeUtc,
}

impl SummaryRow {
	fn into_summary(self) -> Result<TokenSummary, DomainError> {
		let kind = [TokenKind::Access, TokenKind::Refresh]
			.into_iter()
			.find(|kind| kind.as_str() == self.kind)
			.ok_or_else(corrupt)?;
		Ok(TokenSummary {
			identifier: self.identifier,
			kind,
			client_id: ClientId::parse(&self.client_id).map_err(|_| corrupt())?,
			sub: self.sub,
			scopes: ScopeSet::parse(&self.scopes).map_err(|_| corrupt())?,
			audience: strings(&self.audience)?,
			issued_at: to_timestamp(self.issued_at),
			expires_at: to_timestamp(self.expires_at),
		})
	}
}

fn active_access(now: Timestamp) -> Result<Select<access_token::Entity>, DomainError> {
	use access_token::Column;
	Ok(access_token::Entity::find()
		.filter(Column::RevokedAt.is_null())
		.filter(Column::ExpiresAt.gt(to_datetime(now)?)))
}

fn active_families(now: Timestamp) -> Result<Select<refresh_family::Entity>, DomainError> {
	use refresh_family::Column;
	Ok(refresh_family::Entity::find()
		.filter(Column::RevokedAt.is_null())
		.filter(Column::ExpiresAt.gt(to_datetime(now)?)))
}

fn access_summaries(query: Select<access_token::Entity>) -> SelectStatement {
	use access_token::Column;
	query
		.select_only()
		.column_as(Column::Jti, "identifier")
		.column_as(Expr::val(TokenKind::Access.as_str()), "kind")
		.column(Column::ClientId)
		// With client_credentials the subject is the client.
		.column_as(
			Expr::from(Func::coalesce([
				Expr::col(Column::Sub),
				Expr::col(Column::ClientId),
			])),
			"sub",
		)
		.column(Column::Scopes)
		.column(Column::Audience)
		.column(Column::IssuedAt)
		.column(Column::ExpiresAt)
		.into_query()
}

fn family_summaries(query: Select<refresh_family::Entity>) -> SelectStatement {
	use refresh_family::Column;
	query
		.select_only()
		.column_as(Column::Id, "identifier")
		.column_as(Expr::val(TokenKind::Refresh.as_str()), "kind")
		.column(Column::ClientId)
		.column(Column::Sub)
		.column(Column::Scopes)
		.column_as(Column::Resources, "audience")
		.column_as(Column::CreatedAt, "issued_at")
		.column(Column::ExpiresAt)
		.into_query()
}

fn client_ids(raw: impl IntoIterator<Item = String>) -> Result<Vec<ClientId>, DomainError> {
	raw.into_iter()
		.collect::<BTreeSet<_>>()
		.iter()
		.map(|id| ClientId::parse(id).map_err(|_| corrupt()))
		.collect()
}

impl PostgresQueries {
	/// Distinct `client_id` of what is active, narrowed by the conditions.
	async fn active_clients(
		&self,
		access: Condition,
		families: Condition,
		now: Timestamp,
	) -> Result<Vec<ClientId>, DomainError> {
		let mut found: Vec<String> = active_access(now)?
			.filter(access)
			.select_only()
			.column(access_token::Column::ClientId)
			.distinct()
			.into_tuple()
			.all(self.pool.db())
			.await
			.map_err(failed)?;
		let refresh: Vec<String> = active_families(now)?
			.filter(families)
			.select_only()
			.column(refresh_family::Column::ClientId)
			.distinct()
			.into_tuple()
			.all(self.pool.db())
			.await
			.map_err(failed)?;
		found.extend(refresh);
		client_ids(found)
	}
}

#[async_trait]
impl TokenQueries for PostgresQueries {
	async fn access_token(&self, jti: &Jti) -> Result<Option<AccessToken>, DomainError> {
		access_token::Entity::find_by_id(jti.as_str().to_owned())
			.one(self.pool.db())
			.await
			.map_err(failed)?
			.map(access_from_model)
			.transpose()
	}

	async fn family_of_token(
		&self,
		hash: &RefreshTokenHash,
	) -> Result<Option<RefreshFamily>, DomainError> {
		let db = self.pool.db();
		let Some(token) = refresh_token::Entity::find_by_id(hash.as_str().to_owned())
			.one(db)
			.await
			.map_err(failed)?
		else {
			return Ok(None);
		};
		let Some(family) = refresh_family::Entity::find_by_id(token.family_id.clone())
			.one(db)
			.await
			.map_err(failed)?
		else {
			return Ok(None);
		};
		let current = refresh_token::Entity::find()
			.filter(refresh_token::Column::FamilyId.eq(token.family_id))
			.filter(refresh_token::Column::Current.eq(true))
			.one(db)
			.await
			.map_err(failed)?
			.ok_or_else(corrupt)?;
		family_from_model(family, &current.token_hash).map(Some)
	}

	async fn active_tokens(
		&self,
		filter: &TokenFilter,
		page: u32,
		now: Timestamp,
	) -> Result<TokenPage, DomainError> {
		let mut access = active_access(now)?;
		let mut families = active_families(now)?;
		match filter {
			TokenFilter::Client(client) => {
				access = access.filter(access_token::Column::ClientId.eq(client.as_str()));
				families = families.filter(refresh_family::Column::ClientId.eq(client.as_str()));
			}
			TokenFilter::User(sub) => {
				access = access.filter(access_token::Column::Sub.eq(sub.as_str()));
				families = families.filter(refresh_family::Column::Sub.eq(sub.as_str()));
			}
		}
		let db = self.pool.db();
		let total = access.clone().count(db).await.map_err(failed)?
			+ families.clone().count(db).await.map_err(failed)?;
		let size = ADMIN_PAGE_SIZE as u64;
		let mut union = access_summaries(access);
		union
			.union(UnionType::All, family_summaries(families))
			.order_by(Alias::new("issued_at"), Order::Desc)
			.order_by(Alias::new("identifier"), Order::Asc)
			.limit(size)
			.offset(u64::from(page.max(1) - 1) * size);
		let items = db
			.query_all(&union)
			.await
			.map_err(failed)?
			.iter()
			.map(|row| {
				SummaryRow::from_query_result(row, "")
					.map_err(failed)?
					.into_summary()
			})
			.collect::<Result<_, _>>()?;
		Ok(TokenPage {
			items,
			total: usize::try_from(total).map_err(|_| corrupt())?,
		})
	}

	async fn active_client_ids(
		&self,
		sub: &Subject,
		now: Timestamp,
	) -> Result<Vec<ClientId>, DomainError> {
		self.active_clients(
			Condition::all().add(access_token::Column::Sub.eq(sub.as_str())),
			Condition::all().add(refresh_family::Column::Sub.eq(sub.as_str())),
			now,
		)
		.await
	}

	async fn clients_with_active_tokens(
		&self,
		now: Timestamp,
	) -> Result<Vec<ClientId>, DomainError> {
		self.active_clients(Condition::all(), Condition::all(), now)
			.await
	}
}

#[async_trait]
impl PendingRequestQueries for PostgresQueries {
	async fn open_request(
		&self,
		id: &PendingRequestHash,
		now: Timestamp,
	) -> Result<Option<PendingAuthorizationRequest>, DomainError> {
		let row = pending_request::Entity::find_by_id(id.as_str().to_owned())
			.filter(pending_request::Column::CompletedAt.is_null())
			.one(self.pool.db())
			.await
			.map_err(failed)?;
		Ok(row
			.map(pending_from_model)
			.transpose()?
			.filter(|request| request.is_alive_at(now)))
	}

	async fn open_logout(
		&self,
		id: &PendingRequestHash,
		now: Timestamp,
	) -> Result<Option<LogoutRequest>, DomainError> {
		let row = logout_request::Entity::find_by_id(id.as_str().to_owned())
			.one(self.pool.db())
			.await
			.map_err(failed)?;
		Ok(row
			.map(logout_from_model)
			.transpose()?
			.filter(|request| request.is_open_at(now)))
	}
}

#[async_trait]
impl TokenAttemptQueries for PostgresQueries {
	async fn retry_after(
		&self,
		key: &AttemptKey,
		now: Timestamp,
	) -> Result<Option<i64>, DomainError> {
		let row =
			token_attempt::Entity::find_by_id((storable(key.client_id()), key.ip().to_string()))
				.one(self.pool.db())
				.await
				.map_err(failed)?;
		Ok(row
			.map(|row| attempts_from_model(key, row))
			.transpose()?
			.and_then(|attempts| attempts.retry_after(now)))
	}
}

#[async_trait]
impl HousekeepingStore for PostgresQueries {
	async fn purge_expired(&self, now: Timestamp) -> Result<PurgeReport, DomainError> {
		let db = self.pool.db();
		let at = to_datetime(now)?;
		let pending = pending_request::Entity::delete_many()
			.filter(
				pending_request::Column::CreatedAt
					.lte(to_datetime(now.plus_secs(-PENDING_REQUEST_SECS))?),
			)
			.exec(db)
			.await
			.map_err(failed)?;
		let logouts = logout_request::Entity::delete_many()
			.filter(
				logout_request::Column::CreatedAt
					.lte(to_datetime(now.plus_secs(-PENDING_REQUEST_SECS))?),
			)
			.exec(db)
			.await
			.map_err(failed)?;
		let codes = authorization_code::Entity::delete_many()
			.filter(authorization_code::Column::RedeemedAt.is_null())
			.filter(authorization_code::Column::ExpiresAt.lte(at))
			.exec(db)
			.await
			.map_err(failed)?;
		let assertions = used_assertion::Entity::delete_many()
			.filter(used_assertion::Column::ExpiresAt.lte(at))
			.exec(db)
			.await
			.map_err(failed)?;
		use token_attempt::Column;
		let window = to_datetime(now.plus_secs(-FAILURE_WINDOW_SECS))?;
		let attempts = token_attempt::Entity::delete_many()
			.filter(
				Condition::any()
					.add(Column::BlockedUntil.is_null())
					.add(Column::BlockedUntil.lte(at)),
			)
			.filter(
				Condition::any()
					.add(Column::LastFailureAt.is_null())
					.add(Column::LastFailureAt.lt(window)),
			)
			.exec(db)
			.await
			.map_err(failed)?;
		Ok(PurgeReport {
			// Both kinds of pending request of the browser.
			pending_requests: pending.rows_affected + logouts.rows_affected,
			unredeemed_codes: codes.rows_affected,
			used_assertions: assertions.rows_affected,
			token_attempts: attempts.rows_affected,
		})
	}
}

#[async_trait]
impl CodeQueries for PostgresQueries {
	async fn code_owner(&self, hash: &CodeHash) -> Result<Option<CodeOwner>, DomainError> {
		authorization_code::Entity::find_by_id(hash.as_str().to_owned())
			.one(self.pool.connection())
			.await
			.map_err(failed)?
			.map(|row| {
				Ok(CodeOwner {
					client_id: ClientId::parse(&row.client_id).map_err(|_| corrupt())?,
					sub: Subject::parse(&row.sub).map_err(|_| corrupt())?,
					sid: SessionId::parse(&row.sid).map_err(|_| corrupt())?,
				})
			})
			.transpose()
	}
}
