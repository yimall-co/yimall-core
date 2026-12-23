//! Table `password_recoveries`: recoveries in progress.

use sea_orm::entity::prelude::*;

#[derive(Clone, PartialEq, DeriveEntityModel)]
#[sea_orm(table_name = "password_recoveries")]
pub struct Model {
	#[sea_orm(primary_key, auto_increment = false)]
	pub handle_hash: String,
	pub request_id: String,
	pub sub: String,
	pub identifier_hash: String,
	pub browser_id_hash: String,
	pub stage: String,
	pub second_factor_verified: bool,
	pub created_at: DateTimeUtc,
}

super::redacted_debug!(Model);

#[derive(Copy, Clone, Debug, EnumIter, DeriveRelation)]
pub enum Relation {}

impl ActiveModelBehavior for ActiveModel {}
