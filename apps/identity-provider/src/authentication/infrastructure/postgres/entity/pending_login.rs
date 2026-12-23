//! Table `pending_logins`: logins waiting for their second factor or enrollment.

use sea_orm::entity::prelude::*;

#[derive(Clone, PartialEq, DeriveEntityModel)]
#[sea_orm(table_name = "pending_logins")]
pub struct Model {
	#[sea_orm(primary_key, auto_increment = false)]
	pub handle_hash: String,
	pub request_id: String,
	pub sub: String,
	pub identifier_hash: String,
	pub browser_id_hash: String,
	pub remember: bool,
	pub close_sid: Option<String>,
	pub step: String,
	pub created_at: DateTimeUtc,
	pub step_up_sid: Option<String>,
}

super::redacted_debug!(Model);

#[derive(Copy, Clone, Debug, EnumIter, DeriveRelation)]
pub enum Relation {}

impl ActiveModelBehavior for ActiveModel {}
