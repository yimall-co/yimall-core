//! Write repositories inside the transaction. Every `find_*_for_update` locks
//! its rows; bulk reads lock in primary key order so two of them cannot lock
//! each other out. An insert that collides does nothing and answers
//! `Conflict`, which keeps the transaction usable.

use async_trait::async_trait;
use sea_orm::sea_query::{Expr, ExprTrait, OnConflict};
use sea_orm::{
	ActiveModelTrait, ActiveValue::Set, ColumnTrait, Condition, EntityTrait, Insert, QueryFilter,
	QueryOrder, QuerySelect,
};

use super::codec::{
	access_from_model, access_to_active, attempts_from_model, attempts_to_active, audit_to_active,
	code_from_model, code_to_active, family_from_model, family_to_active, logout_from_model,
	logout_to_active, pending_from_model, pending_to_active, sha256_hex, storable, to_datetime,
};
use super::entity::{
	access_token, audit_event, authorization_code, logout_request, pending_request, refresh_family,
	refresh_token, token_attempt, used_assertion,
};
use super::error::corrupt;
use super::transaction::PostgresTransaction;
use crate::authorization::domain::{
	AccessToken, AccessTokenRepository, AttemptKey, AuditEvent, AuditRepository, AuthorizationCode,
	AuthorizationCodeRepository, CodeHash, FamilyId, Jti, LogoutRequest, LogoutRequestRepository,
	PendingAuthorizationRequest, PendingRequestHash, PendingRequestRepository, RefreshFamily,
	RefreshFamilyRepository, RefreshTokenHash, RevocationScope, TokenAttemptRepository,
	TokenAttempts, UsedAssertion, UsedAssertionRepository,
};
use crate::shared_kernel::{DomainError, Timestamp};

impl PostgresTransaction {
	async fn insert_new<A>(&self, row: A) -> Result<(), DomainError>
	where
		A: ActiveModelTrait + Send,
	{
		let inserted = self.session.track(
			Insert::one(row)
				.on_conflict(OnConflict::new().do_nothing().to_owned())
				.exec_without_returning(self.session.txn())
				.await,
		)?;
		if inserted == 0 {
			return Err(DomainError::conflict("the record already exists"));
		}
		Ok(())
	}

	/// Overwrites the row that `key` selects with `row`.
	async fn update_one<E>(&self, row: E::ActiveModel, key: Condition) -> Result<(), DomainError>
	where
		E: EntityTrait,
	{
		let updated = self.session.track(
			E::update_many()
				.set(row)
				.filter(key)
				.exec(self.session.txn())
				.await,
		)?;
		if updated.rows_affected == 0 {
			return Err(DomainError::not_found("the record does not exist"));
		}
		Ok(())
	}

	/// Locked family rows with their current token digest, read by a later
	/// statement: it sees a rotation this transaction had to wait for.
	async fn with_current(
		&self,
		rows: Vec<refresh_family::Model>,
	) -> Result<Vec<RefreshFamily>, DomainError> {
		if rows.is_empty() {
			return Ok(Vec::new());
		}
		let tokens = self.session.track(
			refresh_token::Entity::find()
				.filter(refresh_token::Column::FamilyId.is_in(rows.iter().map(|r| r.id.clone())))
				.filter(refresh_token::Column::Current.eq(true))
				.all(self.session.txn())
				.await,
		)?;
		rows.into_iter()
			.map(|row| {
				let token = tokens
					.iter()
					.find(|t| t.family_id == row.id)
					.ok_or_else(corrupt)?;
				family_from_model(row, &token.token_hash)
			})
			.collect()
	}
}

#[async_trait]
impl PendingRequestRepository for PostgresTransaction {
	async fn insert(&mut self, request: &PendingAuthorizationRequest) -> Result<(), DomainError> {
		self.insert_new(pending_to_active(request)?).await
	}

	async fn find_for_update(
		&mut self,
		id: &PendingRequestHash,
	) -> Result<Option<PendingAuthorizationRequest>, DomainError> {
		self.session
			.track(
				pending_request::Entity::find_by_id(id.as_str().to_owned())
					.lock_exclusive()
					.one(self.session.txn())
					.await,
			)?
			.map(pending_from_model)
			.transpose()
	}

	async fn save(&mut self, request: &PendingAuthorizationRequest) -> Result<(), DomainError> {
		let key = pending_request::Column::IdHash.eq(request.data().id.as_str());
		self.update_one::<pending_request::Entity>(
			pending_to_active(request)?,
			Condition::all().add(key),
		)
		.await
	}
}

