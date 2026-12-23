//! Table `outbox_failed_events`: events set aside by a permanent error.

use sea_orm::entity::prelude::*;

#[derive(Clone, PartialEq, DeriveEntityModel)]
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

super::redacted_debug!(Model);

#[derive(Copy, Clone, Debug, EnumIter, DeriveRelation)]
pub enum Relation {}

impl ActiveModelBehavior for ActiveModel {}
