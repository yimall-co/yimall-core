//! Table `known_browsers`: one row per account and browser.

use sea_orm::entity::prelude::*;

#[derive(Clone, PartialEq, DeriveEntityModel)]
#[sea_orm(table_name = "known_browsers")]
pub struct Model {
	#[sea_orm(primary_key, auto_increment = false)]
	pub sub: String,
	#[sea_orm(primary_key, auto_increment = false)]
	pub browser_id_hash: String,
	pub last_authenticated_at: DateTimeUtc,
}

super::redacted_debug!(Model);

#[derive(Copy, Clone, Debug, EnumIter, DeriveRelation)]
pub enum Relation {}

impl ActiveModelBehavior for ActiveModel {}
