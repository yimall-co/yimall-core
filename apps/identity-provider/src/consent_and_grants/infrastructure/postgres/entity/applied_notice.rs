//! Table `applied_notices`.

use sea_orm::entity::prelude::*;

#[derive(Clone, Debug, PartialEq, DeriveEntityModel)]
#[sea_orm(table_name = "applied_notices")]
pub struct Model {
	#[sea_orm(primary_key, auto_increment = false)]
	pub source: String,
	#[sea_orm(primary_key, auto_increment = false)]
	pub notice_id: String,
	pub applied_at: DateTimeUtc,
}

#[derive(Copy, Clone, Debug, EnumIter, DeriveRelation)]
pub enum Relation {}

impl ActiveModelBehavior for ActiveModel {}
