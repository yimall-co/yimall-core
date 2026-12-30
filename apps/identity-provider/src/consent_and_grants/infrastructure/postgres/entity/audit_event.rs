//! Table `audit_events`.

use sea_orm::entity::prelude::*;

#[derive(Clone, Debug, PartialEq, DeriveEntityModel)]
#[sea_orm(table_name = "audit_events")]
pub struct Model {
	#[sea_orm(primary_key, auto_increment = true)]
	pub id: i64,
	pub event_type: String,
	pub occurred_at: DateTimeUtc,
	pub sub: Option<String>,
	pub client_id: Option<String>,
	#[sea_orm(column_type = "JsonBinary")]
	pub scopes: Json,
	#[sea_orm(column_type = "JsonBinary")]
	pub claims: Json,
	pub cause: Option<String>,
	pub actor_type: String,
	pub actor_id: Option<String>,
	pub ip: Option<String>,
	pub user_agent: Option<String>,
}

#[derive(Copy, Clone, Debug, EnumIter, DeriveRelation)]
pub enum Relation {}

impl ActiveModelBehavior for ActiveModel {}
