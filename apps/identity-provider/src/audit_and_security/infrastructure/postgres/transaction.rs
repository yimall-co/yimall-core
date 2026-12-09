//! `UnitOfWork` y repositorios transaccionales sobre PostgreSQL (SeaORM).

use std::sync::Arc;

use async_trait::async_trait;
use sea_orm::sea_query::{Expr, OnConflict};
use sea_orm::{
	ActiveValue::Set, ColumnTrait, Condition, ConnectionTrait, DbBackend, EntityTrait, QueryFilter,
	QueryOrder, QuerySelect, Statement,
};

use super::codec::{
	alert_to_active, delivery_to_active, event_to_active, ip_block_from_model, ip_block_to_active,
	to_datetime, to_timestamp,
};
use super::entity::{alert, central_event, ip_block, processed_event, webhook_delivery};
use super::pool::PgPool;
use super::session::Session;
use crate::audit_and_security::application::ports::{
	DetectionWindowReader, EventSelector, ProcessedEvents, Transaction, UnitOfWork, WindowCount,
};
use crate::audit_and_security::domain::{
	Alert, AlertRepository, AlertSubject, CentralEvent, CentralEventRepository, ClientIp,
	DetectionType, DetectionWindow, IpBlock, IpBlockRepository, Subject, WebhookDelivery,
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
			ip_blocks: PgIpBlocks {
				session: Arc::clone(&session),
			},
			deliveries: PgWebhookDeliveries {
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
	ip_blocks: PgIpBlocks,
	deliveries: PgWebhookDeliveries,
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

	fn ip_blocks(&mut self) -> &mut dyn IpBlockRepository {
		&mut self.ip_blocks
	}

	fn webhook_deliveries(&mut self) -> &mut dyn WebhookDeliveryRepository {
		&mut self.deliveries
	}

	fn detection_window(&mut self) -> &mut dyn DetectionWindowReader {
		&mut self.events
	}

	async fn commit(self: Box<Self>) -> Result<(), DomainError> {
		let Self {
			events,
			processed,
			alerts,
			ip_blocks,
			deliveries,
			session,
		} = *self;
		// Los repositorios comparten la sesión: se sueltan para poder
		// consumirla al confirmar.
		drop((events, processed, alerts, ip_blocks, deliveries));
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
		distinct_expr: &'static str,
	) -> Result<WindowCount, DomainError> {
		let row = self.session.track(
			central_event::Entity::find()
				.select_only()
				.column_as(Expr::cust("count(*)"), "failures")
				.column_as(Expr::cust(distinct_expr), "distinct_count")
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
		self.count_window(condition, "count(DISTINCT sub)").await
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
		self.count_window(condition, "count(DISTINCT ip)").await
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

struct PgIpBlocks {
	session: Arc<Session>,
}

#[async_trait]
impl IpBlockRepository for PgIpBlocks {
	/// Candado consultivo de transacción por IP: quien bloquee, reinicie o
	/// desbloquee la misma IP espera a que la primera transacción termine y
	/// entonces ve su resultado (READ COMMITTED).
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
