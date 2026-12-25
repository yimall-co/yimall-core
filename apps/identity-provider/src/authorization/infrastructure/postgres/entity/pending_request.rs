//! Table `pending_requests`.

use sea_orm::entity::prelude::*;

#[derive(Clone, Debug, PartialEq, DeriveEntityModel)]
#[sea_orm(table_name = "pending_requests")]
pub struct Model {
	#[sea_orm(primary_key, auto_increment = false)]
	pub id_hash: String,
	pub browser_hash: String,
	pub parameters: Json,
	pub authentication: Json,
	pub created_at: DateTimeUtc,
	pub completed_at: Option<DateTimeUtc>,
}

#[derive(Copy, Clone, Debug, EnumIter, DeriveRelation)]
pub enum Relation {}

impl ActiveModelBehavior for ActiveModel {}
