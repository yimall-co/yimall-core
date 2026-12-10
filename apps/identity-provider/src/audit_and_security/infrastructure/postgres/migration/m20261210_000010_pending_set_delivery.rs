//! Entrega push de los SETs (FR-058, FR-059): intentos fallidos y siguiente
//! intento de entrega, separados de los de firma (`sign_attempts`,
//! `next_sign_attempt_at`). `next_delivery_attempt_at` nulo significa «debido
//! en cuanto el SET esté firmado»; el arrendamiento de un ejecutor lo empuja
//! hacia adelante, igual que el de la firma.

use sea_orm_migration::prelude::*;

use super::run_sql;

#[derive(DeriveMigrationName)]
pub struct Migration;

const UP: &str = r#"
ALTER TABLE pending_sets
	ADD COLUMN delivery_attempts integer NOT NULL DEFAULT 0,
	ADD COLUMN next_delivery_attempt_at timestamptz,
	ADD CONSTRAINT pending_sets_delivery_attempts_nonnegative CHECK (delivery_attempts >= 0);
-- Entrega push: SETs firmados y pendientes, del más antiguo (de todos los
-- clientes; el filtro por stream push `enabled` es una subconsulta).
CREATE INDEX pending_sets_push_due_idx
	ON pending_sets (generated_at, id)
	WHERE state = 'pending' AND jws IS NOT NULL;
"#;

const DOWN: &str = r#"
DROP INDEX pending_sets_push_due_idx;
ALTER TABLE pending_sets
	DROP CONSTRAINT pending_sets_delivery_attempts_nonnegative,
	DROP COLUMN next_delivery_attempt_at,
	DROP COLUMN delivery_attempts;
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
