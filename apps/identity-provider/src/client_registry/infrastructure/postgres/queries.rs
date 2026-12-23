//! `ClientQueries` sobre PostgreSQL (SeaORM).

use async_trait::async_trait;
use sea_orm::sea_query::extension::postgres::PgBinOper;
use sea_orm::sea_query::{Expr, ExprTrait};
use sea_orm::{
	DatabaseConnection, EntityTrait, FromQueryResult, Order, QueryOrder, QuerySelect,
	prelude::DateTimeUtc,
};

use super::codec::{CLIENT_NAME_KEY, client_from_model, to_timestamp};
use super::entity::{audit_event, client};
use super::error::{corrupt_data, storage_error};
use super::pool::PgPool;
use crate::client_registry::application::queries::{
	AuditEventView, ClientDetail, ClientQueries, ClientSummary,
};
use crate::client_registry::domain::{ClientId, ClientStatus, RegistrationOrigin, TrustLevel};
use crate::shared_kernel::DomainError;

/// Consultas de la API de administración.
///
/// Lee el estado confirmado con sentencias sueltas (sin transacción abierta
/// y sin `FOR UPDATE`), así que nunca bloquea a quienes escriben. Devuelve
/// DTOs y jamás hashes ni secretos (NFR-002).
#[derive(Clone)]
pub struct PostgresClientQueries {
	pool: PgPool,
}

impl PostgresClientQueries {
	pub fn new(pool: PgPool) -> Self {
		Self { pool }
	}

	fn db(&self) -> &DatabaseConnection {
		self.pool.db()
	}
}

/// Columnas del listado: no se leen hashes ni se rehidrata el agregado.
#[derive(FromQueryResult)]
struct SummaryRow {
	client_id: String,
	client_name: Option<String>,
	status: String,
	trust_level: String,
	registration_origin: String,
	issued_at: DateTimeUtc,
}

#[async_trait]
impl ClientQueries for PostgresClientQueries {
	async fn list_clients(&self) -> Result<Vec<ClientSummary>, DomainError> {
		// `COLLATE "C"` replica el orden por bytes del adaptador en memoria; va
		// como fragmento SQL (ADR-005) porque SeaORM no expresa `COLLATE`.
		let rows = client::Entity::find()
			.select_only()
			.column(client::Column::ClientId)
			.column_as(
				Expr::col(client::Column::Metadata).binary(
					PgBinOper::CastJsonField,
					Expr::Constant(CLIENT_NAME_KEY.into()),
				),
				"client_name",
			)
			.column(client::Column::Status)
			.column(client::Column::TrustLevel)
			.column(client::Column::RegistrationOrigin)
			.column(client::Column::IssuedAt)
			.order_by(client::Column::IssuedAt, Order::Asc)
			.order_by(Expr::cust("client_id COLLATE \"C\""), Order::Asc)
			.into_model::<SummaryRow>()
			.all(self.db())
			.await
			.map_err(|error| storage_error(&error))?;
		rows.into_iter()
			.map(|row| {
				Ok(ClientSummary {
					client_id: ClientId::parse(&row.client_id).map_err(|_| corrupt_data())?,
					client_name: row.client_name,
					status: ClientStatus::parse(&row.status).map_err(|_| corrupt_data())?,
					trust_level: TrustLevel::parse(&row.trust_level).map_err(|_| corrupt_data())?,
					origin: RegistrationOrigin::parse(&row.registration_origin)
						.map_err(|_| corrupt_data())?,
					registered_at: to_timestamp(row.issued_at),
				})
			})
			.collect()
	}

	async fn get_client(&self, id: &ClientId) -> Result<Option<ClientDetail>, DomainError> {
		let model = client::Entity::find_by_id(id.as_str())
			.one(self.db())
			.await
			.map_err(|error| storage_error(&error))?;
		model
			.map(|model| client_from_model(model).map(|client| ClientDetail::from_client(&client)))
			.transpose()
	}

	async fn list_audit_events(&self) -> Result<Vec<AuditEventView>, DomainError> {
		// A igual instante, el orden de inserción (D-17).
		let rows = audit_event::Entity::find()
			.order_by_asc(audit_event::Column::OccurredAt)
			.order_by_asc(audit_event::Column::Id)
			.all(self.db())
			.await
			.map_err(|error| storage_error(&error))?;
		Ok(rows
			.into_iter()
			.map(|row| AuditEventView {
				event_type: row.event_type,
				occurred_at: to_timestamp(row.occurred_at),
				actor_kind: row.actor_kind,
				actor_client_id: row.actor_client_id,
				subject_kind: row.subject_kind,
				subject_id: row.subject_id,
			})
			.collect())
	}
}
