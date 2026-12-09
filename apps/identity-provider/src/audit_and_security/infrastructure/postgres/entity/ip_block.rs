//! Tabla `ip_blocks` (bloqueos de IP; el historial se conserva).

use sea_orm::entity::prelude::*;

#[derive(Clone, Debug, PartialEq, DeriveEntityModel)]
#[sea_orm(table_name = "ip_blocks")]
pub struct Model {
	#[sea_orm(primary_key, auto_increment = true)]
	pub id: i64,
	pub block_id: String,
	pub ip: String,
	pub alert_id: String,
	pub started_at: DateTimeUtc,
	pub expires_at: DateTimeUtc,
	pub ended_at: Option<DateTimeUtc>,
	pub end_cause: Option<String>,
}

#[derive(Copy, Clone, Debug, EnumIter, DeriveRelation)]
pub enum Relation {}

impl ActiveModelBehavior for ActiveModel {}
