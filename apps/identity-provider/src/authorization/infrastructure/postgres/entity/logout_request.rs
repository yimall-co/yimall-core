//! Table `logout_requests`.

use sea_orm::entity::prelude::*;

#[derive(Clone, Debug, PartialEq, DeriveEntityModel)]
#[sea_orm(table_name = "logout_requests")]
pub struct Model {
	#[sea_orm(primary_key, auto_increment = false)]
	pub id_hash: String,
	pub browser_hash: String,
	pub client_id: Option<String>,
	pub redirect_uri: Option<String>,
	pub state: Option<String>,
	pub sub: Option<String>,
	pub logout_hint: Option<String>,
	pub created_at: DateTimeUtc,
	pub done_at: Option<DateTimeUtc>,
	pub completed_at: Option<DateTimeUtc>,
}

#[derive(Copy, Clone, Debug, EnumIter, DeriveRelation)]
pub enum Relation {}

impl ActiveModelBehavior for ActiveModel {}
