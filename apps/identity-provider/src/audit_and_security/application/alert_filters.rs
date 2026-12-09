//! Validación de los filtros y la página de la consulta de alertas (FR-017).

use super::central_event_filters::{InvalidFilter, instant_of, parse_page};
use super::instant::Bound;
use super::ports::AlertFilter;
use crate::audit_and_security::domain::{ClientId, ClientIp, DetectionType, Subject};

/// Filtros tal como llegan del borde: texto sin validar.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RawAlertFilters {
	pub detection_type: Option<String>,
	pub sub: Option<String>,
	pub ip: Option<String>,
	pub client_id: Option<String>,
	pub from: Option<String>,
	pub to: Option<String>,
	pub page: Option<String>,
}

impl RawAlertFilters {
	/// Valida todos los filtros y la página (1 por omisión). Un parámetro
	/// presente pero vacío es inválido. Mismo criterio de fechas y páginas
	/// que la consulta unificada.
	pub fn parse(&self) -> Result<(AlertFilter, u32), InvalidFilter> {
		let filter = AlertFilter {
			detection: self
				.detection_type
				.as_deref()
				.map(DetectionType::parse)
				.transpose()?,
			ip: self.ip.as_deref().map(ClientIp::parse).transpose()?,
			subject: self.sub.as_deref().map(Subject::parse).transpose()?,
			client_id: self.client_id.as_deref().map(ClientId::parse).transpose()?,
			from: instant_of(self.from.as_deref(), Bound::Start, "from")?,
			to: instant_of(self.to.as_deref(), Bound::End, "to")?,
		};
		Ok((filter, parse_page(self.page.as_deref())?))
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	fn raw() -> RawAlertFilters {
		RawAlertFilters::default()
	}

	// FR-017: sin filtros, todo; primera página
	#[test]
	fn no_filters_means_everything_on_page_one() {
		let (filter, page) = raw().parse().unwrap();
		assert_eq!(filter, AlertFilter::default());
		assert_eq!(page, 1);
	}

	// FR-017: todos los filtros combinados
	#[test]
	fn every_filter_is_parsed() {
		let (filter, page) = RawAlertFilters {
			detection_type: Some("credential_reuse".into()),
			sub: Some("7f3c2a10-1b2c-4d3e-8f4a-5b6c7d8e9f00".into()),
			ip: Some("::ffff:203.0.113.7".into()),
			client_id: Some("app-fletes".into()),
			from: Some("2026-12-05".into()),
			to: Some("2026-12-07T23:59:59Z".into()),
			page: Some("3".into()),
		}
		.parse()
		.unwrap();
		assert_eq!(filter.detection, Some(DetectionType::CredentialReuse));
		assert_eq!(filter.ip.unwrap().to_string(), "203.0.113.7");
		assert!(filter.subject.is_some() && filter.client_id.is_some());
		assert_eq!(filter.from.unwrap().epoch_secs(), 1_796_428_800);
		assert_eq!(filter.to.unwrap().epoch_secs(), 1_796_601_600 + 86_399);
		assert_eq!(page, 3);
	}

	// cada formato inválido se rechaza y nombra el parámetro
	#[test]
	fn each_invalid_filter_is_rejected_by_name() {
		let cases: [(RawAlertFilters, &str); 7] = [
			(
				RawAlertFilters {
					detection_type: Some("nope".into()),
					..raw()
				},
				"type",
			),
			(
				RawAlertFilters {
					sub: Some("7f3c…".into()),
					..raw()
				},
				"sub",
			),
			(
				RawAlertFilters {
					ip: Some("999.1.1.1".into()),
					..raw()
				},
				"ip",
			),
			(
				RawAlertFilters {
					client_id: Some(String::new()),
					..raw()
				},
				"client_id",
			),
			(
				RawAlertFilters {
					from: Some("ayer".into()),
					..raw()
				},
				"from",
			),
			(
				RawAlertFilters {
					to: Some("2026-02-30".into()),
					..raw()
				},
				"to",
			),
			(
				RawAlertFilters {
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
		let error = RawAlertFilters {
			ip: Some("secreto-pii".into()),
			..raw()
		}
		.parse()
		.unwrap_err();
		assert!(!error.to_string().contains("secreto-pii"));
	}
}
