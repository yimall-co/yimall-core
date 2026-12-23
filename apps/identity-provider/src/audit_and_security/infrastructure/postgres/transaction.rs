//! `UnitOfWork` y repositorios transaccionales sobre PostgreSQL (SeaORM).

use std::sync::Arc;

use async_trait::async_trait;
use sea_orm::sea_query::extension::postgres::PgBinOper;
use sea_orm::sea_query::{Asterisk, Expr, ExprTrait, OnConflict};
use sea_orm::{
	ActiveValue::Set, ColumnTrait, Condition, ConnectionTrait, DbBackend, EntityTrait, QueryFilter,
	QueryOrder, QuerySelect, Statement,
};

use super::codec::{
	alert_to_active, audit_to_active, delivery_to_active, event_from_model, event_to_active,
	ip_block_from_model, ip_block_to_active, pending_set_to_active, stream_from_model,
	stream_to_active, to_datetime, to_timestamp,
};
use super::entity::{
	account_client, alert, audit_event, central_event, ip_block, pending_set, processed_event,
	stream, webhook_delivery,
};
use super::pool::PgPool;
use super::session::Session;
use crate::audit_and_security::application::ports::{
	CorrelatedEventReader, DetectionWindowReader, EventSelector, ProcessedEvents, Transaction,
	UnitOfWork, WindowCount,
};
use crate::audit_and_security::domain::{
	AccountClientRepository, Alert, AlertRepository, AlertSubject, AuditEvent,
	AuditEventRepository, CentralEvent, CentralEventRepository, ClientId, ClientIp, DetectionType,
	DetectionWindow, EventType, IpBlock, IpBlockRepository, OriginContext, PendingSet,
	PendingSetRepository, SetState, Stream, StreamRepository, Subject, WebhookDelivery,
	WebhookDeliveryRepository,
};
use crate::outbox::EventId;
use crate::shared_kernel::{DomainError, Timestamp};

/// Abre transacciones sobre un pool de conexiones PostgreSQL.
///
/// Las transacciones **no** se serializan entre sí: corren en paralelo y la
/// consistencia sale de los índices únicos (`source_event_id`; clave de
/// `processed_events`), que con `ON CONFLICT DO NOTHING` hacen que la segunda
/// inserción concurrente espere a la primera y no inserte nada (ADR-002).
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
			events: PgCentralEvents {
				session: Arc::clone(&session),
			},
			processed: PgProcessedEvents {
				session: Arc::clone(&session),
			},
			alerts: PgAlerts {
				session: Arc::clone(&session),
			},
			audit: PgAudit {
				session: Arc::clone(&session),
			},
			ip_blocks: PgIpBlocks {
				session: Arc::clone(&session),
			},
			deliveries: PgWebhookDeliveries {
				session: Arc::clone(&session),
			},
			streams: PgStreams {
				session: Arc::clone(&session),
			},
			pending_sets: PgPendingSets {
				session: Arc::clone(&session),
			},
			account_clients: PgAccountClients {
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
	events: PgCentralEvents,
	processed: PgProcessedEvents,
	alerts: PgAlerts,
	audit: PgAudit,
	ip_blocks: PgIpBlocks,
	deliveries: PgWebhookDeliveries,
	streams: PgStreams,
	pending_sets: PgPendingSets,
	account_clients: PgAccountClients,
	session: Arc<Session>,
}

#[async_trait]
impl Transaction for PostgresTransaction {
	fn central_events(&mut self) -> &mut dyn CentralEventRepository {
		&mut self.events
	}

	fn processed_events(&mut self) -> &mut dyn ProcessedEvents {
		&mut self.processed
	}

	fn alerts(&mut self) -> &mut dyn AlertRepository {
		&mut self.alerts
	}

	fn audit_events(&mut self) -> &mut dyn AuditEventRepository {
		&mut self.audit
	}

	fn ip_blocks(&mut self) -> &mut dyn IpBlockRepository {
		&mut self.ip_blocks
	}

	fn webhook_deliveries(&mut self) -> &mut dyn WebhookDeliveryRepository {
		&mut self.deliveries
	}

	fn streams(&mut self) -> &mut dyn StreamRepository {
		&mut self.streams
	}

	fn pending_sets(&mut self) -> &mut dyn PendingSetRepository {
		&mut self.pending_sets
	}

	fn account_clients(&mut self) -> &mut dyn AccountClientRepository {
		&mut self.account_clients
	}

