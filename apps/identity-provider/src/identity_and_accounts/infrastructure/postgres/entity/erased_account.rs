//! Tabla `erased_accounts`: lo que queda de una cuenta `borrada`.

use sea_orm::entity::prelude::*;

#[derive(Clone, Debug, PartialEq, DeriveEntityModel)]
#[sea_orm(table_name = "erased_accounts")]
pub struct Model {
	#[sea_orm(primary_key, auto_increment = false)]
	pub sub: String,
	pub terms_version: String,
	pub terms_accepted_at: DateTimeUtc,
	pub erased_at: DateTimeUtc,
}

#[derive(Copy, Clone, Debug, EnumIter, DeriveRelation)]
pub enum Relation {}

impl ActiveModelBehavior for ActiveModel {}
