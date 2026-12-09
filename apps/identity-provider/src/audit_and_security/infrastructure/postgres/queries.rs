//! `CentralEventQueries` y `AlertQueries` sobre PostgreSQL (SeaORM).

use async_trait::async_trait;
use sea_orm::sea_query::Expr;
use sea_orm::{
	ColumnTrait, Condition, ConnectionTrait, DatabaseConnection, DbBackend, EntityTrait,
	FromQueryResult, QueryFilter, QueryOrder, QuerySelect, Statement,
};

use super::codec::{
	alert_from_model, delivery_from_model, event_from_model, ip_block_from_model, to_datetime,
};
use super::entity::{alert, central_event, ip_block, webhook_delivery};
use super::error::storage_error;
use super::pool::PgPool;
use crate::audit_and_security::application::ports::{
	AlertFilter, AlertPage, AlertQueries, BlockStateFilter, CentralEventQueries, EventFilter,
	EventPage, IpBlockFilter, IpBlockPage, IpBlockQueries, PAGE_SIZE, WebhookDeliveryStore,
};
use crate::audit_and_security::domain::{
	AlertId, AlertSubject, ClientIp, IpBlock, WEBHOOK_LEASE_SECS, WebhookDelivery,
};
use crate::shared_kernel::{DomainError, Timestamp};

/// Consultas de lectura.
///
/// Lee el estado confirmado con sentencias sueltas (sin transacción abierta
/// y sin `FOR UPDATE`, ADR-002), así que nunca bloquea a quienes escriben.
#[derive(Clone)]
pub struct PostgresCentralEventQueries {
	pool: PgPool,
}

impl PostgresCentralEventQueries {
	pub fn new(pool: PgPool) -> Self {
		Self { pool }
	}

	fn db(&self) -> &DatabaseConnection {
		self.pool.db()
	}
}

fn condition_of(filter: &EventFilter) -> Result<Condition, DomainError> {
	let mut condition = Condition::all();
	if let Some(origin) = filter.origin {
		condition = condition.add(central_event::Column::SourceContext.eq(origin.as_str()));
	}
	if let Some(sub) = &filter.subject {
		condition = condition.add(central_event::Column::Sub.eq(sub.as_str()));
	}
	if let Some(client_id) = &filter.client_id {
		condition = condition.add(central_event::Column::ClientId.eq(client_id.as_str()));
	}
	if let Some(event_type) = &filter.event_type {
		condition = condition.add(central_event::Column::EventType.eq(event_type.as_str()));
	}
	if let Some(from) = filter.from {
		condition = condition.add(central_event::Column::OccurredAt.gte(to_datetime(from)?));
	}
	if let Some(to) = filter.to {
		condition = condition.add(central_event::Column::OccurredAt.lte(to_datetime(to)?));
	}
	Ok(condition)
}

#[async_trait]
impl CentralEventQueries for PostgresCentralEventQueries {
	async fn search(&self, filter: &EventFilter, page: u32) -> Result<EventPage, DomainError> {
		let offset = u64::from(page.max(1) - 1) * PAGE_SIZE as u64;
		// Una fila de más indica si hay página siguiente.
		let rows = central_event::Entity::find()
			.filter(condition_of(filter)?)
			.order_by_desc(central_event::Column::OccurredAt)
			.order_by_desc(central_event::Column::Id)
			.offset(offset)
			.limit(PAGE_SIZE as u64 + 1)
			.all(self.db())
			.await
			.map_err(|error| storage_error(&error))?;
		let mut events = rows
			.into_iter()
			.map(event_from_model)
			.collect::<Result<Vec<_>, _>>()?;
		let has_more = events.len() > PAGE_SIZE;
		events.truncate(PAGE_SIZE);
		Ok(EventPage { events, has_more })
	}
}

/// Consultas de lectura de alertas (mismo criterio que
/// [`PostgresCentralEventQueries`]: sentencias sueltas, sin bloqueos).
#[derive(Clone)]
pub struct PostgresAlertQueries {
	pool: PgPool,
}

impl PostgresAlertQueries {
	pub fn new(pool: PgPool) -> Self {
		Self { pool }
	}
}

