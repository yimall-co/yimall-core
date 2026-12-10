//! Tabla `account_client_ids` (`client_id` guardados por cuenta, FR-080).

use sea_orm::entity::prelude::*;

#[derive(Clone, PartialEq, DeriveEntityModel)]
#[sea_orm(table_name = "account_client_ids")]
pub struct Model {
	#[sea_orm(primary_key, auto_increment = true)]
	pub id: i64,
	pub sub: String,
	pub client_id: String,
	pub stored_at: DateTimeUtc,
}

// Sin el `sub` (dato personal).
impl std::fmt::Debug for Model {
	fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
		f.debug_struct("account_client::Model")
			.field("client_id", &self.client_id)
			.finish_non_exhaustive()
	}
}

#[derive(Copy, Clone, Debug, EnumIter, DeriveRelation)]
pub enum Relation {}

impl ActiveModelBehavior for ActiveModel {}
