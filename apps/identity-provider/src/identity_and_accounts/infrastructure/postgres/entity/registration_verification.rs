//! Tabla `registration_verifications`: a lo sumo una por cuenta.

use sea_orm::entity::prelude::*;

#[derive(Clone, PartialEq, DeriveEntityModel)]
#[sea_orm(table_name = "registration_verifications")]
pub struct Model {
	#[sea_orm(primary_key, auto_increment = false)]
	pub account_id: String,
	pub email: String,
	pub code_hash: String,
	pub browser_token_hash: String,
	pub issued_at: DateTimeUtc,
	pub expires_at: DateTimeUtc,
	pub failed_attempts: i32,
	pub consumed_at: Option<DateTimeUtc>,
}

// `Debug` manual: nunca imprime el correo ni los hashes.
impl std::fmt::Debug for Model {
	fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
		f.debug_struct("Model")
			.field("account_id", &self.account_id)
			.finish_non_exhaustive()
	}
}

#[derive(Copy, Clone, Debug, EnumIter, DeriveRelation)]
pub enum Relation {}

impl ActiveModelBehavior for ActiveModel {}
