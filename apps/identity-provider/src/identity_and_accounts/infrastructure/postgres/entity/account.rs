//! Tabla `accounts`. `password_hash` solo lleva el hash Argon2id.

use sea_orm::entity::prelude::*;

#[derive(Clone, PartialEq, DeriveEntityModel)]
#[sea_orm(table_name = "accounts")]
pub struct Model {
	#[sea_orm(primary_key, auto_increment = false)]
	pub sub: String,
	pub state: String,
	pub origin: String,
	pub email: String,
	pub email_verified: bool,
	pub admin_role: bool,
	pub given_name: String,
	pub family_name: String,
	pub birth_date: Date,
	pub alias: Option<String>,
	pub alias_key: Option<String>,
	pub phone: Option<String>,
	pub password_hash: String,
	pub terms_version: String,
	pub terms_accepted_at: DateTimeUtc,
	pub deletion_due_at: Option<DateTimeUtc>,
	pub state_before_deletion: Option<String>,
	pub cancel_link_hash: Option<String>,
	pub password_changed_at: Option<DateTimeUtc>,
	pub created_at: DateTimeUtc,
	pub updated_at: DateTimeUtc,
}

// `Debug` manual: nunca imprime el hash ni los datos personales.
impl std::fmt::Debug for Model {
	fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
		f.debug_struct("Model")
			.field("sub", &self.sub)
			.field("state", &self.state)
			.finish_non_exhaustive()
	}
}

/// Proyección de la consulta de claims (US-013): no trae el hash de la
/// contraseña ni el teléfono.
#[derive(DerivePartialModel)]
#[sea_orm(entity = "Entity")]
pub struct ClaimsRow {
	pub sub: String,
	pub state: String,
	pub email: String,
	pub email_verified: bool,
	pub given_name: String,
	pub family_name: String,
	pub birth_date: Date,
	pub alias: Option<String>,
	pub updated_at: DateTimeUtc,
	pub password_changed_at: Option<DateTimeUtc>,
}

#[derive(Copy, Clone, Debug, EnumIter, DeriveRelation)]
pub enum Relation {}

impl ActiveModelBehavior for ActiveModel {}
