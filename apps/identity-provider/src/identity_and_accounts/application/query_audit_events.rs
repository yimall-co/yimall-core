//! Consulta de la auditoría de cuentas por el administrador y su propia
//! auditoría (US-022: FR-073, FR-080, BR-025, BR-031).

use std::sync::Arc;

use thiserror::Error;

use super::audit_trail::record_alone;
use super::instant::{Bound, parse as parse_instant};
use super::ports::{
	AccountAuditQueries, AdminAuthError, AdminAuthenticator, AuditEventFilter, AuditEventPage,
	Clock, UnitOfWork,
};
use crate::identity_and_accounts::domain::{
	AccountAuditEvent, AccountId, AuditKind, RequestContext, SourceIp,
};
use crate::shared_kernel::DomainError;

/// Un filtro con formato inválido. Nombra el parámetro, nunca el valor.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
#[error("filtro inválido: {parameter}")]
pub struct InvalidFilter {
	pub parameter: &'static str,
}

/// Filtros tal como llegan del borde: texto sin validar.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RawAuditFilters {
	pub kind: Option<String>,
	pub sub: Option<String>,
	pub ip: Option<String>,
	pub from: Option<String>,
	pub to: Option<String>,
	pub page: Option<String>,
}

impl RawAuditFilters {
	/// Valida todos los filtros y la página (1 por omisión). Un parámetro
	/// presente pero vacío es inválido. Fechas: `YYYY-MM-DD` (día completo,
	/// UTC) o `YYYY-MM-DDTHH:MM:SSZ`.
	pub fn parse(&self) -> Result<(AuditEventFilter, u32), InvalidFilter> {
		let invalid = |parameter| InvalidFilter { parameter };
		let filter = AuditEventFilter {
			kind: self
				.kind
				.as_deref()
				.map(|raw| AuditKind::parse(raw).ok_or(invalid("type")))
				.transpose()?,
			subject: self
				.sub
				.as_deref()
				.map(|raw| AccountId::restore(raw).map_err(|_| invalid("sub")))
				.transpose()?,
			ip: self
				.ip
				.as_deref()
				.map(|raw| {
					raw.parse::<std::net::IpAddr>()
						.map(SourceIp::new)
						.map_err(|_| invalid("ip"))
				})
				.transpose()?,
			from: self
				.from
				.as_deref()
				.map(|raw| parse_instant(raw, Bound::Start).ok_or(invalid("from")))
				.transpose()?,
			to: self
				.to
				.as_deref()
				.map(|raw| parse_instant(raw, Bound::End).ok_or(invalid("to")))
				.transpose()?,
		};
		let page = match self.page.as_deref() {
			None => 1,
			Some(raw) => raw
				.parse::<u32>()
				.ok()
				.filter(|page| *page >= 1 && raw.bytes().all(|b| b.is_ascii_digit()))
				.ok_or(invalid("page"))?,
		};
		Ok((filter, page))
	}
}

