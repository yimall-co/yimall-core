//! Tabla `audit_events` (auditoría propia; la base rechaza UPDATE, DELETE y
//! TRUNCATE y no hay política de expiración).

use sea_orm::entity::prelude::*;

#[derive(Clone, Debug, PartialEq, DeriveEntityModel)]
#[sea_orm(table_name = "audit_events")]
pub struct Model {
	#[sea_orm(primary_key, auto_increment = true)]
	pub id: i64,
	pub event_type: String,
	pub occurred_at: DateTimeUtc,
	pub actor_kind: Option<String>,
	pub actor_value: Option<String>,
	pub alert_id: Option<String>,
	pub ip: Option<String>,
	pub client_id: Option<String>,
	pub jti: Option<String>,
}

#[derive(Copy, Clone, Debug, EnumIter, DeriveRelation)]
pub enum Relation {}

impl ActiveModelBehavior for ActiveModel {}
