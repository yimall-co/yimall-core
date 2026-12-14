//! Contadores de ventana deslizante del autorregistro (decisión 4 del ODD).
//!
//! - `verification_sends`: un envío de código por fila, por correo de destino
//!   (3 cada 15 minutos, BR-004). Los vencidos se purgan al consultar la
//!   ventana de ese correo.
//! - `registration_attempts`: un intento de autorregistro por fila y por IP
//!   (10 por hora, BR-007). Los vencidos se purgan al consultar cualquier IP.
//!   La IP guarda solo su texto normalizado: no hay perfil ni credenciales.

use sea_orm_migration::prelude::*;

use super::run_sql;

#[derive(DeriveMigrationName)]
pub struct Migration;

const UP: &str = r#"
CREATE TABLE verification_sends (
	id bigserial PRIMARY KEY,
	email text NOT NULL,
	sent_at timestamptz NOT NULL,
	CONSTRAINT verification_sends_email_normalized CHECK (email = lower(email))
);
CREATE INDEX verification_sends_email_sent_idx ON verification_sends (email, sent_at);

CREATE TABLE registration_attempts (
	id bigserial PRIMARY KEY,
	ip text NOT NULL,
	attempted_at timestamptz NOT NULL,
	CONSTRAINT registration_attempts_ip_length CHECK (length(ip) BETWEEN 2 AND 45)
);
CREATE INDEX registration_attempts_ip_idx ON registration_attempts (ip, attempted_at);
CREATE INDEX registration_attempts_at_idx ON registration_attempts (attempted_at);
"#;

const DOWN: &str = "DROP TABLE registration_attempts; DROP TABLE verification_sends;";

#[async_trait::async_trait]
impl MigrationTrait for Migration {
	async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
		run_sql(manager, UP).await
	}

	async fn down(&self, manager: &SchemaManager) -> Result<(), DbErr> {
		run_sql(manager, DOWN).await
	}
}