	fn correlated_events(&mut self) -> &mut dyn CorrelatedEventReader {
		&mut self.events
	}

	fn detection_window(&mut self) -> &mut dyn DetectionWindowReader {
		&mut self.events
	}

	async fn commit(self: Box<Self>) -> Result<(), DomainError> {
		let Self {
			events,
			processed,
			alerts,
			audit,
			ip_blocks,
			deliveries,
			streams,
			pending_sets,
			account_clients,
			session,
		} = *self;
		// Los repositorios comparten la sesión: se sueltan para poder
		// consumirla al confirmar.
		drop((
			events,
			processed,
			alerts,
			audit,
			ip_blocks,
			deliveries,
			streams,
			pending_sets,
			account_clients,
		));
		match Arc::try_unwrap(session) {
			Ok(session) => session.commit().await,
			Err(_) => Err(DomainError::unavailable(
				"la transacción sigue en uso: no se guardó nada",
			)),
		}
	}
}

struct PgCentralEvents {
	session: Arc<Session>,
}

#[async_trait]
impl CentralEventRepository for PgCentralEvents {
	/// `ON CONFLICT (source_event_id) DO NOTHING`: un duplicado no es un
	/// error ni aborta la transacción (FR-002).
	async fn insert_if_absent(&mut self, event: &CentralEvent) -> Result<bool, DomainError> {
		let row = event_to_active(event)?;
		let inserted = self.session.track(
			central_event::Entity::insert(row)
				.on_conflict(
					OnConflict::column(central_event::Column::SourceEventId)
						.do_nothing()
						.to_owned(),
				)
				.exec_without_returning(self.session.txn())
				.await,
		)?;
		Ok(inserted > 0)
	}

	/// Único `DELETE` permitido por el trigger de la tabla: la retención.
	async fn purge_stored_at_or_before(&mut self, cutoff: Timestamp) -> Result<u64, DomainError> {
		let result = self.session.track(
			central_event::Entity::delete_many()
				.filter(central_event::Column::StoredAt.lte(to_datetime(cutoff)?))
				.exec(self.session.txn())
				.await,
		)?;
		Ok(result.rows_affected)
	}
}

/// Condición común de los fallos que cuentan: del `selector`, con `sub` e IP
/// conocidos (FR-010) y dentro de la ventana, extremos incluidos.
fn failures_condition(
	selector: &EventSelector,
	window: &DetectionWindow,
) -> Result<Condition, DomainError> {
	let types: Vec<&str> = selector.types.iter().map(|kind| kind.as_str()).collect();
	Ok(Condition::all()
		.add(central_event::Column::SourceContext.eq(selector.origin.as_str()))
		.add(central_event::Column::EventType.is_in(types))
		.add(central_event::Column::Sub.is_not_null())
		.add(central_event::Column::Ip.is_not_null())
		.add(central_event::Column::OccurredAt.gte(to_datetime(window.start())?))
		.add(central_event::Column::OccurredAt.lte(to_datetime(window.end())?)))
}

impl PgCentralEvents {
	/// Cuenta fallos y valores distintos de `distinct_column` bajo `condition`
	/// dentro de la transacción (ve lo recién insertado en ella).
	async fn count_window(
		&self,
		condition: Condition,
		distinct: central_event::Column,
	) -> Result<WindowCount, DomainError> {
		let row = self.session.track(
			central_event::Entity::find()
				.select_only()
				.column_as(Expr::col(Asterisk).count(), "failures")
				.column_as(Expr::col(distinct).count_distinct(), "distinct_count")
				.filter(condition)
				.into_tuple::<(i64, i64)>()
				.one(self.session.txn())
				.await,
		)?;
		let (failures, distinct) = row.unwrap_or((0, 0));
		Ok(WindowCount {
			failures: u64::try_from(failures).unwrap_or(0),
			distinct: u64::try_from(distinct).unwrap_or(0),
		})
	}
}

#[async_trait]
impl DetectionWindowReader for PgCentralEvents {
	async fn failures_from_ip(
		&mut self,
		selector: &EventSelector,
		ip: &ClientIp,
		window: &DetectionWindow,
	) -> Result<WindowCount, DomainError> {
		if selector.types.is_empty() {
			return Ok(WindowCount::default());
		}
		let condition =
			failures_condition(selector, window)?.add(central_event::Column::Ip.eq(ip.to_string()));
		self.count_window(condition, central_event::Column::Sub)
			.await
	}

