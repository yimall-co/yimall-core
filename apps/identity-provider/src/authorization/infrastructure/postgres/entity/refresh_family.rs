//! Table `refresh_families`.

use sea_orm::entity::prelude::*;

#[derive(Clone, Debug, PartialEq, DeriveEntityModel)]
#[sea_orm(table_name = "refresh_families")]
pub struct Model {
	#[sea_orm(primary_key, auto_increment = false)]
	pub id: String,
	pub client_id: String,
	pub scopes: String,
	pub resources: Json,
	pub claims: Json,
	pub sub: String,
	pub auth_time: DateTimeUtc,
	pub acr: String,
	pub amr: Json,
	pub sid: String,
	pub code_hash: String,
	pub created_at: DateTimeUtc,
	pub expires_at: DateTimeUtc,
	pub revocation_cause: Option<String>,
	pub revocation_account_state: Option<String>,
	pub revoked_at: Option<DateTimeUtc>,
}

#[derive(Copy, Clone, Debug, EnumIter, DeriveRelation)]
pub enum Relation {}

impl ActiveModelBehavior for ActiveModel {}
