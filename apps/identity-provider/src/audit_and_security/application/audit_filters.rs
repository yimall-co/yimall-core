//! Validación de los filtros y la página de la consulta de la auditoría
//! propia (FR-085).

use super::central_event_filters::{InvalidFilter, instant_of, parse_page};
use super::instant::Bound;
use super::ports::AuditEventFilter;
use crate::audit_and_security::domain::{AuditEventKind, ClientId, ClientIp};

/// Filtros tal como llegan del borde: texto sin validar.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RawAuditFilters {
	pub kind: Option<String>,
	pub client_id: Option<String>,
	pub ip: Option<String>,
	pub from: Option<String>,
	pub to: Option<String>,
	pub page: Option<String>,
}

impl RawAuditFilters {
	/// Valida todos los filtros y la página (1 por omisión). Un parámetro
	/// presente pero vacío es inválido. Mismo criterio de fechas y páginas
	/// que la consulta unificada.
	pub fn parse(&self) -> Result<(AuditEventFilter, u32), InvalidFilter> {
		let filter = AuditEventFilter {
			kind: self
				.kind
				.as_deref()
				.map(AuditEventKind::parse)
				.transpose()
				.map_err(|_| InvalidFilter { parameter: "type" })?,
			client_id: self.client_id.as_deref().map(ClientId::parse).transpose()?,
			ip: self.ip.as_deref().map(ClientIp::parse).transpose()?,
			from: instant_of(self.from.as_deref(), Bound::Start, "from")?,
			to: instant_of(self.to.as_deref(), Bound::End, "to")?,
		};
		Ok((filter, parse_page(self.page.as_deref())?))
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	fn raw() -> RawAuditFilters {
		RawAuditFilters::default()
	}

	// FR-085: sin filtros, todo; primera página
	#[test]
	fn no_filters_means_everything_on_page_one() {
		let (filter, page) = raw().parse().unwrap();
		assert_eq!(filter, AuditEventFilter::default());
		assert_eq!(page, 1);
	}

	// FR-085: tipo, client_id, IP y rango combinados
	#[test]
	fn every_filter_is_parsed() {
		let (filter, page) = RawAuditFilters {
			kind: Some("stream_created".into()),
			client_id: Some("app-fletes".into()),
			ip: Some("::ffff:203.0.113.7".into()),
			from: Some("2026-12-05".into()),
			to: Some("2026-12-07T23:59:59Z".into()),
			page: Some("2".into()),
		}
		.parse()
		.unwrap();
		assert_eq!(filter.kind, Some(AuditEventKind::StreamCreated));
		assert_eq!(filter.client_id.unwrap().as_str(), "app-fletes");
		assert_eq!(filter.ip.unwrap().to_string(), "203.0.113.7");
		assert_eq!(filter.from.unwrap().epoch_secs(), 1_796_428_800);
		assert_eq!(filter.to.unwrap().epoch_secs(), 1_796_601_600 + 86_399);
		assert_eq!(page, 2);
	}

	// cada formato inválido se rechaza y nombra el parámetro
	#[test]
	fn each_invalid_filter_is_rejected_by_name() {
		let cases: [(RawAuditFilters, &str); 6] = [
			(
				RawAuditFilters {
					kind: Some("nope".into()),
					..raw()
				},
				"type",
			),
			(
				RawAuditFilters {
					client_id: Some(String::new()),
					..raw()
				},
				"client_id",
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
		];
		for (filters, parameter) in cases {
			assert_eq!(filters.parse(), Err(InvalidFilter { parameter }));
		}
	}

	#[test]
	fn the_error_never_echoes_the_value() {
		let error = RawAuditFilters {
			ip: Some("secreto-pii".into()),
			..raw()
		}
		.parse()
		.unwrap_err();
		assert!(!error.to_string().contains("secreto-pii"));
	}
}
