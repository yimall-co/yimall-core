//! Tabla `processed_events`: idempotencia de los suscriptores del outbox.

use sea_orm::entity::prelude::*;

#[derive(Clone, Debug, PartialEq, DeriveEntityModel)]
#[sea_orm(table_name = "processed_events")]
pub struct Model {
	#[sea_orm(primary_key, auto_increment = false)]
	pub subscriber: String,
	#[sea_orm(primary_key, auto_increment = false)]
	pub event_id: String,
	pub processed_at: DateTimeUtc,
}

#[derive(Copy, Clone, Debug, EnumIter, DeriveRelation)]
pub enum Relation {}

impl ActiveModelBehavior for ActiveModel {}
