//! Tabla `audit_events` (append-only: la base rechaza UPDATE y DELETE).

use sea_orm::entity::prelude::*;

#[derive(Clone, Debug, PartialEq, DeriveEntityModel)]
#[sea_orm(table_name = "audit_events")]
pub struct Model {
	#[sea_orm(primary_key)]
	pub id: i64,
	pub event_type: String,
	pub occurred_at: DateTimeUtc,
	pub actor_kind: String,
	pub actor_client_id: Option<String>,
	pub subject_kind: String,
	pub subject_id: String,
}

#[derive(Copy, Clone, Debug, EnumIter, DeriveRelation)]
pub enum Relation {}

impl ActiveModelBehavior for ActiveModel {}
