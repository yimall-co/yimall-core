//! Table `audit_events`: local audit trail, immutable and permanent.

use sea_orm::entity::prelude::*;

#[derive(Clone, PartialEq, DeriveEntityModel)]
#[sea_orm(table_name = "audit_events")]
pub struct Model {
	#[sea_orm(primary_key, auto_increment = true)]
	pub id: i64,
	pub event_type: String,
	pub subject: Option<String>,
	pub client_id: Option<String>,
	pub sid: Option<String>,
	pub cause: Option<String>,
	pub administrator_id: Option<String>,
	pub ip: Option<String>,
	pub user_agent: Option<String>,
	pub occurred_at: DateTimeUtc,
	pub source_event_id: Option<String>,
}

super::redacted_debug!(Model);

#[derive(Copy, Clone, Debug, EnumIter, DeriveRelation)]
pub enum Relation {}

impl ActiveModelBehavior for ActiveModel {}