	async fn failures_against_account(
		&mut self,
		selector: &EventSelector,
		sub: &Subject,
		window: &DetectionWindow,
	) -> Result<WindowCount, DomainError> {
		if selector.types.is_empty() {
			return Ok(WindowCount::default());
		}
		let condition =
			failures_condition(selector, window)?.add(central_event::Column::Sub.eq(sub.as_str()));
		self.count_window(condition, central_event::Column::Ip)
			.await
	}
}

struct PgAlerts {
	session: Arc<Session>,
}

#[async_trait]
impl AlertRepository for PgAlerts {
	/// Candado consultivo de transacción por (tipo, sujeto): una segunda
	/// ingesta que evalúe el mismo sujeto espera a que la primera confirme y
	/// entonces ve su alerta y sus eventos (READ COMMITTED), así que no se
	/// crean dos alertas dentro de la ventana.
	///
	/// SQL a mano (ADR-005): SeaORM no expresa los candados consultivos.
	async fn lock_latest_raised_at(
		&mut self,
		detection: DetectionType,
		subject: &AlertSubject,
	) -> Result<Option<Timestamp>, DomainError> {
		let key = format!(
			"alert:{}:{}:{}",
			detection.as_str(),
			subject.kind_name(),
			subject.value()
		);
		self.session.track(
			self.session
				.txn()
				.execute_raw(Statement::from_sql_and_values(
					DbBackend::Postgres,
					"SELECT pg_advisory_xact_lock(hashtextextended($1::text, 0))",
					[key.into()],
				))
				.await,
		)?;
		let latest = self.session.track(
			alert::Entity::find()
				.filter(alert::Column::DetectionType.eq(detection.as_str()))
				.filter(alert::Column::SubjectKind.eq(subject.kind_name()))
				.filter(alert::Column::SubjectValue.eq(subject.value()))
				.order_by_desc(alert::Column::RaisedAt)
				.one(self.session.txn())
				.await,
		)?;
		Ok(latest.map(|row| to_timestamp(row.raised_at)))
	}

	async fn insert(&mut self, alert: &Alert) -> Result<(), DomainError> {
		let row = alert_to_active(alert)?;
		self.session.track(
			alert::Entity::insert(row)
				.exec_without_returning(self.session.txn())
				.await,
		)?;
		Ok(())
	}
}

struct PgAudit {
	session: Arc<Session>,
}

#[async_trait]
impl AuditEventRepository for PgAudit {
	async fn append(&mut self, event: &AuditEvent) -> Result<(), DomainError> {
		let row = audit_to_active(event)?;
		self.session.track(
			audit_event::Entity::insert(row)
				.exec_without_returning(self.session.txn())
				.await,
		)?;
		Ok(())
	}
}

struct PgIpBlocks {
	session: Arc<Session>,
}

#[async_trait]
impl IpBlockRepository for PgIpBlocks {
	/// Candado consultivo de transacción por IP: quien bloquee, reinicie o
	/// desbloquee la misma IP espera a que la primera transacción termine y
	/// entonces ve su resultado (READ COMMITTED).
	///
	/// SQL a mano (ADR-005): SeaORM no expresa los candados consultivos.
	async fn lock_open(&mut self, ip: &ClientIp) -> Result<Option<IpBlock>, DomainError> {
		let key = format!("ip_block:{ip}");
		self.session.track(
			self.session
				.txn()
				.execute_raw(Statement::from_sql_and_values(
					DbBackend::Postgres,
					"SELECT pg_advisory_xact_lock(hashtextextended($1::text, 0))",
					[key.into()],
				))
				.await,
		)?;
		let open = self.session.track(
			ip_block::Entity::find()
				.filter(ip_block::Column::Ip.eq(ip.to_string()))
				.filter(ip_block::Column::EndedAt.is_null())
				.one(self.session.txn())
				.await,
		)?;
		open.map(ip_block_from_model).transpose()
	}

	/// Inserta o, si el bloqueo ya existe, actualiza solo lo que puede
	/// cambiar: la expiración (reinicio) y el fin.
	async fn save(&mut self, block: &IpBlock) -> Result<(), DomainError> {
		let row = ip_block_to_active(block)?;
		self.session.track(
			ip_block::Entity::insert(row)
				.on_conflict(
					OnConflict::column(ip_block::Column::BlockId)
						.update_columns([
							ip_block::Column::ExpiresAt,
							ip_block::Column::EndedAt,
							ip_block::Column::EndCause,
						])
						.to_owned(),
				)
				.exec_without_returning(self.session.txn())
				.await,
		)?;
		Ok(())
	}
}

