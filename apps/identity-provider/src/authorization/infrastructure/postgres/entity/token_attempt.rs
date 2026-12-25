//! Table `token_attempts`.

use sea_orm::entity::prelude::*;

#[derive(Clone, Debug, PartialEq, DeriveEntityModel)]
#[sea_orm(table_name = "token_attempts")]
pub struct Model {
	#[sea_orm(primary_key, auto_increment = false)]
	pub client_id: String,
	#[sea_orm(primary_key, auto_increment = false)]
	pub ip: String,
	pub failures: Json,
	pub blocked_until: Option<DateTimeUtc>,
	/// The newest failure, for the purge.
	pub last_failure_at: Option<DateTimeUtc>,
}

#[derive(Copy, Clone, Debug, EnumIter, DeriveRelation)]
pub enum Relation {}

impl ActiveModelBehavior for ActiveModel {}
