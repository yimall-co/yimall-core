//! Table `login_blocks`: end of the block of a pair.

use sea_orm::entity::prelude::*;

#[derive(Clone, PartialEq, DeriveEntityModel)]
#[sea_orm(table_name = "login_blocks")]
pub struct Model {
	#[sea_orm(primary_key, auto_increment = false)]
	pub identifier_hash: String,
	#[sea_orm(primary_key, auto_increment = false)]
	pub ip: String,
	pub blocked_until: DateTimeUtc,
}

super::redacted_debug!(Model);

#[derive(Copy, Clone, Debug, EnumIter, DeriveRelation)]
pub enum Relation {}

impl ActiveModelBehavior for ActiveModel {}