struct PgWebhookDeliveries {
	session: Arc<Session>,
}

#[async_trait]
impl WebhookDeliveryRepository for PgWebhookDeliveries {
	async fn insert(&mut self, delivery: &WebhookDelivery) -> Result<(), DomainError> {
		let row = delivery_to_active(delivery)?;
		self.session.track(
			webhook_delivery::Entity::insert(row)
				.exec_without_returning(self.session.txn())
				.await,
		)?;
		Ok(())
	}
}

struct PgStreams {
	session: Arc<Session>,
}

#[async_trait]
impl StreamRepository for PgStreams {
	/// `ON CONFLICT (client_id) DO NOTHING`: el segundo stream del mismo
	/// cliente no es un error ni aborta la transacción (FR-039).
	async fn insert_if_absent(&mut self, new: &Stream) -> Result<bool, DomainError> {
		let row = stream_to_active(new)?;
		let inserted = self.session.track(
			stream::Entity::insert(row)
				.on_conflict(
					OnConflict::column(stream::Column::ClientId)
						.do_nothing()
						.to_owned(),
				)
				.exec_without_returning(self.session.txn())
				.await,
		)?;
		Ok(inserted > 0)
	}

	/// `SELECT … FOR UPDATE`: quien cambie, suspenda o elimine el mismo
	/// stream espera a esta transacción.
	async fn lock_by_client(
		&mut self,
		client_id: &ClientId,
	) -> Result<Option<Stream>, DomainError> {
		let row = self.session.track(
			stream::Entity::find()
				.filter(stream::Column::ClientId.eq(client_id.as_str()))
				.lock_exclusive()
				.one(self.session.txn())
				.await,
		)?;
		row.map(stream_from_model).transpose()
	}

	/// Actualiza todo lo mutable; la identidad (`client_id`) y `created_at`
	/// no cambian.
	async fn save(&mut self, saved: &Stream) -> Result<(), DomainError> {
		let row = stream_to_active(saved)?;
		let (Set(method), Set(endpoint), Set(events), Set(status), Set(admin), Set(from), Set(at)) = (
			row.delivery_method,
			row.endpoint_url,
			row.events_requested,
			row.status,
			row.disabled_by_admin,
			row.suspended_from,
			row.updated_at,
		) else {
			return Err(DomainError::unavailable("stream sin valores"));
		};
		let result = self.session.track(
			stream::Entity::update_many()
				.col_expr(stream::Column::DeliveryMethod, Expr::value(method))
				.col_expr(stream::Column::EndpointUrl, Expr::value(endpoint))
				.col_expr(stream::Column::EventsRequested, Expr::value(events))
				.col_expr(stream::Column::Status, Expr::value(status))
				.col_expr(stream::Column::DisabledByAdmin, Expr::value(admin))
				.col_expr(stream::Column::SuspendedFrom, Expr::value(from))
				.col_expr(stream::Column::UpdatedAt, Expr::value(at))
				.filter(stream::Column::ClientId.eq(saved.client_id().as_str()))
				.exec(self.session.txn())
				.await,
		)?;
		if result.rows_affected == 0 {
			return Err(DomainError::unavailable("stream desconocido"));
		}
		Ok(())
	}

	async fn delete(&mut self, client_id: &ClientId) -> Result<bool, DomainError> {
		let result = self.session.track(
			stream::Entity::delete_many()
				.filter(stream::Column::ClientId.eq(client_id.as_str()))
				.exec(self.session.txn())
				.await,
		)?;
		Ok(result.rows_affected > 0)
	}
}

#[async_trait]
impl CorrelatedEventReader for PgCentralEvents {
	/// Eventos del origen y los tipos dados cuya carga trae esa
	/// `correlation_id` (índice de expresión de la migración 9).
	async fn with_correlation(
		&mut self,
		origin: OriginContext,
		types: &[EventType],
		correlation_id: &str,
	) -> Result<Vec<CentralEvent>, DomainError> {
		if types.is_empty() {
			return Ok(Vec::new());
		}
		let names: Vec<&str> = types.iter().map(EventType::as_str).collect();
		let rows = self.session.track(
			central_event::Entity::find()
				.filter(central_event::Column::SourceContext.eq(origin.as_str()))
				.filter(central_event::Column::EventType.is_in(names))
				// La clave va como constante y no como parámetro para que el
				// planificador pueda usar el índice de expresión.
				.filter(
					Expr::col(central_event::Column::Payload)
						.binary(
							PgBinOper::CastJsonField,
							Expr::Constant("correlation_id".into()),
						)
						.eq(correlation_id),
				)
				.order_by_asc(central_event::Column::Id)
				.all(self.session.txn())
				.await,
		)?;
		rows.into_iter().map(event_from_model).collect()
	}
}

