//! Step-up of a `pwd` session to `mfa` (FR-092, decision 16 of the feature
//! document).
//!
//! - `pending_logins.step_up_sid`: the `sid` of the session that completing
//!   the pending login steps up instead of opening a new one. Nullable: a
//!   normal pending login has none. When present, the step must be
//!   `second_factor` and there is no session to close, so
//!   `CHECK (step_up_sid IS NULL OR ...)` keeps the shape consistent.

use sea_orm_migration::prelude::*;

use super::run_sql;

#[derive(DeriveMigrationName)]
pub struct Migration;

const UP: &str = r#"
ALTER TABLE pending_logins ADD COLUMN step_up_sid text;

ALTER TABLE pending_logins ADD CONSTRAINT pending_logins_step_up_sid_format CHECK (
	step_up_sid IS NULL OR step_up_sid ~ '^[A-Za-z0-9_-]{43}$'
);

ALTER TABLE pending_logins ADD CONSTRAINT pending_logins_step_up_shape CHECK (
	step_up_sid IS NULL OR (step = 'second_factor' AND close_sid IS NULL)
);
"#;

const DOWN: &str = r#"
ALTER TABLE pending_logins DROP CONSTRAINT pending_logins_step_up_shape;
ALTER TABLE pending_logins DROP CONSTRAINT pending_logins_step_up_sid_format;
ALTER TABLE pending_logins DROP COLUMN step_up_sid;
"#;

#[async_trait::async_trait]
impl MigrationTrait for Migration {
	async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
		run_sql(manager, UP).await
	}

	async fn down(&self, manager: &SchemaManager) -> Result<(), DbErr> {
		run_sql(manager, DOWN).await
	}
}
