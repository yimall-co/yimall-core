//! Table `grants`.

use sea_orm::entity::prelude::*;

#[derive(Clone, Debug, PartialEq, DeriveEntityModel)]
#[sea_orm(table_name = "grants")]
pub struct Model {
	#[sea_orm(primary_key, auto_increment = false)]
	pub sub: String,
	#[sea_orm(primary_key, auto_increment = false)]
	pub client_id: String,
	#[sea_orm(column_type = "JsonBinary")]
	pub scopes: Json,
	#[sea_orm(column_type = "JsonBinary")]
	pub claims: Json,
	pub first_granted_at: DateTimeUtc,
	pub last_extended_at: DateTimeUtc,
}

#[derive(Copy, Clone, Debug, EnumIter, DeriveRelation)]
pub enum Relation {}

impl ActiveModelBehavior for ActiveModel {}
