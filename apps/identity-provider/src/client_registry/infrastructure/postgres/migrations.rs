//! Migraciones SQL versionadas y su ejecutor idempotente.
//!
//! Cada migración es un archivo plano de `migrations/` incluido con
//! `include_str!`. [`migrate`] las aplica en orden, **una transacción por
//! migración**, y anota cada una en `schema_migrations` (versión, nombre y
//! suma SHA-256 del SQL). Volver a ejecutarlo no repite nada; cambiar el SQL
//! de una migración ya aplicada, o encontrar en la base una versión que el
//! código no conoce, es un error en vez de un arreglo silencioso.
//!
//! La lógica (orden, idempotencia, comprobaciones) está en [`run_migrations`],
//! que trabaja contra el trait [`MigrationBackend`] y se prueba sin base de
//! datos; `postgres::Client` es la implementación real.

use sha2::{Digest, Sha256};
use thiserror::Error;

use super::pool::PgPool;

/// Una migración SQL.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Migration {
	/// Versión: entera, creciente y sin huecos a partir de 1.
	pub version: i64,
	pub name: &'static str,
	pub sql: &'static str,
}

impl Migration {
	/// Suma SHA-256 (hexadecimal) del SQL, para detectar migraciones
	/// editadas después de aplicarse.
	pub fn checksum(&self) -> String {
		let digest = Sha256::digest(self.sql.as_bytes());
		digest.iter().map(|byte| format!("{byte:02x}")).collect()
	}
}

/// Migraciones del esquema, en orden.
pub const MIGRATIONS: &[Migration] = &[
	Migration {
		version: 1,
		name: "clients_and_initial_access_tokens",
		sql: include_str!("../../../../migrations/0001_clients_and_initial_access_tokens.sql"),
	},
	Migration {
		version: 2,
		name: "audit_events",
		sql: include_str!("../../../../migrations/0002_audit_events.sql"),
	},
	Migration {
		version: 3,
		name: "registration_attempts",
		sql: include_str!("../../../../migrations/0003_registration_attempts.sql"),
	},
];

/// Una migración ya registrada en `schema_migrations`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppliedMigration {
	pub version: i64,
	pub checksum: String,
}

/// Resultado de [`run_migrations`].
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct MigrationReport {
	/// Versiones aplicadas en esta ejecución, en orden.
	pub applied: Vec<i64>,
	/// Cuántas ya estaban aplicadas.
	pub already_applied: usize,
}

/// Fallo de una migración. No incluye SQL ni valores.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum MigrationError {
	#[error("fallo de la base de datos al {step} (SQLSTATE {sqlstate})")]
	Database {
		step: &'static str,
		sqlstate: String,
	},
	#[error("la migración {version} se editó después de aplicarse (la suma no coincide)")]
	ChecksumMismatch { version: i64 },
	#[error("la base tiene la migración {version}, que este programa no conoce")]
	UnknownApplied { version: i64 },
	#[error("las migraciones aplicadas no son un prefijo ordenado: falta la versión {missing}")]
	OutOfOrder { missing: i64 },
	#[error("definición de migraciones inválida: {0}")]
	InvalidDefinition(&'static str),
}

/// Lo que el ejecutor necesita de la base de datos.
pub trait MigrationBackend {
	/// Toma un candado exclusivo entre procesos (dos instancias arrancando a
	/// la vez no migran en paralelo).
	fn lock(&mut self) -> Result<(), MigrationError>;
	fn unlock(&mut self) -> Result<(), MigrationError>;
	/// Crea `schema_migrations` si no existe.
	fn ensure_history_table(&mut self) -> Result<(), MigrationError>;
	fn applied(&mut self) -> Result<Vec<AppliedMigration>, MigrationError>;
	/// Aplica una migración y la anota, todo en **una** transacción: si algo
	/// falla no queda nada.
	fn apply(&mut self, migration: &Migration) -> Result<(), MigrationError>;
}

/// Aplica las migraciones pendientes de `migrations` contra `backend`.
///
/// Es idempotente: con todo aplicado no hace nada. Se niega a continuar si
/// la base tiene una versión desconocida, un hueco o una suma distinta.
pub fn run_migrations(
	backend: &mut dyn MigrationBackend,
	migrations: &[Migration],
) -> Result<MigrationReport, MigrationError> {
	validate_definition(migrations)?;
	backend.lock()?;
	let outcome = run_locked(backend, migrations);
	// Siempre se intenta soltar; el error de la migración manda.
	let unlocked = backend.unlock();
	let report = outcome?;
	unlocked?;
	Ok(report)
}

