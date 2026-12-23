//! `KeyQueries` sobre PostgreSQL (SeaORM).

use async_trait::async_trait;
use sea_orm::ColumnTrait;
use sea_orm::sea_query::Expr;
use sea_orm::{DatabaseConnection, EntityTrait, Order, QueryFilter, QueryOrder};

use super::codec::{audit_from_model, key_from_model};
use super::entity::{audit_event, key};
use super::error::storage_error;
use super::pool::PgPool;
use crate::key_management::application::ports::{KeyMaterialQueries, StoredKeyMaterial};
use crate::key_management::application::{KeyQueries, KeyView};
use crate::key_management::domain::{
	Algorithm, AuditEvent, EncryptedPrivateKey, Key, KeyStatus, Kid,
};
use crate::shared_kernel::DomainError;

/// Consultas de lectura.
///
/// Lee el estado confirmado con sentencias sueltas (sin transacción abierta
/// y sin `FOR UPDATE`, ADR-002), así que nunca bloquea a quienes escriben.
/// Devuelve vistas sin material privado (FR-032).
#[derive(Clone)]
pub struct PostgresKeyQueries {
	pool: PgPool,
}

impl PostgresKeyQueries {
	pub fn new(pool: PgPool) -> Self {
		Self { pool }
	}

	fn db(&self) -> &DatabaseConnection {
		self.pool.db()
	}
}

#[async_trait]
impl KeyQueries for PostgresKeyQueries {
	async fn list_keys(&self) -> Result<Vec<KeyView>, DomainError> {
		// `COLLATE "C"` replica el orden por bytes del adaptador en memoria; va
		// como fragmento SQL (ADR-005) porque SeaORM no expresa `COLLATE`.
		let rows = key::Entity::find()
			.order_by(key::Column::GeneratedAt, Order::Asc)
			.order_by(Expr::cust("kid COLLATE \"C\""), Order::Asc)
			.all(self.db())
			.await
			.map_err(|error| storage_error(&error))?;
		rows.into_iter()
			.map(|row| key_from_model(row).map(|key| KeyView::from_key(&key)))
			.collect()
	}

	async fn list_audit_events(&self) -> Result<Vec<AuditEvent>, DomainError> {
		// A igual instante, el orden de inserción.
		let rows = audit_event::Entity::find()
			.order_by_asc(audit_event::Column::OccurredAt)
			.order_by_asc(audit_event::Column::Id)
			.all(self.db())
			.await
			.map_err(|error| storage_error(&error))?;
		rows.into_iter().map(audit_from_model).collect()
	}

	async fn private_material_sample(
		&self,
	) -> Result<Option<(Kid, EncryptedPrivateKey)>, DomainError> {
		let row = key::Entity::find()
			.filter(key::Column::PrivateCiphertext.is_not_null())
			// Fragmento SQL (ADR-005): SeaORM no expresa `COLLATE`.
			.order_by(key::Column::GeneratedAt, Order::Asc)
			.order_by(Expr::cust("kid COLLATE \"C\""), Order::Asc)
			.one(self.db())
			.await
			.map_err(|error| storage_error(&error))?;
		let Some(row) = row else { return Ok(None) };
		let key = key_from_model(row)?;
		Ok(key
			.private_key()
			.map(|material| (key.kid().clone(), material.clone())))
	}
}

fn stored_material(key: &Key) -> Option<StoredKeyMaterial> {
	key.private_key().map(|encrypted| StoredKeyMaterial {
		kid: key.kid().clone(),
		algorithm: key.algorithm(),
		status: key.status(),
		encrypted: encrypted.clone(),
	})
}

/// Lecturas del material cifrado para firmar y descifrar: sentencias sueltas,
/// sin `FOR UPDATE` (ADR-002).
#[async_trait]
impl KeyMaterialQueries for PostgresKeyQueries {
	async fn active_material(
		&self,
		algorithm: Algorithm,
	) -> Result<Option<StoredKeyMaterial>, DomainError> {
		// El índice único parcial garantiza a lo sumo una activa por `alg`.
		let row = key::Entity::find()
			.filter(key::Column::Alg.eq(algorithm.as_str()))
			.filter(key::Column::Status.eq(KeyStatus::Active.as_str()))
			.one(self.db())
			.await
			.map_err(|error| storage_error(&error))?;
		let Some(row) = row else { return Ok(None) };
		Ok(stored_material(&key_from_model(row)?))
	}

	async fn material_by_kid(&self, kid: &Kid) -> Result<Option<StoredKeyMaterial>, DomainError> {
		let row = key::Entity::find_by_id(kid.as_str().to_owned())
			.one(self.db())
			.await
			.map_err(|error| storage_error(&error))?;
		let Some(row) = row else { return Ok(None) };
		Ok(stored_material(&key_from_model(row)?))
	}
}
