//! Tabla `clients`.

use sea_orm::entity::prelude::*;

#[derive(Clone, Debug, PartialEq, DeriveEntityModel)]
#[sea_orm(table_name = "clients")]
pub struct Model {
	#[sea_orm(primary_key, auto_increment = false)]
	pub client_id: String,
	pub status: String,
	pub trust_level: String,
	pub registration_origin: String,
	pub issued_at: DateTimeUtc,
	pub secret_hash: Option<Vec<u8>>,
	pub registration_token_hash: Option<Vec<u8>>,
	#[sea_orm(column_type = "JsonBinary")]
	pub metadata: Json,
	pub tokens_invalid_before: Option<DateTimeUtc>,
}

#[derive(Copy, Clone, Debug, EnumIter, DeriveRelation)]
pub enum Relation {}

impl ActiveModelBehavior for ActiveModel {}
