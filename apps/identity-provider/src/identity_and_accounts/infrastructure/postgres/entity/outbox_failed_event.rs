//! Tabla `outbox_failed_events`: eventos apartados por error permanente.

use sea_orm::entity::prelude::*;

#[derive(Clone, Debug, PartialEq, DeriveEntityModel)]
#[sea_orm(table_name = "outbox_failed_events")]
pub struct Model {
	#[sea_orm(primary_key, auto_increment = true)]
	pub id: i64,
	pub event_id: String,
	pub subscriber: String,
	pub schema_version: i16,
	pub event_type: String,
	pub aggregate_type: String,
	pub aggregate_id: String,
	pub payload: Json,
	pub occurred_at: DateTimeUtc,
	pub reason: String,
	pub failed_at: DateTimeUtc,
}

#[derive(Copy, Clone, Debug, EnumIter, DeriveRelation)]
pub enum Relation {}

impl ActiveModelBehavior for ActiveModel {}