#[async_trait]
impl LogoutRequestRepository for PostgresTransaction {
	async fn insert(&mut self, request: &LogoutRequest) -> Result<(), DomainError> {
		self.insert_new(logout_to_active(request)?).await
	}

	async fn find_for_update(
		&mut self,
		id: &PendingRequestHash,
	) -> Result<Option<LogoutRequest>, DomainError> {
		self.session
			.track(
				logout_request::Entity::find_by_id(id.as_str().to_owned())
					.lock_exclusive()
					.one(self.session.txn())
					.await,
			)?
			.map(logout_from_model)
			.transpose()
	}

	async fn save(&mut self, request: &LogoutRequest) -> Result<(), DomainError> {
		let key = logout_request::Column::IdHash.eq(request.data().id.as_str());
		self.update_one::<logout_request::Entity>(
			logout_to_active(request)?,
			Condition::all().add(key),
		)
		.await
	}
}

/// `None`: a code never belongs to a family.
/// A mark beyond what a date can hold reaches everything.
fn up_to(mark: Timestamp) -> sea_orm::prelude::DateTimeUtc {
	to_datetime(mark).unwrap_or(sea_orm::prelude::DateTimeUtc::MAX_UTC)
}

fn code_condition(scope: &RevocationScope) -> Option<Condition> {
	use authorization_code::Column;
	let all = Condition::all();
	Some(match scope {
		RevocationScope::Client(client) => all.add(Column::ClientId.eq(client.as_str())),
		RevocationScope::ClientUpTo(client, mark) => all
			.add(Column::ClientId.eq(client.as_str()))
			.add(Column::IssuedAt.lte(up_to(*mark))),
		RevocationScope::User(sub) => all.add(Column::Sub.eq(sub.as_str())),
		RevocationScope::Grant { sub, client_id } => all
			.add(Column::Sub.eq(sub.as_str()))
			.add(Column::ClientId.eq(client_id.as_str())),
		RevocationScope::Session(sid) => all.add(Column::Sid.eq(sid.as_str())),
		RevocationScope::Code(code) => all.add(Column::CodeHash.eq(code.as_str())),
		RevocationScope::Family(_) => return None,
	})
}

#[async_trait]
impl AuthorizationCodeRepository for PostgresTransaction {
	async fn insert(&mut self, code: &AuthorizationCode) -> Result<(), DomainError> {
		self.insert_new(code_to_active(code)?).await
	}

	async fn find_for_update(
		&mut self,
		hash: &CodeHash,
	) -> Result<Option<AuthorizationCode>, DomainError> {
		self.session
			.track(
				authorization_code::Entity::find_by_id(hash.as_str().to_owned())
					.lock_exclusive()
					.one(self.session.txn())
					.await,
			)?
			.map(code_from_model)
			.transpose()
	}

	async fn find_redeemable_for_update(
		&mut self,
		scope: &RevocationScope,
		now: Timestamp,
	) -> Result<Vec<AuthorizationCode>, DomainError> {
		use authorization_code::Column;
		let Some(condition) = code_condition(scope) else {
			return Ok(Vec::new());
		};
		let rows = self.session.track(
			authorization_code::Entity::find()
				.filter(condition)
				.filter(Column::RedeemedAt.is_null())
				.filter(Column::RevokedAt.is_null())
				.filter(Column::ExpiresAt.gt(to_datetime(now)?))
				.order_by_asc(Column::CodeHash)
				.lock_exclusive()
				.all(self.session.txn())
				.await,
		)?;
		rows.into_iter().map(code_from_model).collect()
	}

	async fn save(&mut self, code: &AuthorizationCode) -> Result<(), DomainError> {
		let key = authorization_code::Column::CodeHash.eq(code.data().hash.as_str());
		self.update_one::<authorization_code::Entity>(
			code_to_active(code)?,
			Condition::all().add(key),
		)
		.await
	}
}

fn access_condition(scope: &RevocationScope) -> Condition {
	use access_token::Column;
	let all = Condition::all();
	match scope {
		RevocationScope::Client(client) => all.add(Column::ClientId.eq(client.as_str())),
		RevocationScope::ClientUpTo(client, mark) => all
			.add(Column::ClientId.eq(client.as_str()))
			.add(Column::IssuedAt.lte(up_to(*mark))),
		RevocationScope::User(sub) => all.add(Column::Sub.eq(sub.as_str())),
		RevocationScope::Grant { sub, client_id } => all
			.add(Column::Sub.eq(sub.as_str()))
			.add(Column::ClientId.eq(client_id.as_str())),
		RevocationScope::Session(sid) => all.add(Column::Sid.eq(sid.as_str())),
		RevocationScope::Code(code) => all.add(Column::CodeHash.eq(code.as_str())),
		RevocationScope::Family(family) => all.add(Column::FamilyId.eq(family.as_str())),
	}
}

