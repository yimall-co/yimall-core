//! `CentralEventQueries` y `AlertQueries` sobre PostgreSQL (SeaORM).

use async_trait::async_trait;
use sea_orm::sea_query::{Expr, LockBehavior, LockType, Query, SelectStatement};
use sea_orm::{
	ActiveValue, ColumnTrait, Condition, DatabaseConnection, EntityTrait, QueryFilter, QueryOrder,
	QuerySelect, QueryTrait,
};

use super::codec::{
	alert_from_model, audit_from_model, audit_to_active, delivery_from_model, event_from_model,
	ip_block_from_model, pending_set_from_model, pending_set_to_active, stream_from_model,
	to_datetime,
};
use super::entity::{
	alert, audit_event, central_event, ip_block, pending_set, stream, webhook_delivery,
};
use super::error::{corrupt_data, storage_error};
use super::pool::PgPool;
use crate::audit_and_security::application::ports::{
	AlertFilter, AlertPage, AlertQueries, AuditEventFilter, AuditEventLog, AuditEventPage,
	AuditEventQueries, BlockStateFilter, CentralEventQueries, EventFilter, EventPage,
	IpBlockFilter, IpBlockPage, IpBlockQueries, PAGE_SIZE, PendingSetStore, StreamQueries,
	WebhookDeliveryStore,
};
use crate::audit_and_security::domain::{
	AlertId, AlertSubject, AuditEvent, ClientId, ClientIp, DeliveryMethod, IpBlock, Jti,
	PendingSet, SET_DELIVERY_LEASE_SECS, SET_SIGN_LEASE_SECS, SetState, Stream, StreamStatus,
	WEBHOOK_LEASE_SECS, WebhookDelivery,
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

	async fn open_expired(&self, now: Timestamp, limit: u32) -> Result<Vec<ClientIp>, DomainError> {
		let rows = ip_block::Entity::find()
			.filter(ip_block::Column::EndedAt.is_null())
			.filter(ip_block::Column::ExpiresAt.lte(to_datetime(now)?))
			.order_by_asc(ip_block::Column::ExpiresAt)
			.order_by_asc(ip_block::Column::Id)
			.limit(u64::from(limit))
			.all(self.pool.db())
			.await
			.map_err(|error| storage_error(&error))?;
		rows.into_iter()
			.map(|row| ClientIp::parse(&row.ip).map_err(|_| corrupt_data()))
			.collect()
	}
}

/// Auditoría propia: registro suelto y consulta. Sentencias sueltas, sin
/// transacción abierta ni bloqueos; la tabla solo admite inserciones.
#[derive(Clone)]
pub struct PostgresAuditEvents {
	pool: PgPool,
}

impl PostgresAuditEvents {
	pub fn new(pool: PgPool) -> Self {
		Self { pool }
	}
}

fn audit_condition(filter: &AuditEventFilter) -> Result<Condition, DomainError> {
	let mut condition = Condition::all();
	if let Some(kind) = filter.kind {
		condition = condition.add(audit_event::Column::EventType.eq(kind.as_str()));
	}
	if let Some(client_id) = &filter.client_id {
		condition = condition.add(audit_event::Column::ClientId.eq(client_id.as_str()));
	}
	if let Some(ip) = filter.ip {
		condition = condition.add(audit_event::Column::Ip.eq(ip.to_string()));
	}
	if let Some(from) = filter.from {
		condition = condition.add(audit_event::Column::OccurredAt.gte(to_datetime(from)?));
	}
	if let Some(to) = filter.to {
		condition = condition.add(audit_event::Column::OccurredAt.lte(to_datetime(to)?));
	}
	Ok(condition)
}

