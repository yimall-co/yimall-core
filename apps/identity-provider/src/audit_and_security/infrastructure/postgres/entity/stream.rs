//! Tabla `streams` (un stream SSF por cliente).

use sea_orm::entity::prelude::*;

#[derive(Clone, Debug, PartialEq, DeriveEntityModel)]
#[sea_orm(table_name = "streams")]
pub struct Model {
	#[sea_orm(primary_key, auto_increment = true)]
	pub id: i64,
	pub client_id: String,
	pub delivery_method: String,
	pub endpoint_url: Option<String>,
	pub events_requested: Json,
	pub status: String,
	pub disabled_by_admin: bool,
	pub suspended_from: Option<String>,
	pub created_at: DateTimeUtc,
	pub updated_at: DateTimeUtc,
}

#[derive(Copy, Clone, Debug, EnumIter, DeriveRelation)]
pub enum Relation {}

impl ActiveModelBehavior for ActiveModel {}