fn subject_condition(condition: Condition, subject: &AlertSubject) -> Condition {
	condition
		.add(alert::Column::SubjectKind.eq(subject.kind_name()))
		.add(alert::Column::SubjectValue.eq(subject.value()))
}

fn alert_condition(filter: &AlertFilter) -> Result<Condition, DomainError> {
	let mut condition = Condition::all();
	if let Some(detection) = filter.detection {
		condition = condition.add(alert::Column::DetectionType.eq(detection.as_str()));
	}
	if let Some(ip) = filter.ip {
		condition = subject_condition(condition, &AlertSubject::Ip(ip));
	}
	if let Some(sub) = &filter.subject {
		condition = subject_condition(condition, &AlertSubject::Account(sub.clone()));
	}
	if let Some(client_id) = &filter.client_id {
		condition = subject_condition(condition, &AlertSubject::Client(client_id.clone()));
	}
	if let Some(from) = filter.from {
		condition = condition.add(alert::Column::RaisedAt.gte(to_datetime(from)?));
	}
	if let Some(to) = filter.to {
		condition = condition.add(alert::Column::RaisedAt.lte(to_datetime(to)?));
	}
	Ok(condition)
}

#[async_trait]
impl AlertQueries for PostgresAlertQueries {
	async fn search(&self, filter: &AlertFilter, page: u32) -> Result<AlertPage, DomainError> {
		let offset = u64::from(page.max(1) - 1) * PAGE_SIZE as u64;
		let rows = alert::Entity::find()
			.filter(alert_condition(filter)?)
			.order_by_desc(alert::Column::RaisedAt)
			.order_by_desc(alert::Column::Id)
			.offset(offset)
			.limit(PAGE_SIZE as u64 + 1)
			.all(self.pool.db())
			.await
			.map_err(|error| storage_error(&error))?;
		let mut alerts = rows
			.into_iter()
			.map(alert_from_model)
			.collect::<Result<Vec<_>, _>>()?;
		let has_more = alerts.len() > PAGE_SIZE;
		alerts.truncate(PAGE_SIZE);
		Ok(AlertPage { alerts, has_more })
	}
}

/// Consultas de lectura de bloqueos de IP (mismo criterio que
/// [`PostgresCentralEventQueries`]: sentencias sueltas, sin bloqueos).
#[derive(Clone)]
pub struct PostgresIpBlockQueries {
	pool: PgPool,
}

impl PostgresIpBlockQueries {
	pub fn new(pool: PgPool) -> Self {
		Self { pool }
	}
}

/// Vigente en `now`: sin fin registrado y antes de la expiración.
fn active_condition(now: Timestamp) -> Result<Condition, DomainError> {
	Ok(Condition::all()
		.add(ip_block::Column::EndedAt.is_null())
		.add(ip_block::Column::ExpiresAt.gt(to_datetime(now)?)))
}

#[async_trait]
impl IpBlockQueries for PostgresIpBlockQueries {
	async fn search(
		&self,
		filter: &IpBlockFilter,
		page: u32,
		now: Timestamp,
	) -> Result<IpBlockPage, DomainError> {
		let mut condition = Condition::all();
		if let Some(ip) = filter.ip {
			condition = condition.add(ip_block::Column::Ip.eq(ip.to_string()));
		}
		match filter.state {
			Some(BlockStateFilter::Active) => condition = condition.add(active_condition(now)?),
			Some(BlockStateFilter::Historical) => {
				condition = condition.add(active_condition(now)?.not());
			}
			None => {}
		}
		let offset = u64::from(page.max(1) - 1) * PAGE_SIZE as u64;
		let rows = ip_block::Entity::find()
			.filter(condition)
			.order_by_desc(ip_block::Column::StartedAt)
			.order_by_desc(ip_block::Column::Id)
			.offset(offset)
			.limit(PAGE_SIZE as u64 + 1)
			.all(self.pool.db())
			.await
			.map_err(|error| storage_error(&error))?;
		let mut blocks = rows
			.into_iter()
			.map(ip_block_from_model)
			.collect::<Result<Vec<_>, _>>()?;
		let has_more = blocks.len() > PAGE_SIZE;
		blocks.truncate(PAGE_SIZE);
		Ok(IpBlockPage { blocks, has_more })
	}