#[async_trait]
impl AuditEventQueries for PostgresAuditEvents {
	async fn search(
		&self,
		filter: &AuditEventFilter,
		page: u32,
	) -> Result<AuditEventPage, DomainError> {
		let offset = u64::from(page.max(1) - 1) * PAGE_SIZE as u64;
		let rows = audit_event::Entity::find()
			.filter(audit_condition(filter)?)
			.order_by_desc(audit_event::Column::OccurredAt)
			.order_by_desc(audit_event::Column::Id)
			.offset(offset)
			.limit(PAGE_SIZE as u64 + 1)
			.all(self.pool.db())
			.await
			.map_err(|error| storage_error(&error))?;
		let mut events = rows
			.into_iter()
			.map(audit_from_model)
			.collect::<Result<Vec<_>, _>>()?;
		let has_more = events.len() > PAGE_SIZE;
		events.truncate(PAGE_SIZE);
		Ok(AuditEventPage { events, has_more })
	}
}

#[async_trait]
impl AuditEventLog for PostgresAuditEvents {
	async fn append(&self, event: &AuditEvent) -> Result<(), DomainError> {
		audit_event::Entity::insert(audit_to_active(event)?)
			.exec_without_returning(self.pool.db())
			.await
			.map_err(|error| storage_error(&error))?;
		Ok(())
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
		let due = webhook_delivery::Entity::find()
			.select_only()
			.column(webhook_delivery::Column::Id)
			.filter(webhook_delivery::Column::DeliveredAt.is_null())
			.filter(webhook_delivery::Column::NextAttemptAt.lte(to_datetime(now)?))
			.order_by_asc(webhook_delivery::Column::NextAttemptAt)
			.order_by_asc(webhook_delivery::Column::Id)
			.limit(u64::from(limit))
			.lock_with_behavior(LockType::Update, LockBehavior::SkipLocked)
			.into_query();
		let rows = webhook_delivery::Entity::update_many()
			.col_expr(
				webhook_delivery::Column::NextAttemptAt,
				Expr::value(to_datetime(now.plus_secs(WEBHOOK_LEASE_SECS))?),
			)
			.filter(webhook_delivery::Column::Id.in_subquery(due))
			.exec_with_returning(self.pool.db())
			.await
			.map_err(|error| storage_error(&error))?;
		let mut claimed = rows
			.into_iter()
			.map(delivery_from_model)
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

/// Lectura del stream de un cliente: sentencia suelta, sin `FOR UPDATE`.
#[derive(Clone)]
pub struct PostgresStreamQueries {
	pool: PgPool,
}

impl PostgresStreamQueries {
	pub fn new(pool: PgPool) -> Self {
		Self { pool }
	}
}

#[async_trait]
impl StreamQueries for PostgresStreamQueries {
	async fn find(&self, client_id: &ClientId) -> Result<Option<Stream>, DomainError> {
		let row = stream::Entity::find()
			.filter(stream::Column::ClientId.eq(client_id.as_str()))
			.one(self.pool.db())
			.await
			.map_err(|e| storage_error(&e))?;
		row.map(stream_from_model).transpose()
	}
}

/// `state = 'pending'` con el literal en la sentencia (índices parciales).
fn pending_state() -> Expr {
	use sea_orm::sea_query::ExprTrait;

	Expr::col((pending_set::Entity, pending_set::Column::State))
		.eq(Expr::Constant(SetState::Pending.as_str().into()))
}

/// Subconsulta correlacionada: el stream del cliente del SET con ese método.
fn stream_of_set(method: DeliveryMethod) -> SelectStatement {
	use sea_orm::sea_query::ExprTrait;

	Query::select()
		.expr(Expr::val(1))
		.from(stream::Entity)
		.and_where(
			Expr::col((stream::Entity, stream::Column::ClientId))
				.equals((pending_set::Entity, pending_set::Column::ClientId)),
		)
		.and_where(
			Expr::col((stream::Entity, stream::Column::DeliveryMethod))
				.eq(Expr::Constant(method.as_str().into())),
		)
		.to_owned()
}

/// SETs pendientes fuera de la transacción de la ingesta (firma con
/// reintentos y entrega, T-06).
#[derive(Clone)]
pub struct PostgresPendingSetStore {
	pool: PgPool,
}

impl PostgresPendingSetStore {
	pub fn new(pool: PgPool) -> Self {
		Self { pool }
	}
}

#[async_trait]
impl PendingSetStore for PostgresPendingSetStore {
	/// `UPDATE … WHERE id IN (SELECT … FOR UPDATE SKIP LOCKED) RETURNING`:
	/// dos ejecutores no toman el mismo SET; el arrendamiento empuja su
	/// siguiente intento de firma.
	async fn claim_unsigned_due(
		&self,
		now: Timestamp,
		limit: u32,
	) -> Result<Vec<PendingSet>, DomainError> {
		// Los literales van como constantes para que el planificador pueda usar
		// el índice parcial.
		let due = pending_set::Entity::find()
			.select_only()
			.column(pending_set::Column::Id)
			.filter(pending_state())
			.filter(pending_set::Column::Jws.is_null())
			.filter(pending_set::Column::NextSignAttemptAt.lte(to_datetime(now)?))
			.order_by_asc(pending_set::Column::NextSignAttemptAt)
			.order_by_asc(pending_set::Column::Id)
			.limit(u64::from(limit))
			.lock_with_behavior(LockType::Update, LockBehavior::SkipLocked)
			.into_query();
		let rows = pending_set::Entity::update_many()
			.col_expr(
				pending_set::Column::NextSignAttemptAt,
				Expr::value(to_datetime(now.plus_secs(SET_SIGN_LEASE_SECS))?),
			)
			.filter(pending_set::Column::Id.in_subquery(due))
			.exec_with_returning(self.pool.db())
			.await
			.map_err(|error| storage_error(&error))?;
		let mut claimed = rows
			.into_iter()
			.map(pending_set_from_model)
			.collect::<Result<Vec<_>, _>>()?;
		// `RETURNING` no garantiza orden: del más antiguo al más reciente.
		claimed.sort_by_key(|set| (set.generated_at(), set.next_sign_attempt_at()));
		Ok(claimed)
	}

	/// Actualiza lo mutable; la identidad (`jti`, `client_id`, claims y
	/// `generated_at`) no cambia.
	async fn save(&self, set: &PendingSet) -> Result<(), DomainError> {
		let row = pending_set_to_active(set)?;
		let (
			ActiveValue::Set(jws),
			ActiveValue::Set(state),
			ActiveValue::Set(attempts),
			ActiveValue::Set(next),
			ActiveValue::Set(delivery_attempts),
			ActiveValue::Set(next_delivery),
			ActiveValue::Set(resolved),
			ActiveValue::Set(reason),
		) = (
			row.jws,
			row.state,
			row.sign_attempts,
			row.next_sign_attempt_at,
			row.delivery_attempts,
			row.next_delivery_attempt_at,
			row.resolved_at,
			row.discard_reason,
		)
		else {
			return Err(DomainError::unavailable("SET sin valores"));
		};
		let result = pending_set::Entity::update_many()
			.col_expr(pending_set::Column::Jws, Expr::value(jws))
			.col_expr(pending_set::Column::State, Expr::value(state))
			.col_expr(pending_set::Column::SignAttempts, Expr::value(attempts))
			.col_expr(pending_set::Column::NextSignAttemptAt, Expr::value(next))
			.col_expr(
				pending_set::Column::DeliveryAttempts,
				Expr::value(delivery_attempts),
			)
			.col_expr(
				pending_set::Column::NextDeliveryAttemptAt,
				Expr::value(next_delivery),
			)
			.col_expr(pending_set::Column::ResolvedAt, Expr::value(resolved))
			.col_expr(pending_set::Column::DiscardReason, Expr::value(reason))
			.filter(pending_set::Column::Jti.eq(set.jti().as_str()))
			.exec(self.pool.db())
			.await
			.map_err(|error| storage_error(&error))?;
		if result.rows_affected == 0 {
			return Err(DomainError::unavailable("SET desconocido"));
		}
		Ok(())
	}

	async fn find(&self, jti: &Jti) -> Result<Option<PendingSet>, DomainError> {
		let row = pending_set::Entity::find()
			.filter(pending_set::Column::Jti.eq(jti.as_str()))
			.one(self.pool.db())
			.await
			.map_err(|error| storage_error(&error))?;
		row.map(pending_set_from_model).transpose()
	}

	async fn deliverable_for_client(
		&self,
		client_id: &ClientId,
		limit: u32,
	) -> Result<Vec<PendingSet>, DomainError> {
		let rows = pending_set::Entity::find()
			.filter(pending_set::Column::ClientId.eq(client_id.as_str()))
			.filter(pending_set::Column::State.eq(SetState::Pending.as_str()))
			.filter(pending_set::Column::Jws.is_not_null())
			.order_by_asc(pending_set::Column::GeneratedAt)
			.order_by_asc(pending_set::Column::Id)
			.limit(u64::from(limit))
			.all(self.pool.db())
			.await
			.map_err(|error| storage_error(&error))?;
		rows.into_iter().map(pending_set_from_model).collect()
	}

	/// `UPDATE … WHERE id IN (SELECT … FOR UPDATE SKIP LOCKED) RETURNING`:
	/// solo SETs firmados y pendientes de un stream push `enabled`; el
	/// arrendamiento empuja su siguiente intento de entrega.
	async fn claim_push_due(
		&self,
		now: Timestamp,
		limit: u32,
	) -> Result<Vec<PendingSet>, DomainError> {
		// `ExprTrait` importado en el módulo vuelve ambiguo `u32::max`.
		use sea_orm::sea_query::ExprTrait;

		let mut enabled_push = stream_of_set(DeliveryMethod::Push);
		enabled_push.and_where(
			Expr::col((stream::Entity, stream::Column::Status))
				.eq(Expr::Constant(StreamStatus::Enabled.as_str().into())),
		);
		let due = pending_set::Entity::find()
			.select_only()
			.column(pending_set::Column::Id)
			.filter(pending_state())
			.filter(pending_set::Column::Jws.is_not_null())
			.filter(
				Condition::any()
					.add(pending_set::Column::NextDeliveryAttemptAt.is_null())
					.add(pending_set::Column::NextDeliveryAttemptAt.lte(to_datetime(now)?)),
			)
			.filter(Expr::exists(enabled_push))
			.order_by_asc(pending_set::Column::GeneratedAt)
			.order_by_asc(pending_set::Column::Id)
			.limit(u64::from(limit))
			// El bloqueo no alcanza la subconsulta `EXISTS`: solo los SETs.
			.lock_with_behavior(LockType::Update, LockBehavior::SkipLocked)
			.into_query();
		let rows = pending_set::Entity::update_many()
			.col_expr(
				pending_set::Column::NextDeliveryAttemptAt,
				Expr::value(to_datetime(now.plus_secs(SET_DELIVERY_LEASE_SECS))?),
			)
			.filter(pending_set::Column::Id.in_subquery(due))
			.exec_with_returning(self.pool.db())
			.await
			.map_err(|error| storage_error(&error))?;
		let mut claimed = rows
			.into_iter()
			.map(pending_set_from_model)
			.collect::<Result<Vec<_>, _>>()?;
		// `RETURNING` no garantiza orden: del más antiguo al más reciente.
		claimed.sort_by_key(|set| set.generated_at());
		Ok(claimed)
	}

	async fn poll_expired(
		&self,
		generated_before: Timestamp,
		limit: u32,
	) -> Result<Vec<PendingSet>, DomainError> {
		let rows = pending_set::Entity::find()
			.filter(pending_state())
			.filter(pending_set::Column::Jws.is_not_null())
			.filter(pending_set::Column::GeneratedAt.lte(to_datetime(generated_before)?))
			.filter(Expr::exists(stream_of_set(DeliveryMethod::Poll).to_owned()))
			.order_by_asc(pending_set::Column::GeneratedAt)
			.order_by_asc(pending_set::Column::Id)
			.limit(u64::from(limit))
			.all(self.pool.db())
			.await
			.map_err(|error| storage_error(&error))?;
		rows.into_iter().map(pending_set_from_model).collect()
	}
}
