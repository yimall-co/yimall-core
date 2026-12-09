//! Tabla `alerts` (alertas de detección; la base rechaza UPDATE y DELETE).

use sea_orm::entity::prelude::*;

#[derive(Clone, Debug, PartialEq, DeriveEntityModel)]
#[sea_orm(table_name = "alerts")]
pub struct Model {
	#[sea_orm(primary_key, auto_increment = true)]
	pub id: i64,
	pub alert_id: String,
	pub detection_type: String,
	pub subject_kind: String,
	pub subject_value: String,
	pub window_start: Option<DateTimeUtc>,
	pub window_end: Option<DateTimeUtc>,
	pub threshold_failures: Option<i32>,
	pub threshold_distinct: Option<i32>,
	pub observed_failures: Option<i64>,
	pub observed_distinct: Option<i64>,
	pub operational_kind: Option<String>,
	pub raised_at: DateTimeUtc,
}

#[derive(Copy, Clone, Debug, EnumIter, DeriveRelation)]
pub enum Relation {}

impl ActiveModelBehavior for ActiveModel {}