#[async_trait]
impl AccessTokenRepository for PostgresTransaction {
	async fn insert(&mut self, token: &AccessToken) -> Result<(), DomainError> {
		self.insert_new(access_to_active(token)?).await
	}

	async fn find_for_update(&mut self, jti: &Jti) -> Result<Option<AccessToken>, DomainError> {
		self.session
			.track(
				access_token::Entity::find_by_id(jti.as_str().to_owned())
					.lock_exclusive()
					.one(self.session.txn())
					.await,
			)?
			.map(access_from_model)
			.transpose()
	}

	async fn find_active_for_update(
		&mut self,
		scope: &RevocationScope,
		now: Timestamp,
	) -> Result<Vec<AccessToken>, DomainError> {
		use access_token::Column;
		let rows = self.session.track(
			access_token::Entity::find()
				.filter(access_condition(scope))
				.filter(Column::RevokedAt.is_null())
				.filter(Column::ExpiresAt.gt(to_datetime(now)?))
				.order_by_asc(Column::Jti)
				.lock_exclusive()
				.all(self.session.txn())
				.await,
		)?;
		rows.into_iter().map(access_from_model).collect()
	}

	async fn save(&mut self, token: &AccessToken) -> Result<(), DomainError> {
		let key = access_token::Column::Jti.eq(token.data().token.jti.as_str());
		self.update_one::<access_token::Entity>(access_to_active(token)?, Condition::all().add(key))
			.await
	}
}

fn family_condition(scope: &RevocationScope) -> Condition {
	use refresh_family::Column;
	let all = Condition::all();
	match scope {
		RevocationScope::Client(client) => all.add(Column::ClientId.eq(client.as_str())),
		RevocationScope::ClientUpTo(client, mark) => all
			.add(Column::ClientId.eq(client.as_str()))
			.add(Column::CreatedAt.lte(up_to(*mark))),
		RevocationScope::User(sub) => all.add(Column::Sub.eq(sub.as_str())),
		RevocationScope::Grant { sub, client_id } => all
			.add(Column::Sub.eq(sub.as_str()))
			.add(Column::ClientId.eq(client_id.as_str())),
		RevocationScope::Session(sid) => all.add(Column::Sid.eq(sid.as_str())),
		RevocationScope::Code(code) => all.add(Column::CodeHash.eq(code.as_str())),
		RevocationScope::Family(family) => all.add(Column::Id.eq(family.as_str())),
	}
}

fn token_row(family: &RefreshFamily) -> refresh_token::ActiveModel {
	let data = &family.data().family;
	refresh_token::ActiveModel {
		token_hash: Set(data.token.as_str().to_owned()),
		family_id: Set(data.id.as_str().to_owned()),
		current: Set(true),
	}
}

#[async_trait]
impl RefreshFamilyRepository for PostgresTransaction {
	async fn insert(&mut self, family: &RefreshFamily) -> Result<(), DomainError> {
		self.insert_new(family_to_active(family)?).await?;
		self.insert_new(token_row(family)).await
	}

	async fn find_for_update(
		&mut self,
		id: &FamilyId,
	) -> Result<Option<RefreshFamily>, DomainError> {
		let row = self.session.track(
			refresh_family::Entity::find_by_id(id.as_str().to_owned())
				.lock_exclusive()
				.one(self.session.txn())
				.await,
		)?;
		Ok(self.with_current(row.into_iter().collect()).await?.pop())
	}

	async fn find_by_token_for_update(
		&mut self,
		hash: &RefreshTokenHash,
	) -> Result<Option<RefreshFamily>, DomainError> {
		// The link of a digest to its family never changes: no lock needed.
		let token = self.session.track(
			refresh_token::Entity::find_by_id(hash.as_str().to_owned())
				.one(self.session.txn())
				.await,
		)?;
		match token {
			Some(token) => {
				let id = FamilyId::parse(&token.family_id).map_err(|_| corrupt())?;
				RefreshFamilyRepository::find_for_update(self, &id).await
			}
			None => Ok(None),
		}
	}

