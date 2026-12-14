//! Auditoría local de cuentas sobre PostgreSQL: el escritor dentro de la
//! transacción del hecho, la consulta de lectura y la limpieza periódica.
//! SQL crudo parametrizado: ningún valor se interpola.

use std::sync::Arc;

use async_trait::async_trait;
use sea_orm::{ConnectionTrait, QueryResult, Value};

use super::error::storage_error;
use super::queries::PostgresAccountQueries;
use super::repositories::{corrupt, statement, ts};
use super::session::Session;
use crate::identity_and_accounts::application::ports::{
	AUDIT_PAGE_SIZE, AccountAuditQueries, AuditEventFilter, AuditEventPage, HousekeepingStore,
	PurgeReport,
};
use crate::identity_and_accounts::domain::{
	AccountAuditEvent, AccountAuditRepository, AccountId, AuditActor, AuditKind,
	RestoredAuditEvent, SourceIp, UserAgent,
};
use crate::shared_kernel::{DomainError, Timestamp};

pub(super) struct PgAudit {
	session: Arc<Session>,
}

impl PgAudit {
	pub(super) fn new(session: Arc<Session>) -> Self {
		Self { session }
	}
}

#[async_trait]
impl AccountAuditRepository for PgAudit {
	async fn append(&mut self, event: &AccountAuditEvent) -> Result<(), DomainError> {
		let s = &self.session;
		s.track(
			s.txn()
				.execute_raw(statement(
					"INSERT INTO audit_events (event_type, subject, actor_kind, actor_value, ip, \
					 user_agent, occurred_at, source_event_id) \
					 VALUES ($1, $2, $3, $4, $5, $6, to_timestamp($7::bigint), $8)",
					[
						event.kind().as_str().to_owned().into(),
						event.subject().map(|sub| sub.as_str().to_owned()).into(),
						event.actor().kind_name().to_owned().into(),
						event.actor().value().map(str::to_owned).into(),
						event.ip().map(|ip| ip.to_string()).into(),
						event.user_agent().map(|ua| ua.as_str().to_owned()).into(),
						event.occurred_at().epoch_secs().into(),
						event.source_event_id().map(str::to_owned).into(),
					],
				))
				.await,
		)?;
		Ok(())
	}
}

fn event_from(row: &QueryResult) -> Result<AccountAuditEvent, DomainError> {
	let text = |column: &str| row.try_get_by::<String, _>(column).map_err(|_| corrupt());
	let optional = |column: &str| {
		row.try_get_by::<Option<String>, _>(column)
			.map_err(|_| corrupt())
	};
	let kind = AuditKind::parse(&text("event_type")?).ok_or_else(corrupt)?;
	let subject = optional("subject")?
		.map(|raw| AccountId::restore(&raw))
		.transpose()
		.map_err(|_| corrupt())?;
	let actor = AuditActor::restore(&text("actor_kind")?, optional("actor_value")?.as_deref())
		.ok_or_else(corrupt)?;
	let ip = optional("ip")?
		.map(|raw| raw.parse::<std::net::IpAddr>().map(SourceIp::new))
		.transpose()
		.map_err(|_| corrupt())?;
	let user_agent = optional("user_agent")?
		.map(|raw| UserAgent::restore(&raw).ok_or_else(corrupt))
		.transpose()?;
	let occurred_at = row
		.try_get_by::<i64, _>("occurred_at")
		.map_err(|_| corrupt())?;
	Ok(AccountAuditEvent::restore(RestoredAuditEvent {
		kind,
		subject,
		actor,
		ip,
		user_agent,
		occurred_at: ts(occurred_at),
		source_event_id: optional("source_event_id")?,
	}))
}

/// `WHERE` con parámetros enlazados; las condiciones son constantes del
/// código.
fn filter_clause(filter: &AuditEventFilter) -> (String, Vec<Value>) {
	let mut conditions: Vec<String> = Vec::new();
	let mut values: Vec<Value> = Vec::new();
	let mut push = |condition: &str, value: Value| {
		values.push(value);
		conditions.push(condition.replace('?', &format!("${}", values.len())));
	};
	if let Some(kind) = filter.kind {
		push("event_type = ?", kind.as_str().to_owned().into());
	}
	if let Some(subject) = &filter.subject {
		push("subject = ?", subject.as_str().to_owned().into());
	}
	if let Some(ip) = filter.ip {
		push("ip = ?", ip.to_string().into());
	}
	if let Some(from) = filter.from {
		push(
			"occurred_at >= to_timestamp(?::bigint)",
			from.epoch_secs().into(),
		);
	}
	if let Some(to) = filter.to {
		push(
			"occurred_at <= to_timestamp(?::bigint)",
			to.epoch_secs().into(),
		);
	}
	let clause = if conditions.is_empty() {
		String::new()
	} else {
		format!(" WHERE {}", conditions.join(" AND "))
	};
	(clause, values)
}

#[async_trait]
impl AccountAuditQueries for PostgresAccountQueries {
	async fn search(
		&self,
		filter: &AuditEventFilter,
		page: u32,
	) -> Result<AuditEventPage, DomainError> {
		let (clause, mut values) = filter_clause(filter);
		let limit = AUDIT_PAGE_SIZE as i64;
		let offset = i64::from(page.max(1) - 1) * limit;
		values.push((limit + 1).into());
		let limit_ph = values.len();
		values.push(offset.into());
		let offset_ph = values.len();
		let sql = format!(
			"SELECT event_type, subject, actor_kind, actor_value, ip, user_agent, \
			 extract(epoch FROM occurred_at)::bigint AS occurred_at, source_event_id \
			 FROM audit_events{clause} \
			 ORDER BY occurred_at DESC, id DESC LIMIT ${limit_ph} OFFSET ${offset_ph}"
		);
		let rows = self
			.pool()
			.db()
			.query_all_raw(statement(&sql, values))
			.await
			.map_err(|error| storage_error(&error))?;
		let has_more = rows.len() > AUDIT_PAGE_SIZE;
		let events = rows
			.iter()
			.take(AUDIT_PAGE_SIZE)
			.map(event_from)
			.collect::<Result<Vec<_>, _>>()?;
		Ok(AuditEventPage { events, has_more })
	}
}

#[async_trait]
impl HousekeepingStore for PostgresAccountQueries {
	async fn purge(
		&self,
		attempts_before: Timestamp,
		sends_before: Timestamp,
		verifications_before: Timestamp,
	) -> Result<PurgeReport, DomainError> {
		let db = self.pool().db();
		let delete = |sql: &'static str, before: Timestamp| async move {
			db.execute_raw(statement(sql, [before.epoch_secs().into()]))
				.await
				.map(|result| result.rows_affected())
				.map_err(|error| storage_error(&error))
		};
		Ok(PurgeReport {
			registration_attempts: delete(
				"DELETE FROM registration_attempts WHERE attempted_at < to_timestamp($1::bigint)",
				attempts_before,
			)
			.await?,
			verification_sends: delete(
				"DELETE FROM verification_sends WHERE sent_at < to_timestamp($1::bigint)",
				sends_before,
			)
			.await?,
			verifications: delete(
				"DELETE FROM registration_verifications WHERE issued_at < to_timestamp($1::bigint)",
				verifications_before,
			)
			.await?,
		})
	}
}