fn validate_definition(migrations: &[Migration]) -> Result<(), MigrationError> {
	for (index, migration) in migrations.iter().enumerate() {
		let expected = i64::try_from(index + 1)
			.map_err(|_| MigrationError::InvalidDefinition("demasiadas migraciones"))?;
		if migration.version != expected {
			return Err(MigrationError::InvalidDefinition(
				"las versiones deben ser 1, 2, 3… sin huecos ni repetidas",
			));
		}
		if migration.sql.trim().is_empty() {
			return Err(MigrationError::InvalidDefinition(
				"una migración no puede estar vacía",
			));
		}
	}
	Ok(())
}

fn run_locked(
	backend: &mut dyn MigrationBackend,
	migrations: &[Migration],
) -> Result<MigrationReport, MigrationError> {
	backend.ensure_history_table()?;
	let mut applied = backend.applied()?;
	applied.sort_by_key(|migration| migration.version);
	for (index, done) in applied.iter().enumerate() {
		let known = migrations
			.iter()
			.find(|migration| migration.version == done.version)
			.ok_or(MigrationError::UnknownApplied {
				version: done.version,
			})?;
		let expected = i64::try_from(index + 1).unwrap_or(i64::MAX);
		if done.version != expected {
			return Err(MigrationError::OutOfOrder { missing: expected });
		}
		if known.checksum() != done.checksum {
			return Err(MigrationError::ChecksumMismatch {
				version: done.version,
			});
		}
	}
	let mut report = MigrationReport {
		applied: Vec::new(),
		already_applied: applied.len(),
	};
	for migration in migrations.iter().skip(applied.len()) {
		backend.apply(migration)?;
		report.applied.push(migration.version);
	}
	Ok(report)
}

/// Aplica [`MIGRATIONS`] a la base del pool.
pub fn migrate(pool: &PgPool) -> Result<MigrationReport, MigrationError> {
	let mut conn = pool.get().map_err(|_| MigrationError::Database {
		step: "obtener una conexión",
		sqlstate: "n/d".to_owned(),
	})?;
	run_migrations(&mut *conn, MIGRATIONS)
}

/// Clave del candado consultivo de sesión que serializa las migraciones.
const MIGRATION_LOCK_KEY: i64 = 0x7472_7563_6b65_7201;

fn database_error(step: &'static str, error: &postgres::Error) -> MigrationError {
	MigrationError::Database {
		step,
		sqlstate: error
			.code()
			.map_or_else(|| "n/d".to_owned(), |state| state.code().to_owned()),
	}
}

impl MigrationBackend for postgres::Client {
	fn lock(&mut self) -> Result<(), MigrationError> {
		self.execute("SELECT pg_advisory_lock($1)", &[&MIGRATION_LOCK_KEY])
			.map(|_| ())
			.map_err(|e| database_error("tomar el candado de migraciones", &e))
	}

	fn unlock(&mut self) -> Result<(), MigrationError> {
		self.execute("SELECT pg_advisory_unlock($1)", &[&MIGRATION_LOCK_KEY])
			.map(|_| ())
			.map_err(|e| database_error("soltar el candado de migraciones", &e))
	}

	fn ensure_history_table(&mut self) -> Result<(), MigrationError> {
		self.batch_execute(
			"CREATE TABLE IF NOT EXISTS schema_migrations (\
				version bigint PRIMARY KEY, \
				name text NOT NULL, \
				checksum text NOT NULL, \
				applied_at timestamptz NOT NULL DEFAULT now())",
		)
		.map_err(|e| database_error("crear schema_migrations", &e))
	}

	fn applied(&mut self) -> Result<Vec<AppliedMigration>, MigrationError> {
		let rows = self
			.query(
				"SELECT version, checksum FROM schema_migrations ORDER BY version",
				&[],
			)
			.map_err(|e| database_error("leer schema_migrations", &e))?;
		rows.iter()
			.map(|row| {
				Ok(AppliedMigration {
					version: row
						.try_get(0)
						.map_err(|e| database_error("leer schema_migrations", &e))?,
					checksum: row
						.try_get(1)
						.map_err(|e| database_error("leer schema_migrations", &e))?,
				})
			})
			.collect()
	}

	fn apply(&mut self, migration: &Migration) -> Result<(), MigrationError> {
		let step = "aplicar una migración";
		let mut tx = self.transaction().map_err(|e| database_error(step, &e))?;
		tx.batch_execute(migration.sql)
			.map_err(|e| database_error(step, &e))?;
		tx.execute(
			"INSERT INTO schema_migrations (version, name, checksum) VALUES ($1, $2, $3)",
			&[&migration.version, &migration.name, &migration.checksum()],
		)
		.map_err(|e| database_error(step, &e))?;
		tx.commit().map_err(|e| database_error(step, &e))
	}
}
