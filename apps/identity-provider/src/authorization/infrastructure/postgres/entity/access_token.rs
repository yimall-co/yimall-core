//! Table `access_tokens`.

use sea_orm::entity::prelude::*;

#[derive(Clone, Debug, PartialEq, DeriveEntityModel)]
#[sea_orm(table_name = "access_tokens")]
pub struct Model {
	#[sea_orm(primary_key, auto_increment = false)]
	pub jti: String,
	pub client_id: String,
	pub sub: Option<String>,
	pub scopes: String,
	pub audience: Json,
	pub code_hash: Option<String>,
	pub family_id: Option<String>,
	pub auth_time: Option<DateTimeUtc>,
	pub acr: Option<String>,
	pub amr: Option<Json>,
	pub sid: Option<String>,
	pub claims: Json,
	pub id_token_jti: Option<String>,
	pub issued_at: DateTimeUtc,
	pub expires_at: DateTimeUtc,
	pub revocation_cause: Option<String>,
	pub revocation_account_state: Option<String>,
	pub revoked_at: Option<DateTimeUtc>,
}

#[derive(Copy, Clone, Debug, EnumIter, DeriveRelation)]
pub enum Relation {}

impl ActiveModelBehavior for ActiveModel {}