/// Por qué la consulta no se ejecutó.
#[derive(Debug, Error)]
pub enum AuditQueryError {
	#[error(transparent)]
	Authentication(#[from] AdminAuthError),
	#[error(transparent)]
	InvalidFilter(#[from] InvalidFilter),
	/// Fallo de almacenamiento, también si la consulta no se pudo auditar.
	#[error(transparent)]
	Unavailable(#[from] DomainError),
}

/// Resultado: la página pedida y su número.
#[derive(Debug, Clone, PartialEq)]
pub struct QueriedAuditEvents {
	pub page: u32,
	pub result: AuditEventPage,
}

/// Autentica al administrador y, solo entonces, valida los filtros, consulta
/// y **audita la consulta**: el evento lleva al administrador como actor y,
/// de los filtros, solo el `sub` (BR-025: «cada consulta se audita»).
pub struct QueryAccountAuditEvents {
	authenticator: Arc<dyn AdminAuthenticator>,
	queries: Arc<dyn AccountAuditQueries>,
	unit_of_work: Arc<dyn UnitOfWork>,
	clock: Arc<dyn Clock>,
}

impl QueryAccountAuditEvents {
	pub fn new(
		authenticator: Arc<dyn AdminAuthenticator>,
		queries: Arc<dyn AccountAuditQueries>,
		unit_of_work: Arc<dyn UnitOfWork>,
		clock: Arc<dyn Clock>,
	) -> Self {
		Self {
			authenticator,
			queries,
			unit_of_work,
			clock,
		}
	}

	/// La autenticación va primero y un filtro inválido se rechaza sin
	/// consultar ni auditar (no hubo consulta). La consulta se audita
	/// **después** de leer, de modo que su propio evento no aparece en lo que
	/// devuelve, y **antes** de responder: si no se puede auditar no se
	/// entrega nada (el borde responde 503).
	pub async fn execute(
		&self,
		authorization: Option<&str>,
		filters: &RawAuditFilters,
		context: &RequestContext,
	) -> Result<QueriedAuditEvents, AuditQueryError> {
		let admin = self.authenticator.authenticate(authorization).await?;
		let (filter, page) = filters.parse()?;
		let result = self.queries.search(&filter, page).await?;
		let event = AccountAuditEvent::audit_queried(
			admin.id().clone(),
			filter.subject.clone(),
			context,
			self.clock.now(),
		);
		record_alone(&self.unit_of_work, event).await?;
		Ok(QueriedAuditEvents { page, result })
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	fn raw() -> RawAuditFilters {
		RawAuditFilters::default()
	}

	#[test]
	fn no_filters_means_everything_on_page_one() {
		let (filter, page) = raw().parse().unwrap();
		assert_eq!(filter, AuditEventFilter::default());
		assert_eq!(page, 1);
	}

	#[test]
	fn every_filter_is_parsed() {
		let sub = AccountId::generate().unwrap();
		let (filter, page) = RawAuditFilters {
			kind: Some("email_verified".into()),
			sub: Some(sub.as_str().into()),
			ip: Some("::ffff:203.0.113.7".into()),
			from: Some("2026-12-05".into()),
			to: Some("2026-12-07T23:59:59Z".into()),
			page: Some("2".into()),
		}
		.parse()
		.unwrap();
		assert_eq!(filter.kind, Some(AuditKind::EmailVerified));
		assert_eq!(filter.subject, Some(sub));
		assert_eq!(filter.ip.unwrap().to_string(), "203.0.113.7");
		assert_eq!(filter.from.unwrap().epoch_secs(), 1_796_428_800);
		assert_eq!(filter.to.unwrap().epoch_secs(), 1_796_601_600 + 86_399);
		assert_eq!(page, 2);
	}

	#[test]
	fn each_invalid_filter_is_rejected_by_name_and_never_echoed() {
		let cases = [
			(
				RawAuditFilters {
					kind: Some("nope".into()),
					..raw()
				},
				"type",
			),
			(
				RawAuditFilters {
					sub: Some(String::new()),
					..raw()
				},
				"sub",
			),
			(
				RawAuditFilters {
					sub: Some("secreto-pii".into()),
					..raw()
				},
				"sub",
			),
			(
				RawAuditFilters {
					ip: Some("999.1.1.1".into()),
					..raw()
				},
				"ip",
			),
			(
				RawAuditFilters {
					from: Some("ayer".into()),
					..raw()
				},
				"from",
			),
			(
				RawAuditFilters {
					to: Some("2026-02-30".into()),
					..raw()
				},
				"to",
			),
			(
				RawAuditFilters {
					page: Some("0".into()),
					..raw()
				},
				"page",
			),
			(
				RawAuditFilters {
					page: Some("+1".into()),
					..raw()
				},
				"page",
			),
			(
				RawAuditFilters {
					page: Some(String::new()),
					..raw()
				},
				"page",
			),
		];
		for (filters, parameter) in cases {
			let error = filters.parse().unwrap_err();
			assert_eq!(error, InvalidFilter { parameter });
			assert!(!error.to_string().contains("secreto-pii"));
		}
	}
}
