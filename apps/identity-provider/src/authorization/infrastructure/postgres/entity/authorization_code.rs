//! Table `authorization_codes`.

use sea_orm::entity::prelude::*;

#[derive(Clone, Debug, PartialEq, DeriveEntityModel)]
#[sea_orm(table_name = "authorization_codes")]
pub struct Model {
	#[sea_orm(primary_key, auto_increment = false)]
	pub code_hash: String,
	pub client_id: String,
	pub redirect_uri: String,
	pub code_challenge: String,
	pub scopes: String,
	pub resources: Json,
	pub nonce: Option<String>,
	pub claims: Json,
	pub sub: String,
	pub auth_time: DateTimeUtc,
	pub acr: String,
	pub amr: Json,
	pub sid: String,
	pub issued_at: DateTimeUtc,
	pub expires_at: DateTimeUtc,
	pub redeemed_at: Option<DateTimeUtc>,
	pub revocation_cause: Option<String>,
	pub revocation_account_state: Option<String>,
	pub revoked_at: Option<DateTimeUtc>,
}

#[derive(Copy, Clone, Debug, EnumIter, DeriveRelation)]
pub enum Relation {}

impl ActiveModelBehavior for ActiveModel {}
