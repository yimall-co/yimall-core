//! Table `email_codes`: the live one-time code of an account.

use sea_orm::entity::prelude::*;

#[derive(Clone, PartialEq, DeriveEntityModel)]
#[sea_orm(table_name = "email_codes")]
pub struct Model {
	#[sea_orm(primary_key, auto_increment = false)]
	pub sub: String,
	pub purpose: String,
	pub code_hash: String,
	pub issued_at: DateTimeUtc,
	pub attempts: i32,
}

super::redacted_debug!(Model);

#[derive(Copy, Clone, Debug, EnumIter, DeriveRelation)]
pub enum Relation {}

impl ActiveModelBehavior for ActiveModel {}
