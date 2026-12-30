//! Table `consent_results`.

use sea_orm::entity::prelude::*;

#[derive(Clone, Debug, PartialEq, DeriveEntityModel)]
#[sea_orm(table_name = "consent_results")]
pub struct Model {
	#[sea_orm(primary_key, auto_increment = false)]
	pub request_hash: String,
	pub sub: String,
	pub accepted: bool,
	#[sea_orm(column_type = "JsonBinary")]
	pub scopes: Json,
	#[sea_orm(column_type = "JsonBinary")]
	pub claims: Json,
	pub expires_at: DateTimeUtc,
}

#[derive(Copy, Clone, Debug, EnumIter, DeriveRelation)]
pub enum Relation {}

impl ActiveModelBehavior for ActiveModel {}
