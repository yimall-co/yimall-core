//! Consulta de alertas por el administrador (US-006, FR-016, FR-017, FR-008).

use std::sync::Arc;

use super::alert_filters::RawAlertFilters;
use super::audit_admin_error::AuditAdminError;
use super::ports::{AdminAuthenticator, AlertPage, AlertQueries};

/// Caso de uso de lectura: autentica al administrador y, solo entonces,
/// valida los filtros y consulta. Sin transacción ni bloqueo (CQRS-lite).
pub struct QueryAlerts {
	authenticator: Arc<dyn AdminAuthenticator>,
	queries: Arc<dyn AlertQueries>,
}

/// Resultado: la página pedida y su número.
#[derive(Debug, Clone, PartialEq)]
pub struct QueriedAlerts {
	pub page: u32,
	pub result: AlertPage,
}

impl QueryAlerts {
	pub fn new(authenticator: Arc<dyn AdminAuthenticator>, queries: Arc<dyn AlertQueries>) -> Self {
		Self {
			authenticator,
			queries,
		}
	}

	/// La autenticación va primero (FR-008) y un filtro inválido se rechaza
	/// sin ejecutar la consulta.
	pub async fn handle(
		&self,
		authorization: Option<&str>,
		filters: &RawAlertFilters,
	) -> Result<QueriedAlerts, AuditAdminError> {
		self.authenticator.authenticate(authorization).await?;
		let (filter, page) = filters.parse()?;
		let result = self.queries.search(&filter, page).await?;
		Ok(QueriedAlerts { page, result })
	}
}

#[cfg(test)]
mod tests {
	use std::sync::atomic::{AtomicUsize, Ordering};

	use async_trait::async_trait;

	use super::*;
	use crate::audit_and_security::application::ports::{
		AdminAuthError, AdminIdentity, AlertFilter,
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
	impl AlertQueries for CountingQueries {
		async fn search(&self, _: &AlertFilter, _: u32) -> Result<AlertPage, DomainError> {
			self.0.fetch_add(1, Ordering::SeqCst);
			Ok(AlertPage {
				alerts: Vec::new(),
				has_more: false,
			})
		}
	}

	fn use_case(auth: Result<(), AdminAuthError>) -> (QueryAlerts, Arc<CountingQueries>) {
		let queries = Arc::new(CountingQueries::default());
		(
			QueryAlerts::new(Arc::new(Auth(auth)), queries.clone()),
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
			let result = use_case.handle(None, &RawAlertFilters::default()).await;
			assert_eq!(result, Err(expected));
			assert_eq!(queries.0.load(Ordering::SeqCst), 0);
		}
	}

	// un filtro inválido no ejecuta la consulta; la autenticación va antes
	#[tokio::test]
	async fn an_invalid_filter_is_rejected_without_querying_and_after_authentication() {
		let filters = RawAlertFilters {
			from: Some("ayer".into()),
			..RawAlertFilters::default()
		};
		let (use_case_ok, queries) = use_case(Ok(()));
		let result = use_case_ok.handle(Some("Bearer x"), &filters).await;
		assert!(matches!(result, Err(AuditAdminError::InvalidRequest(_))));
		assert_eq!(queries.0.load(Ordering::SeqCst), 0);

		let (use_case_denied, _) = use_case(Err(AdminAuthError::Unauthenticated));
		assert_eq!(
			use_case_denied.handle(None, &filters).await,
			Err(AuditAdminError::Unauthenticated)
		);
	}

	#[tokio::test]
	async fn a_valid_request_queries_once_and_reports_the_page() {
		let (use_case, queries) = use_case(Ok(()));
		let filters = RawAlertFilters {
			page: Some("3".into()),
			..RawAlertFilters::default()
		};
		let queried = use_case.handle(Some("Bearer x"), &filters).await.unwrap();
		assert_eq!(queried.page, 3);
		assert_eq!(queries.0.load(Ordering::SeqCst), 1);
	}
}