	async fn active_for(
		&self,
		ip: &ClientIp,
		now: Timestamp,
	) -> Result<Option<IpBlock>, DomainError> {
		let row = ip_block::Entity::find()
			.filter(ip_block::Column::Ip.eq(ip.to_string()))
			.filter(active_condition(now)?)
			.order_by_desc(ip_block::Column::StartedAt)
			.one(self.pool.db())
			.await
			.map_err(|error| storage_error(&error))?;
		row.map(ip_block_from_model).transpose()
	}
}

/// Entregas al webhook: la cola de pendientes y su resultado.
#[derive(Clone)]
pub struct PostgresWebhookDeliveryStore {
	pool: PgPool,
}

impl PostgresWebhookDeliveryStore {
	pub fn new(pool: PgPool) -> Self {
		Self { pool }
	}
}

#[async_trait]
impl WebhookDeliveryStore for PostgresWebhookDeliveryStore {
	/// Una sola sentencia: elige las debidas con `FOR UPDATE SKIP LOCKED` y
	/// empuja su siguiente intento al fin del arrendamiento, así dos
	/// ejecutores (o dos instancias) no toman la misma entrega.
	async fn claim_due(
		&self,
		now: Timestamp,
		limit: u32,
	) -> Result<Vec<WebhookDelivery>, DomainError> {
		let statement = Statement::from_sql_and_values(
			DbBackend::Postgres,
			"UPDATE webhook_deliveries SET next_attempt_at = $2 \
			 WHERE id IN (\
				SELECT id FROM webhook_deliveries \
				WHERE delivered_at IS NULL AND next_attempt_at <= $1 \
				ORDER BY next_attempt_at, id LIMIT $3 FOR UPDATE SKIP LOCKED) \
			 RETURNING id, alert_id, body, created_at, failed_attempts, next_attempt_at, delivered_at",
			[
				to_datetime(now)?.into(),
				to_datetime(now.plus_secs(WEBHOOK_LEASE_SECS))?.into(),
				i64::from(limit).into(),
			],
		);
		let rows = self
			.pool
			.db()
			.query_all_raw(statement)
			.await
			.map_err(|error| storage_error(&error))?;
		let mut claimed = rows
			.into_iter()
			.map(|row| {
				webhook_delivery::Model::from_query_result(&row, "")
					.map_err(|error| storage_error(&error))
					.and_then(delivery_from_model)
			})
			.collect::<Result<Vec<_>, _>>()?;
		// `RETURNING` no garantiza orden: del más antiguo al más reciente.
		claimed.sort_by_key(|delivery| (delivery.created_at(), delivery.next_attempt_at()));
		Ok(claimed)
	}

	async fn save_outcome(&self, delivery: &WebhookDelivery) -> Result<(), DomainError> {
		let updated = webhook_delivery::Entity::update_many()
			.col_expr(
				webhook_delivery::Column::FailedAttempts,
				Expr::value(i32::try_from(delivery.failed_attempts()).unwrap_or(i32::MAX)),
			)
			.col_expr(
				webhook_delivery::Column::NextAttemptAt,
				Expr::value(to_datetime(delivery.next_attempt_at())?),
			)
			.col_expr(
				webhook_delivery::Column::DeliveredAt,
				Expr::value(delivery.delivered_at().map(to_datetime).transpose()?),
			)
			.filter(webhook_delivery::Column::AlertId.eq(delivery.alert_id().as_str()))
			.exec(self.pool.db())
			.await
			.map_err(|error| storage_error(&error))?;
		if updated.rows_affected == 0 {
			return Err(DomainError::unavailable("entrega desconocida"));
		}
		Ok(())
	}

	async fn find(&self, alert_id: &AlertId) -> Result<Option<WebhookDelivery>, DomainError> {
		let row = webhook_delivery::Entity::find()
			.filter(webhook_delivery::Column::AlertId.eq(alert_id.as_str()))
			.one(self.pool.db())
			.await
			.map_err(|error| storage_error(&error))?;
		row.map(delivery_from_model).transpose()
	}
}
