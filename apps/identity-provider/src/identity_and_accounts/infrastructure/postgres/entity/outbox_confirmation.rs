//! Tabla `outbox_confirmations`: lo que cada suscriptor ya resolvió.

use sea_orm::entity::prelude::*;

#[derive(Clone, Debug, PartialEq, DeriveEntityModel)]
#[sea_orm(table_name = "outbox_confirmations")]
pub struct Model {
	#[sea_orm(primary_key, auto_increment = false)]
	pub event_id: String,
	#[sea_orm(primary_key, auto_increment = false)]
	pub subscriber: String,
	pub outcome: String,
	pub confirmed_at: DateTimeUtc,
}

#[derive(Copy, Clone, Debug, EnumIter, DeriveRelation)]
pub enum Relation {}

impl ActiveModelBehavior for ActiveModel {}
