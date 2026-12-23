//! Tabla `audit_events`: auditoría local, inmutable y permanente.

use sea_orm::entity::prelude::*;

#[derive(Clone, Debug, PartialEq, DeriveEntityModel)]
#[sea_orm(table_name = "audit_events")]
pub struct Model {
	#[sea_orm(primary_key, auto_increment = true)]
	pub id: i64,
	pub event_type: String,
	pub subject: Option<String>,
	pub actor_kind: String,
	pub actor_value: Option<String>,
	pub ip: Option<String>,
	pub user_agent: Option<String>,
	pub occurred_at: DateTimeUtc,
	pub source_event_id: Option<String>,
}

#[derive(Copy, Clone, Debug, EnumIter, DeriveRelation)]
pub enum Relation {}

impl ActiveModelBehavior for ActiveModel {}
