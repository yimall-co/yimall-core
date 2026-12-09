//! Tabla `keys`. Las columnas `private_*` solo llevan material **cifrado**.

use sea_orm::entity::prelude::*;

#[derive(Clone, PartialEq, DeriveEntityModel)]
#[sea_orm(table_name = "keys")]
pub struct Model {
	#[sea_orm(primary_key, auto_increment = false)]
	pub kid: String,
	pub alg: String,
	pub key_use: String,
	pub kty: String,
	pub crv: Option<String>,
	#[sea_orm(column_type = "JsonBinary")]
	pub public_jwk: Json,
	pub status: String,
	pub generated_at: DateTimeUtc,
	pub published_at: Option<DateTimeUtc>,
	pub activated_at: Option<DateTimeUtc>,
	pub retired_at: Option<DateTimeUtc>,
	pub expired_at: Option<DateTimeUtc>,
	pub revoked_at: Option<DateTimeUtc>,
	pub discarded_at: Option<DateTimeUtc>,
	pub private_format_version: Option<i16>,
	pub private_nonce: Option<Vec<u8>>,
	pub private_ciphertext: Option<Vec<u8>>,
}

// `Debug` manual: nunca imprime el material privado (cifrado) ni sus bytes.
impl std::fmt::Debug for Model {
	fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
		f.debug_struct("Model")
			.field("kid", &self.kid)
			.field("alg", &self.alg)
			.field("status", &self.status)
			.field("private_material", &"<redacted>")
			.finish_non_exhaustive()
	}
}

#[derive(Copy, Clone, Debug, EnumIter, DeriveRelation)]
pub enum Relation {}

impl ActiveModelBehavior for ActiveModel {}
