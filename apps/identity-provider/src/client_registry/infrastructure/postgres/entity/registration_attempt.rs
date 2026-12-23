//! Tabla `registration_attempts`: un registro completado por fila (BR-005).

use sea_orm::entity::prelude::*;

#[derive(Clone, Debug, PartialEq, DeriveEntityModel)]
#[sea_orm(table_name = "registration_attempts")]
pub struct Model {
	#[sea_orm(primary_key, auto_increment = true)]
	pub id: i64,
	/// Columna `inet`: se enlaza como texto y PostgreSQL la convierte.
	#[sea_orm(column_type = "custom(\"inet\")", save_as = "inet", select_as = "text")]
	pub ip: String,
	pub completed_at: DateTimeUtc,
}

#[derive(Copy, Clone, Debug, EnumIter, DeriveRelation)]
pub enum Relation {}

impl ActiveModelBehavior for ActiveModel {}
