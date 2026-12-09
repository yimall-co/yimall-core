//! Validación de los filtros y de la página de la consulta unificada (FR-007).

use thiserror::Error;

use super::instant::{self, Bound};
use super::ports::EventFilter;
use crate::audit_and_security::domain::{
	ClientId, EventType, InvalidValue, OriginContext, Subject,
};

/// Filtros tal como llegan del borde: texto sin validar.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RawEventFilters {
	pub context: Option<String>,
	pub sub: Option<String>,
	pub client_id: Option<String>,
	pub event_type: Option<String>,
	pub from: Option<String>,
	pub to: Option<String>,
	pub page: Option<String>,
}

/// Un filtro con formato inválido (FR-007). Nombra el parámetro, nunca el
/// valor.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
#[error("filtro inválido: {parameter}")]
pub struct InvalidFilter {
	pub parameter: &'static str,
}

impl From<InvalidValue> for InvalidFilter {
	fn from(value: InvalidValue) -> Self {
		let parameter = match value.field() {
			"source_context" => "context",
			"sub" => "sub",
			"client_id" => "client_id",
			"ip" => "ip",
			"detection_type" => "type",
			_ => "event_type",
		};
		Self { parameter }
	}
}

impl RawEventFilters {
	/// Valida todos los filtros y la página (1 por omisión). Un parámetro
	/// presente pero vacío es inválido.
	pub fn parse(&self) -> Result<(EventFilter, u32), InvalidFilter> {
		let filter = EventFilter {
			origin: self
				.context
				.as_deref()
				.map(OriginContext::parse)
				.transpose()?,
			subject: self.sub.as_deref().map(Subject::parse).transpose()?,
			client_id: self.client_id.as_deref().map(ClientId::parse).transpose()?,
			event_type: self
				.event_type
				.as_deref()
				.map(EventType::parse)
				.transpose()?,
			from: instant_of(self.from.as_deref(), Bound::Start, "from")?,
			to: instant_of(self.to.as_deref(), Bound::End, "to")?,
		};
		Ok((filter, parse_page(self.page.as_deref())?))
	}
}

/// Número de página (1 por omisión): entero positivo solo con dígitos.
pub(super) fn parse_page(raw: Option<&str>) -> Result<u32, InvalidFilter> {
	match raw {
		None => Ok(1),
		Some(raw) => raw
			.parse::<u32>()
			.ok()
			.filter(|page| *page >= 1 && raw.bytes().all(|b| b.is_ascii_digit()))
			.ok_or(InvalidFilter { parameter: "page" }),
	}
}

pub(super) fn instant_of(
	raw: Option<&str>,
	bound: Bound,
	parameter: &'static str,
) -> Result<Option<crate::shared_kernel::Timestamp>, InvalidFilter> {
	raw.map(|raw| instant::parse(raw, bound).ok_or(InvalidFilter { parameter }))
		.transpose()
}

#[cfg(test)]
mod tests {
	use super::*;

	fn raw() -> RawEventFilters {
		RawEventFilters::default()
	}

	// FR-006: sin filtros, todo; primera página
	#[test]
	fn no_filters_means_everything_on_page_one() {
		let (filter, page) = raw().parse().unwrap();
		assert_eq!(filter, EventFilter::default());
		assert_eq!(page, 1);
	}

	// FR-006: todos los filtros combinados
	#[test]
	fn every_filter_is_parsed() {
		let (filter, page) = RawEventFilters {
			context: Some("authorization".into()),
			sub: Some("7f3c2a10-1b2c-4d3e-8f4a-5b6c7d8e9f00".into()),
			client_id: Some("app-fletes".into()),
			event_type: Some("rotation_failed".into()),
			from: Some("2026-12-05".into()),
			to: Some("2026-12-07".into()),
			page: Some("2".into()),
		}
		.parse()
		.unwrap();
		assert_eq!(filter.origin, Some(OriginContext::Authorization));
		assert!(filter.subject.is_some() && filter.client_id.is_some());
		assert_eq!(filter.event_type.unwrap().as_str(), "rotation_failed");
		assert_eq!(filter.from.unwrap().epoch_secs(), 1_796_428_800);
		assert_eq!(filter.to.unwrap().epoch_secs(), 1_796_601_600 + 86_399);
		assert_eq!(page, 2);
	}

	// FR-007: cada formato inválido se rechaza y nombra el parámetro
	#[test]
	fn each_invalid_filter_is_rejected_by_name() {
		let cases: [(RawEventFilters, &str); 7] = [
			(
				RawEventFilters {
					context: Some("nope".into()),
					..raw()
				},
				"context",
			),
			(
				RawEventFilters {
					sub: Some("7f3c…".into()),
					..raw()
				},
				"sub",
			),
			(
				RawEventFilters {
					client_id: Some(String::new()),
					..raw()
				},
				"client_id",
			),
			(
				RawEventFilters {
					event_type: Some("con espacio".into()),
					..raw()
				},
				"event_type",
			),
			(
				RawEventFilters {
					from: Some("ayer".into()),
					..raw()
				},
				"from",
			),
			(
				RawEventFilters {
					to: Some("2026-02-30".into()),
					..raw()
				},
				"to",
			),
			(
				RawEventFilters {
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
	fn the_page_must_be_a_positive_integer() {
		for bad in ["", "-1", "+1", "1.5", "abc", "99999999999"] {
			let filters = RawEventFilters {
				page: Some(bad.into()),
				..raw()
			};
			assert!(filters.parse().is_err(), "{bad:?}");
		}
	}

	// el error no reproduce el valor recibido (podría ser un dato personal)
	#[test]
	fn the_error_never_echoes_the_value() {
		let error = RawEventFilters {
			sub: Some("secreto-pii".into()),
			..raw()
		}
		.parse()
		.unwrap_err();
		assert!(!error.to_string().contains("secreto-pii"));
	}
}