	async fn find_active_for_update(
		&mut self,
		scope: &RevocationScope,
		now: Timestamp,
	) -> Result<Vec<RefreshFamily>, DomainError> {
		use refresh_family::Column;
		let rows = self.session.track(
			refresh_family::Entity::find()
				.filter(family_condition(scope))
				.filter(Column::RevokedAt.is_null())
				.filter(Column::ExpiresAt.gt(to_datetime(now)?))
				.order_by_asc(Column::Id)
				.lock_exclusive()
				.all(self.session.txn())
				.await,
		)?;
		self.with_current(rows).await
	}

	async fn save(&mut self, family: &RefreshFamily) -> Result<(), DomainError> {
		use refresh_token::Column;
		let data = &family.data().family;
		let key = refresh_family::Column::Id.eq(data.id.as_str());
		self.update_one::<refresh_family::Entity>(
			family_to_active(family)?,
			Condition::all().add(key),
		)
		.await?;
		let known = self.session.track(
			refresh_token::Entity::find_by_id(data.token.as_str().to_owned())
				.one(self.session.txn())
				.await,
		)?;
		if known.is_none() {
			// The previous token stays as rotated.
			self.session.track(
				refresh_token::Entity::update_many()
					.col_expr(Column::Current, Expr::value(false))
					.filter(Column::FamilyId.eq(data.id.as_str()))
					.filter(Column::Current.eq(true))
					.exec(self.session.txn())
					.await,
			)?;
			self.insert_new(token_row(family)).await?;
		}
		Ok(())
	}
}

#[async_trait]
impl UsedAssertionRepository for PostgresTransaction {
	async fn record_if_new(
		&mut self,
		assertion: &UsedAssertion,
		now: Timestamp,
	) -> Result<bool, DomainError> {
		use used_assertion::{Column, Entity};
		let row = used_assertion::ActiveModel {
			client_id: Set(assertion.client_id().as_str().to_owned()),
			jti_hash: Set(sha256_hex(assertion.jti())),
			expires_at: Set(to_datetime(assertion.expires_at())?),
		};
		// One statement: an expired record is taken over, a live one stays and
		// no row is affected.
		let mut conflict = OnConflict::columns([Column::ClientId, Column::JtiHash]);
		conflict
			.update_column(Column::ExpiresAt)
			.action_and_where(Expr::col((Entity, Column::ExpiresAt)).lte(to_datetime(now)?));
		let affected = self.session.track(
			Entity::insert(row)
				.on_conflict(conflict)
				.exec_without_returning(self.session.txn())
				.await,
		)?;
		Ok(affected == 1)
	}
}

#[async_trait]
impl TokenAttemptRepository for PostgresTransaction {
	async fn find_for_update(&mut self, key: &AttemptKey) -> Result<TokenAttempts, DomainError> {
		use token_attempt::{Column, Entity};
		// Creates the row or, if it exists, rewrites its own key: either way it
		// is locked, and concurrent failures of a new pair are all counted.
		let placeholder = attempts_to_active(&TokenAttempts::new(key.clone()))?;
		let mut conflict = OnConflict::columns([Column::ClientId, Column::Ip]);
		conflict.update_column(Column::ClientId);
		self.session.track(
			Entity::insert(placeholder)
				.on_conflict(conflict)
				.exec_without_returning(self.session.txn())
				.await,
		)?;
		let row = self.session.track(
			Entity::find_by_id((storable(key.client_id()), key.ip().to_string()))
				.lock_exclusive()
				.one(self.session.txn())
				.await,
		)?;
		match row {
			Some(row) => attempts_from_model(key, row),
			None => Ok(TokenAttempts::new(key.clone())),
		}
	}

	async fn save(&mut self, attempts: &TokenAttempts) -> Result<(), DomainError> {
		use token_attempt::{Column, Entity};
		let mut conflict = OnConflict::columns([Column::ClientId, Column::Ip]);
		conflict.update_columns([
			Column::Failures,
			Column::BlockedUntil,
			Column::LastFailureAt,
		]);
		self.session.track(
			Entity::insert(attempts_to_active(attempts)?)
				.on_conflict(conflict)
				.exec_without_returning(self.session.txn())
				.await,
		)?;
		Ok(())
	}
}

#[async_trait]
impl AuditRepository for PostgresTransaction {
	async fn append(&mut self, event: &AuditEvent) -> Result<(), DomainError> {
		self.session.track(
			audit_event::Entity::insert(audit_to_active(event)?)
				.exec_without_returning(self.session.txn())
				.await,
		)?;
		Ok(())
	}
}
