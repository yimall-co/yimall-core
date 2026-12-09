//! Tabla `webhook_deliveries` (entregas de alertas al webhook).

use sea_orm::entity::prelude::*;

#[derive(Clone, Debug, PartialEq, DeriveEntityModel)]
#[sea_orm(table_name = "webhook_deliveries")]
pub struct Model {
	#[sea_orm(primary_key, auto_increment = true)]
	pub id: i64,
	pub alert_id: String,
	pub body: String,
	pub created_at: DateTimeUtc,
	pub failed_attempts: i32,
	pub next_attempt_at: DateTimeUtc,
	pub delivered_at: Option<DateTimeUtc>,
}

#[derive(Copy, Clone, Debug, EnumIter, DeriveRelation)]
pub enum Relation {}

impl ActiveModelBehavior for ActiveModel {}
