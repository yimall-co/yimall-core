//! Consulta unificada de la copia central (US-002, FR-006 a FR-008, FR-083).

use std::sync::Arc;

use super::audit_admin_error::AuditAdminError;
use super::central_event_filters::RawEventFilters;
use super::ports::{AdminAuthenticator, CentralEventQueries, EventPage};

/// Caso de uso de lectura: autentica al administrador y, solo entonces,
/// valida los filtros y consulta. Sin transacción ni bloqueo (CQRS-lite).
pub struct QueryCentralEvents {
	authenticator: Arc<dyn AdminAuthenticator>,
	queries: Arc<dyn CentralEventQueries>,
}

/// Resultado: la página pedida y su número.
#[derive(Debug, Clone, PartialEq)]
pub struct QueriedPage {
	pub page: u32,
	pub result: EventPage,
}

impl QueryCentralEvents {
	pub fn new(
		authenticator: Arc<dyn AdminAuthenticator>,
		queries: Arc<dyn CentralEventQueries>,
	) -> Self {
		Self {
			authenticator,
			queries,
		}
	}

	/// La autenticación va primero (FR-008): una petición sin credenciales
	/// recibe 401 aunque sus filtros sean inválidos, y un filtro inválido
	/// (FR-007) se rechaza sin ejecutar la consulta.
	pub async fn handle(
		&self,
		authorization: Option<&str>,
		filters: &RawEventFilters,
	) -> Result<QueriedPage, AuditAdminError> {
		self.authenticator.authenticate(authorization).await?;
		let (filter, page) = filters.parse()?;
		let result = self.queries.search(&filter, page).await?;
		Ok(QueriedPage { page, result })
	}
}

#[cfg(test)]
mod tests {
	use std::sync::atomic::{AtomicUsize, Ordering};

	use async_trait::async_trait;

	use super::*;
	use crate::audit_and_security::application::ports::{
		AdminAuthError, AdminIdentity, EventFilter,
	};
	use crate::audit_and_security::domain::AdministratorId;
	use crate::shared_kernel::DomainError;

	struct Auth(Result<(), AdminAuthError>);

	#[async_trait]
	impl AdminAuthenticator for Auth {
		async fn authenticate(&self, _: Option<&str>) -> Result<AdminIdentity, AdminAuthError> {
			self.0
				.map(|()| AdminIdentity::new(AdministratorId::parse("admin").unwrap()))
		}
	}

	#[derive(Default)]
	struct CountingQueries(AtomicUsize);

	#[async_trait]
	impl CentralEventQueries for CountingQueries {
		async fn search(&self, _: &EventFilter, _: u32) -> Result<EventPage, DomainError> {
			self.0.fetch_add(1, Ordering::SeqCst);
			Ok(EventPage {
				events: Vec::new(),
				has_more: false,
			})
		}
	}

	fn use_case(auth: Result<(), AdminAuthError>) -> (QueryCentralEvents, Arc<CountingQueries>) {
		let queries = Arc::new(CountingQueries::default());
		(
			QueryCentralEvents::new(Arc::new(Auth(auth)), queries.clone()),
			queries,
		)
	}

	// FR-008 / FR-083: ningún rechazo de autenticación ejecuta la consulta
	#[tokio::test]
	async fn an_authentication_failure_never_runs_the_query() {
		for (failure, expected) in [
			(
				AdminAuthError::Unauthenticated,
				AuditAdminError::Unauthenticated,
			),
			(
				AdminAuthError::InsufficientUserAuthentication,
				AuditAdminError::InsufficientUserAuthentication,
			),
			(AdminAuthError::Forbidden, AuditAdminError::Forbidden),
			(
				AdminAuthError::Unavailable,
				AuditAdminError::AuthenticationUnavailable,
			),
		] {
			let (use_case, queries) = use_case(Err(failure));
			let result = use_case.handle(None, &RawEventFilters::default()).await;
			assert_eq!(result, Err(expected));
			assert_eq!(queries.0.load(Ordering::SeqCst), 0);
		}
	}

	// FR-007: un filtro inválido no ejecuta la consulta
	#[tokio::test]
	async fn an_invalid_filter_is_rejected_without_querying() {
		let (use_case, queries) = use_case(Ok(()));
		let filters = RawEventFilters {
			from: Some("ayer".into()),
			..RawEventFilters::default()
		};
		let result = use_case.handle(Some("Bearer x"), &filters).await;
		assert!(matches!(result, Err(AuditAdminError::InvalidRequest(_))));
		assert_eq!(queries.0.load(Ordering::SeqCst), 0);
	}

	// FR-008: la autenticación precede a la validación de filtros
	#[tokio::test]
	async fn authentication_comes_before_filter_validation() {
		let (use_case, _) = use_case(Err(AdminAuthError::Unauthenticated));
		let filters = RawEventFilters {
			from: Some("ayer".into()),
			..RawEventFilters::default()
		};
		assert_eq!(
			use_case.handle(None, &filters).await,
			Err(AuditAdminError::Unauthenticated)
		);
	}

	#[tokio::test]
	async fn a_valid_request_queries_once_and_reports_the_page() {
		let (use_case, queries) = use_case(Ok(()));
		let filters = RawEventFilters {
			page: Some("3".into()),
			..RawEventFilters::default()
		};
		let queried = use_case.handle(Some("Bearer x"), &filters).await.unwrap();
		assert_eq!(queried.page, 3);
		assert_eq!(queries.0.load(Ordering::SeqCst), 1);
	}
}
