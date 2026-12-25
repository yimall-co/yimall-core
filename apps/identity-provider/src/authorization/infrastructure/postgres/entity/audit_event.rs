//! Table `audit_events`.

use sea_orm::entity::prelude::*;

#[derive(Clone, Debug, PartialEq, DeriveEntityModel)]
#[sea_orm(table_name = "audit_events")]
pub struct Model {
	#[sea_orm(primary_key, auto_increment = true)]
	pub id: i64,
	pub event_type: String,
	pub occurred_at: DateTimeUtc,
	pub client_id: Option<String>,
	pub sub: Option<String>,
	pub cause: Option<String>,
	pub actor: Option<String>,
	pub ip: Option<String>,
	pub correlation_id: Option<String>,
	pub details: Json,
}

#[derive(Copy, Clone, Debug, EnumIter, DeriveRelation)]
pub enum Relation {}

impl ActiveModelBehavior for ActiveModel {}
