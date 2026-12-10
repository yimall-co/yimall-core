//! Consulta de la auditoría propia por el administrador y su propia auditoría
//! (US-022, FR-085, FR-086, BR-026, FR-008).

use std::sync::Arc;

use super::audit_admin_error::AuditAdminError;
use super::audit_facts::audit_queried;
use super::audit_filters::RawAuditFilters;
use super::ports::{AdminAuthenticator, AuditEventLog, AuditEventPage, AuditEventQueries, Clock};

/// Autentica al administrador y, solo entonces, valida los filtros, consulta
/// y **audita la consulta** (FR-086): el evento lleva al administrador como
/// actor y ningún valor de filtro. Sin transacción ni bloqueo de lectura
/// (CQRS-lite).
pub struct QueryAuditEvents {
	authenticator: Arc<dyn AdminAuthenticator>,
	queries: Arc<dyn AuditEventQueries>,
	log: Arc<dyn AuditEventLog>,
	clock: Arc<dyn Clock>,
}

/// Resultado: la página pedida y su número.
#[derive(Debug, Clone, PartialEq)]
pub struct QueriedAuditEvents {
	pub page: u32,
	pub result: AuditEventPage,
}

impl QueryAuditEvents {
	pub fn new(
		authenticator: Arc<dyn AdminAuthenticator>,
		queries: Arc<dyn AuditEventQueries>,
		log: Arc<dyn AuditEventLog>,
		clock: Arc<dyn Clock>,
	) -> Self {
		Self {
			authenticator,
			queries,
			log,
			clock,
		}
	}

	/// La autenticación va primero (FR-008) y un filtro inválido se rechaza
	/// sin consultar ni auditar (no hubo consulta). La consulta se audita
	/// **después** de leer, de modo que su propio evento no aparece en lo
	/// que devuelve, y **antes** de responder: si no se puede auditar (BR-026
	/// «cada consulta se audita») no se entrega nada y el borde responde 503.
	pub async fn handle(
		&self,
		authorization: Option<&str>,
		filters: &RawAuditFilters,
	) -> Result<QueriedAuditEvents, AuditAdminError> {
		let admin = self.authenticator.authenticate(authorization).await?;
		let (filter, page) = filters.parse()?;
		let result = self.queries.search(&filter, page).await?;
		let event = audit_queried(admin.id(), self.clock.now())?;
		self.log.append(&event).await?;
		Ok(QueriedAuditEvents { page, result })
	}
}

#[cfg(test)]
mod tests {
	use std::sync::Mutex;

	use async_trait::async_trait;

	use super::*;
	use crate::audit_and_security::application::ports::{
		AdminAuthError, AdminIdentity, AuditEventFilter,
	};
	use crate::audit_and_security::domain::{AdministratorId, AuditEvent, AuditEventKind};
	use crate::shared_kernel::{DomainError, Timestamp};

	struct Auth(Result<(), AdminAuthError>);

	#[async_trait]
	impl AdminAuthenticator for Auth {
		async fn authenticate(&self, _: Option<&str>) -> Result<AdminIdentity, AdminAuthError> {
			self.0
				.map(|()| AdminIdentity::new(AdministratorId::parse("admin-7").unwrap()))
		}
	}

	struct FixedClock;

	impl Clock for FixedClock {
		fn now(&self) -> Timestamp {
			Timestamp::from_epoch_secs(1_800_000_000)
		}
	}

	/// Anota las consultas y los eventos registrados, y puede fallar al
	/// registrar.
	#[derive(Default)]
	struct Spy {
		searches: Mutex<u32>,
		appended: Mutex<Vec<AuditEvent>>,
		fail_append: bool,
	}

	#[async_trait]
	impl AuditEventQueries for Spy {
		async fn search(
			&self,
			_: &AuditEventFilter,
			_: u32,
		) -> Result<AuditEventPage, DomainError> {
			*self.searches.lock().unwrap() += 1;
			Ok(AuditEventPage {
				events: Vec::new(),
				has_more: false,
			})
		}
	}

	#[async_trait]
	impl AuditEventLog for Spy {
		async fn append(&self, event: &AuditEvent) -> Result<(), DomainError> {
			if self.fail_append {
				return Err(DomainError::unavailable("auditoría caída"));
			}
			self.appended.lock().unwrap().push(event.clone());
			Ok(())
		}
	}

	fn use_case(auth: Result<(), AdminAuthError>, spy: &Arc<Spy>) -> QueryAuditEvents {
		QueryAuditEvents::new(
			Arc::new(Auth(auth)),
			spy.clone(),
			spy.clone(),
			Arc::new(FixedClock),
		)
	}

	// FR-008 / FR-083: ningún rechazo de autenticación consulta ni audita
	#[tokio::test]
	async fn an_authentication_failure_neither_queries_nor_audits() {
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
			let spy = Arc::new(Spy::default());
			let result = use_case(Err(failure), &spy)
				.handle(None, &RawAuditFilters::default())
				.await;
			assert_eq!(result, Err(expected));
			assert_eq!(*spy.searches.lock().unwrap(), 0);
			assert!(spy.appended.lock().unwrap().is_empty());
		}
	}

	// un filtro inválido no es una consulta: ni se ejecuta ni se audita
	#[tokio::test]
	async fn an_invalid_filter_neither_queries_nor_audits() {
		let spy = Arc::new(Spy::default());
		let filters = RawAuditFilters {
			from: Some("ayer".into()),
			..RawAuditFilters::default()
		};
		let result = use_case(Ok(()), &spy)
			.handle(Some("Bearer x"), &filters)
			.await;
		assert!(matches!(result, Err(AuditAdminError::InvalidRequest(_))));
		assert_eq!(*spy.searches.lock().unwrap(), 0);
		assert!(spy.appended.lock().unwrap().is_empty());
	}

	// FR-086: una consulta válida deja un evento con el administrador como
	// actor y sin valores de filtro
	#[tokio::test]
	async fn a_valid_query_audits_itself_with_the_administrator_and_no_filter_values() {
		let spy = Arc::new(Spy::default());
		let filters = RawAuditFilters {
			client_id: Some("app-fletes".into()),
			ip: Some("203.0.113.7".into()),
			page: Some("3".into()),
			..RawAuditFilters::default()
		};
		let queried = use_case(Ok(()), &spy)
			.handle(Some("Bearer x"), &filters)
			.await
			.unwrap();
		assert_eq!(queried.page, 3);
		assert_eq!(*spy.searches.lock().unwrap(), 1);
		let appended = spy.appended.lock().unwrap();
		assert_eq!(appended.len(), 1);
		let event = &appended[0];
		assert_eq!(event.kind(), AuditEventKind::AuditQueried);
		assert_eq!(event.actor().unwrap().value(), "admin-7");
		assert!(event.client_id().is_none() && event.ip().is_none());
	}

	// BR-026: si la consulta no se puede auditar, no se entrega nada
	#[tokio::test]
	async fn when_the_query_cannot_be_audited_nothing_is_returned() {
		let spy = Arc::new(Spy {
			fail_append: true,
			..Spy::default()
		});
		let result = use_case(Ok(()), &spy)
			.handle(Some("Bearer x"), &RawAuditFilters::default())
			.await;
		assert!(matches!(result, Err(AuditAdminError::Unavailable(_))));
	}
}
