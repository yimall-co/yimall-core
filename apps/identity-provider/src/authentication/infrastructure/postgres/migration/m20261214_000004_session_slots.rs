//! Session slots (decision 12 of the feature document, BR-007).
//!
//! Each open session of a browser lives in its own slot `0..=4`, with its own
//! cookie `__Host-idp_session_<n>`. The slot never changes during the life of
//! the session.
//!
//! - `sessions.slot`: `smallint NOT NULL`, `CHECK (slot IS NOT NULL AND slot
//!   BETWEEN 0 AND 4)`.
//! - A partial unique index on (`browser_id_hash`, `slot`) `WHERE closed_at IS
//!   NULL`: one open session per slot of the browser. Closing a session frees
//!   its slot.
//! - Rows that already exist get a slot: the open sessions of a browser are
//!   numbered from 0 in creation order (BR-007 allows at most 5, so the CHECK
//!   holds); closed ones get 0 because their slot is not exclusive.

use sea_orm_migration::prelude::*;

use super::run_sql;

#[derive(DeriveMigrationName)]
pub struct Migration;

const UP: &str = r#"
ALTER TABLE sessions ADD COLUMN slot smallint;

UPDATE sessions SET slot = 0 WHERE closed_at IS NOT NULL;

UPDATE sessions SET slot = numbered.slot
FROM (
	SELECT sid, (row_number() OVER (
		PARTITION BY browser_id_hash ORDER BY created_at, sid
	) - 1)::smallint % 5 AS slot
	FROM sessions
	WHERE closed_at IS NULL
) AS numbered
WHERE sessions.sid = numbered.sid;

ALTER TABLE sessions ALTER COLUMN slot SET NOT NULL;
ALTER TABLE sessions ADD CONSTRAINT sessions_slot_range CHECK (
	slot IS NOT NULL AND slot BETWEEN 0 AND 4
);

-- BR-007: one open session per slot of the browser.
CREATE UNIQUE INDEX sessions_open_browser_slot_key ON sessions (browser_id_hash, slot)
	WHERE closed_at IS NULL;
"#;

const DOWN: &str = r#"
DROP INDEX sessions_open_browser_slot_key;
ALTER TABLE sessions DROP CONSTRAINT sessions_slot_range;
ALTER TABLE sessions DROP COLUMN slot;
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
