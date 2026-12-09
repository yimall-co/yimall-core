//! Listado de bloqueos de IP para el administrador (US-009, FR-026, BR-024).

use std::sync::Arc;

use super::audit_admin_error::AuditAdminError;
use super::central_event_filters::{InvalidFilter, parse_page};
use super::ports::{
	AdminAuthenticator, BlockStateFilter, Clock, IpBlockFilter, IpBlockPage, IpBlockQueries,
};
use crate::audit_and_security::domain::ClientIp;

/// Filtros tal como llegan del borde: texto sin validar.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RawIpBlockFilters {
	pub ip: Option<String>,
	/// `active` o `historical`.
	pub status: Option<String>,
	pub page: Option<String>,
}

impl RawIpBlockFilters {
	/// Valida los filtros y la página (1 por omisión). Un parámetro presente
	/// pero vacío es inválido.
	pub fn parse(&self) -> Result<(IpBlockFilter, u32), InvalidFilter> {
		let state = match self.status.as_deref() {
			None => None,
			Some("active") => Some(BlockStateFilter::Active),
			Some("historical") => Some(BlockStateFilter::Historical),
			Some(_) => {
				return Err(InvalidFilter {
					parameter: "status",
				});
			}
		};
		let filter = IpBlockFilter {
			ip: self.ip.as_deref().map(ClientIp::parse).transpose()?,
			state,
		};
		Ok((filter, parse_page(self.page.as_deref())?))
	}
}

/// Resultado: la página pedida y su número. Los bloqueos vencidos que aún no
/// se cerraron llegan ya con su fin por expiración.
#[derive(Debug, Clone, PartialEq)]
pub struct QueriedIpBlocks {
	pub page: u32,
	pub result: IpBlockPage,
}

/// Caso de uso de lectura: autentica y, solo entonces, valida y consulta.
pub struct ListIpBlocks {
	authenticator: Arc<dyn AdminAuthenticator>,
	queries: Arc<dyn IpBlockQueries>,
	clock: Arc<dyn Clock>,
}

impl ListIpBlocks {
	pub fn new(
		authenticator: Arc<dyn AdminAuthenticator>,
		queries: Arc<dyn IpBlockQueries>,
		clock: Arc<dyn Clock>,
	) -> Self {
		Self {
			authenticator,
			queries,
			clock,
		}
	}

	pub async fn handle(
		&self,
		authorization: Option<&str>,
		filters: &RawIpBlockFilters,
	) -> Result<QueriedIpBlocks, AuditAdminError> {
		self.authenticator.authenticate(authorization).await?;
		let (filter, page) = filters.parse()?;
		let now = self.clock.now();
		let mut result = self.queries.search(&filter, page, now).await?;
		for block in &mut result.blocks {
			block.settle(now);
		}
		Ok(QueriedIpBlocks { page, result })
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	fn raw() -> RawIpBlockFilters {
		RawIpBlockFilters::default()
	}

	#[test]
	fn no_filters_means_everything_on_page_one() {
		let (filter, page) = raw().parse().unwrap();
		assert_eq!(filter, IpBlockFilter::default());
		assert_eq!(page, 1);
	}

	// FR-026: IP y vigente o histórico, combinables
	#[test]
	fn every_filter_is_parsed() {
		let (filter, page) = RawIpBlockFilters {
			ip: Some("::ffff:203.0.113.7".into()),
			status: Some("historical".into()),
			page: Some("2".into()),
		}
		.parse()
		.unwrap();
		assert_eq!(filter.ip.unwrap().to_string(), "203.0.113.7");
		assert_eq!(filter.state, Some(BlockStateFilter::Historical));
		assert_eq!(page, 2);
		let (active, _) = RawIpBlockFilters {
			status: Some("active".into()),
			..raw()
		}
		.parse()
		.unwrap();
		assert_eq!(active.state, Some(BlockStateFilter::Active));
	}

	#[test]
	fn each_invalid_filter_is_rejected_by_name_without_echoing_it() {
		let cases = [
			(
				RawIpBlockFilters {
					ip: Some("secreto-pii".into()),
					..raw()
				},
				"ip",
			),
			(
				RawIpBlockFilters {
					status: Some("todos".into()),
					..raw()
				},
				"status",
			),
			(
				RawIpBlockFilters {
					status: Some(String::new()),
					..raw()
				},
				"status",
			),
			(
				RawIpBlockFilters {
					page: Some("0".into()),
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