struct PgPendingSets {
	session: Arc<Session>,
}

#[async_trait]
impl PendingSetRepository for PgPendingSets {
	async fn insert(&mut self, set: &PendingSet) -> Result<(), DomainError> {
		let row = pending_set_to_active(set)?;
		self.session.track(
			pending_set::Entity::insert(row)
				.exec_without_returning(self.session.txn())
				.await,
		)?;
		Ok(())
	}

	/// Borra todos los SETs del cliente (el stream ya no existe) y cuenta
	/// los que estaban pendientes de entrega.
	async fn discard_for_client(&mut self, client_id: &ClientId) -> Result<u64, DomainError> {
		let pending = self.session.track(
			pending_set::Entity::find()
				.select_only()
				.column_as(Expr::col(Asterisk).count(), "pending")
				.filter(pending_set::Column::ClientId.eq(client_id.as_str()))
				.filter(pending_set::Column::State.eq(SetState::Pending.as_str()))
				.into_tuple::<i64>()
				.one(self.session.txn())
				.await,
		)?;
		self.session.track(
			pending_set::Entity::delete_many()
				.filter(pending_set::Column::ClientId.eq(client_id.as_str()))
				.exec(self.session.txn())
				.await,
		)?;
		Ok(u64::try_from(pending.unwrap_or(0)).unwrap_or(0))
	}
}

struct PgAccountClients {
	session: Arc<Session>,
}

#[async_trait]
impl AccountClientRepository for PgAccountClients {
	/// `ON CONFLICT DO NOTHING` sobre (`sub`, `client_id`): repetir no
	/// duplica.
	async fn remember(
		&mut self,
		sub: &Subject,
		clients: &[ClientId],
		at: Timestamp,
	) -> Result<(), DomainError> {
		for client in clients {
			let row = account_client::ActiveModel {
				id: sea_orm::ActiveValue::NotSet,
				sub: Set(sub.as_str().to_owned()),
				client_id: Set(client.as_str().to_owned()),
				stored_at: Set(to_datetime(at)?),
			};
			self.session.track(
				account_client::Entity::insert(row)
					.on_conflict(OnConflict::new().do_nothing().to_owned())
					.exec_without_returning(self.session.txn())
					.await,
			)?;
		}
		Ok(())
	}

	async fn recall(&mut self, sub: &Subject) -> Result<Vec<ClientId>, DomainError> {
		let rows = self.session.track(
			account_client::Entity::find()
				.filter(account_client::Column::Sub.eq(sub.as_str()))
				.order_by_asc(account_client::Column::Id)
				.all(self.session.txn())
				.await,
		)?;
		rows.into_iter()
			.map(|row| {
				ClientId::parse(&row.client_id)
					.map_err(|_| DomainError::unavailable("dato almacenado ilegible"))
			})
			.collect()
	}

	async fn forget(&mut self, sub: &Subject) -> Result<(), DomainError> {
		self.session.track(
			account_client::Entity::delete_many()
				.filter(account_client::Column::Sub.eq(sub.as_str()))
				.exec(self.session.txn())
				.await,
		)?;
		Ok(())
	}
}

struct PgProcessedEvents {
	session: Arc<Session>,
}

#[async_trait]
impl ProcessedEvents for PgProcessedEvents {
	async fn mark(
		&mut self,
		subscriber: &str,
		event_id: &EventId,
		at: Timestamp,
	) -> Result<bool, DomainError> {
		let row = processed_event::ActiveModel {
			subscriber: Set(subscriber.to_owned()),
			event_id: Set(event_id.as_str().to_owned()),
			processed_at: Set(to_datetime(at)?),
		};
		let inserted = self.session.track(
			processed_event::Entity::insert(row)
				.on_conflict(OnConflict::new().do_nothing().to_owned())
				.exec_without_returning(self.session.txn())
				.await,
		)?;
		Ok(inserted > 0)
	}
}
