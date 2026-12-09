//! `UnitOfWork` y repositorios transaccionales sobre PostgreSQL (SeaORM).

use std::sync::Arc;

use async_trait::async_trait;
use sea_orm::sea_query::OnConflict;
use sea_orm::{ActiveValue::NotSet, ColumnTrait, EntityTrait, QueryFilter, QuerySelect};

use super::codec::{audit_to_active, key_from_model, key_to_active};
use super::entity::{audit_event, key};
use super::error::sqlstate_of;
use super::outbox::PgOutboxWriter;
use super::pool::PgPool;
use super::session::Session;
use crate::key_management::application::ports::{Transaction, UnitOfWork};
use crate::key_management::domain::{
	Algorithm, AuditEvent, AuditLog, Key, KeyRepository, KeyStatus, Kid,
};
use crate::outbox::OutboxWriter;
use crate::shared_kernel::DomainError;

/// SQLSTATE de `unique_violation`.
const UNIQUE_VIOLATION: &str = "23505";

/// Abre transacciones sobre un pool de conexiones PostgreSQL.
///
/// Las transacciones **no** se serializan entre sí: corren en paralelo y la
/// consistencia sale de los bloqueos de fila (`SELECT … FOR UPDATE`, solo al
/// leer para mutar) y de los índices únicos parciales (NFR-007, ADR-002).
#[derive(Clone)]
pub struct PostgresUnitOfWork {
	pool: PgPool,
}

impl PostgresUnitOfWork {
	pub fn new(pool: PgPool) -> Self {
		Self { pool }
	}
}

#[async_trait]
impl UnitOfWork for PostgresUnitOfWork {
	async fn begin(&self) -> Result<Box<dyn Transaction + '_>, DomainError> {
		let session = Arc::new(Session::begin(&self.pool).await?);
		Ok(Box::new(PostgresTransaction {
			keys: PgKeys {
				session: Arc::clone(&session),
			},
			audit: PgAudit {
				session: Arc::clone(&session),
			},
			outbox: PgOutboxWriter {
				session: Arc::clone(&session),
			},
			session,
		}))
	}
}

/// Transacción abierta. Soltarla sin `commit` descarta la transacción
/// (cuando se suelta el último `Arc` de la sesión) y devuelve la conexión al
/// pool.
struct PostgresTransaction {
	keys: PgKeys,
	audit: PgAudit,
	outbox: PgOutboxWriter,
	session: Arc<Session>,
}

#[async_trait]
impl Transaction for PostgresTransaction {
	fn keys(&mut self) -> &mut dyn KeyRepository {
		&mut self.keys
	}

	fn audit(&mut self) -> &mut dyn AuditLog {
		&mut self.audit
	}

	fn outbox(&mut self) -> &mut dyn OutboxWriter {
		&mut self.outbox
	}

	async fn commit(self: Box<Self>) -> Result<(), DomainError> {
		let Self {
			keys,
			audit,
			outbox,
			session,
		} = *self;
		// Los repositorios comparten la sesión: se sueltan para poder
		// consumirla al confirmar.
		drop((keys, audit, outbox));
		match Arc::try_unwrap(session) {
			Ok(session) => session.commit().await,
			Err(_) => Err(DomainError::unavailable(
				"la transacción sigue en uso: no se guardó nada",
			)),
		}
	}
}

// ---- Claves ----------------------------------------------------------------

struct PgKeys {
	session: Arc<Session>,
}

impl PgKeys {
	/// La clave de un algoritmo en un estado, con la fila bloqueada: quien
	/// lee dentro de una transacción lo hace para decidir y mutar.
	async fn find_locked(
		&self,
		algorithm: Algorithm,
		status: KeyStatus,
	) -> Result<Option<Key>, DomainError> {
		let found = self.session.track(
			key::Entity::find()
				.filter(key::Column::Alg.eq(algorithm.as_str()))
				.filter(key::Column::Status.eq(status.as_str()))
				.lock_exclusive()
				.one(self.session.txn())
				.await,
		)?;
		found.map(key_from_model).transpose()
	}
}

#[async_trait]
impl KeyRepository for PgKeys {
	/// `FOR UPDATE`: otra transacción que lea la misma clave para mutarla
	/// espera a que esta termine y ve el estado confirmado.
	async fn get(&self, kid: &Kid) -> Result<Option<Key>, DomainError> {
		let found = self.session.track(
			key::Entity::find_by_id(kid.as_str())
				.lock_exclusive()
				.one(self.session.txn())
				.await,
		)?;
		found.map(key_from_model).transpose()
	}

	async fn find_active(&self, algorithm: Algorithm) -> Result<Option<Key>, DomainError> {
		self.find_locked(algorithm, KeyStatus::Active).await
	}

	async fn find_next(&self, algorithm: Algorithm) -> Result<Option<Key>, DomainError> {
		self.find_locked(algorithm, KeyStatus::Next).await
	}

	/// `ON CONFLICT DO NOTHING` sin objetivo: cubre la clave primaria (`kid`)
	/// y los índices únicos parciales (una activa y a lo sumo una siguiente
	/// por algoritmo). Una violación de unicidad abortaría la transacción
	/// entera; el `Conflict` es un resultado esperado (otra instancia ganó la
	/// carrera, NFR-007). Con una inserción concurrente conflictiva, la
	/// segunda espera a que la primera confirme y entonces no inserta.
	async fn insert(&mut self, key: &Key) -> Result<(), DomainError> {
		let row = key_to_active(key)?;
		let inserted = self.session.track(
			key::Entity::insert(row)
				.on_conflict(OnConflict::new().do_nothing().to_owned())
				.exec_without_returning(self.session.txn())
				.await,
		)?;
		if inserted == 0 {
			return Err(DomainError::conflict(
				"el kid ya existe o ya hay una clave activa o siguiente de ese algoritmo",
			));
		}
		Ok(())
	}

	async fn save(&mut self, key: &Key) -> Result<(), DomainError> {
		let mut row = key_to_active(key)?;
		let kid = key.kid().as_str().to_owned();
		row.kid = NotSet;
		let result = key::Entity::update_many()
			.set(row)
			.filter(key::Column::Kid.eq(kid))
			.exec(self.session.txn())
			.await;
		// Un cambio que rompe la unicidad de la activa o la siguiente es un
		// conflicto esperado; PostgreSQL deja la transacción abortada, así que
		// la sesión ya no puede confirmar.
		if let Err(error) = &result
			&& sqlstate_of(error).as_deref() == Some(UNIQUE_VIOLATION)
		{
			self.session.mark_failed();
			return Err(DomainError::conflict(
				"ya hay una clave activa o siguiente de ese algoritmo",
			));
		}
		let updated = self.session.track(result)?;
		if updated.rows_affected == 0 {
			return Err(DomainError::not_found("la clave no existe"));
		}
		Ok(())
	}
}

// ---- Auditoría ------------------------------------------------------------

struct PgAudit {
	session: Arc<Session>,
}

#[async_trait]
impl AuditLog for PgAudit {
	/// Solo `INSERT`, en la misma transacción que el cambio: la tabla
	/// rechaza además `UPDATE`, `DELETE` y `TRUNCATE` con un trigger (BR-010).
	async fn append(&mut self, event: AuditEvent) -> Result<(), DomainError> {
		let row = audit_to_active(&event)?;
		self.session.track(
			audit_event::Entity::insert(row)
				.exec_without_returning(self.session.txn())
				.await,
		)?;
		Ok(())
	}
}
