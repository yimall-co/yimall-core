//! Table `sessions`: only hashes of the cookie value and of the browser id.

use sea_orm::entity::prelude::*;

#[derive(Clone, PartialEq, DeriveEntityModel)]
#[sea_orm(table_name = "sessions")]
pub struct Model {
	#[sea_orm(primary_key, auto_increment = false)]
	pub sid: String,
	pub cookie_hash: String,
	pub sub: String,
	pub acr: String,
	pub amr: String,
	pub browser_id_hash: String,
	pub slot: i16,
	pub remember: bool,
	pub auth_time: DateTimeUtc,
	pub created_at: DateTimeUtc,
	pub last_seen_at: DateTimeUtc,
	pub expires_at: DateTimeUtc,
	pub ip: Option<String>,
	pub user_agent: Option<String>,
	pub closed_at: Option<DateTimeUtc>,
	pub close_cause: Option<String>,
}

super::redacted_debug!(Model);

#[derive(Copy, Clone, Debug, EnumIter, DeriveRelation)]
pub enum Relation {}

impl ActiveModelBehavior for ActiveModel {}
