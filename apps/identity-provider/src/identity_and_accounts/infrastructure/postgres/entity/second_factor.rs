//! Tabla `second_factors`. El secreto TOTP va **cifrado**.

use sea_orm::entity::prelude::*;

#[derive(Clone, PartialEq, DeriveEntityModel)]
#[sea_orm(table_name = "second_factors")]
pub struct Model {
	#[sea_orm(primary_key, auto_increment = false)]
	pub account_id: String,
	#[sea_orm(primary_key, auto_increment = false)]
	pub kind: String,
	pub status: String,
	pub secret_encrypted: Option<Vec<u8>>,
	pub last_accepted_step: Option<i64>,
	pub created_at: DateTimeUtc,
	pub confirmed_at: Option<DateTimeUtc>,
}

// `Debug` manual: nunca imprime el secreto (cifrado).
impl std::fmt::Debug for Model {
	fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
		f.debug_struct("Model")
			.field("account_id", &self.account_id)
			.field("kind", &self.kind)
			.field("status", &self.status)
			.finish_non_exhaustive()
	}
}

#[derive(Copy, Clone, Debug, EnumIter, DeriveRelation)]
pub enum Relation {}

impl ActiveModelBehavior for ActiveModel {}
