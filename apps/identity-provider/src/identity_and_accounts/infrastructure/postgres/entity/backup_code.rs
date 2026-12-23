//! Tabla `backup_codes`: solo el hash de cada código.

use sea_orm::entity::prelude::*;

#[derive(Clone, PartialEq, DeriveEntityModel)]
#[sea_orm(table_name = "backup_codes")]
pub struct Model {
	#[sea_orm(primary_key, auto_increment = false)]
	pub account_id: String,
	#[sea_orm(primary_key, auto_increment = false)]
	pub slot: i16,
	pub code_hash: String,
	pub issued_at: DateTimeUtc,
	pub used_at: Option<DateTimeUtc>,
}

// `Debug` manual: nunca imprime el hash.
impl std::fmt::Debug for Model {
	fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
		f.debug_struct("Model")
			.field("account_id", &self.account_id)
			.field("slot", &self.slot)
			.finish_non_exhaustive()
	}
}

#[derive(Copy, Clone, Debug, EnumIter, DeriveRelation)]
pub enum Relation {}

impl ActiveModelBehavior for ActiveModel {}
