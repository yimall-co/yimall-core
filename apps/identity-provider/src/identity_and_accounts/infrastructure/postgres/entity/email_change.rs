//! Tabla `email_changes`: un cambio de correo pendiente por cuenta.

use sea_orm::entity::prelude::*;

#[derive(Clone, PartialEq, DeriveEntityModel)]
#[sea_orm(table_name = "email_changes")]
pub struct Model {
	#[sea_orm(primary_key, auto_increment = false)]
	pub account_id: String,
	pub new_email: String,
	pub code_hash: String,
	pub issued_at: DateTimeUtc,
	pub expires_at: DateTimeUtc,
	pub failed_attempts: i32,
}

// `Debug` manual: nunca imprime el correo ni el hash.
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
