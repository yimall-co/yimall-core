//! Tabla `pending_sets` (SETs pendientes de un stream).

use sea_orm::entity::prelude::*;

#[derive(Clone, PartialEq, DeriveEntityModel)]
#[sea_orm(table_name = "pending_sets")]
pub struct Model {
	#[sea_orm(primary_key, auto_increment = true)]
	pub id: i64,
	pub jti: String,
	pub client_id: String,
	pub event_uri: String,
	pub claims: String,
	pub jws: Option<String>,
	pub generated_at: DateTimeUtc,
	pub state: String,
	pub sign_attempts: i32,
	pub next_sign_attempt_at: DateTimeUtc,
	pub delivery_attempts: i32,
	pub next_delivery_attempt_at: Option<DateTimeUtc>,
	pub resolved_at: Option<DateTimeUtc>,
	pub discard_reason: Option<String>,
}

// Sin los claims ni el JWS (llevan el `sub`).
impl std::fmt::Debug for Model {
	fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
		f.debug_struct("pending_set::Model")
			.field("jti", &self.jti)
			.field("client_id", &self.client_id)
			.field("state", &self.state)
			.field("claims", &"<redacted>")
			.field("jws", &"<redacted>")
			.finish_non_exhaustive()
	}
}

#[derive(Copy, Clone, Debug, EnumIter, DeriveRelation)]
pub enum Relation {}

impl ActiveModelBehavior for ActiveModel {}
