//! Tabla `central_events` (copia central; la base rechaza los UPDATE).

use sea_orm::entity::prelude::*;

#[derive(Clone, Debug, PartialEq, DeriveEntityModel)]
#[sea_orm(table_name = "central_events")]
pub struct Model {
	#[sea_orm(primary_key, auto_increment = true)]
	pub id: i64,
	pub source_event_id: String,
	pub source_context: String,
	pub event_type: String,
	pub sub: Option<String>,
	pub client_id: Option<String>,
	pub ip: Option<String>,
	pub occurred_at: DateTimeUtc,
	pub stored_at: DateTimeUtc,
	pub payload: Json,
}

#[derive(Copy, Clone, Debug, EnumIter, DeriveRelation)]
pub enum Relation {}

impl ActiveModelBehavior for ActiveModel {}
