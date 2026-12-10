//! Consulta y deshabilitación de streams por el administrador (US-013,
//! FR-047, FR-048, BR-013).

use std::sync::Arc;

use super::audit_admin_error::AuditAdminError;
use super::central_event_filters::InvalidFilter;
use super::ports::{
	AdminAuthenticator, AuditActor, Clock, StreamAuditKind, StreamAuditTrail, StreamQueries,
	UnitOfWork,
};
use super::stream_audit::emit;
use crate::audit_and_security::domain::{ClientId, Stream};

fn parse_client(raw: &str) -> Result<ClientId, AuditAdminError> {
	ClientId::parse(raw).map_err(|_| {
		InvalidFilter {
			parameter: "client_id",
		}
		.into()
	})
}

/// FR-047: configuración y estado del stream de un `client_id`.
pub struct QueryStream {
	authenticator: Arc<dyn AdminAuthenticator>,
	queries: Arc<dyn StreamQueries>,
}

impl QueryStream {
	pub fn new(
		authenticator: Arc<dyn AdminAuthenticator>,
		queries: Arc<dyn StreamQueries>,
	) -> Self {
		Self {
			authenticator,
			queries,
		}
	}

	/// La autenticación va primero (FR-008); sin stream, `StreamNotFound`.
	pub async fn handle(
		&self,
		authorization: Option<&str>,
		raw_client_id: &str,
	) -> Result<Stream, AuditAdminError> {
		self.authenticator.authenticate(authorization).await?;
		let client_id = parse_client(raw_client_id)?;
		self.queries
			.find(&client_id)
			.await?
			.ok_or(AuditAdminError::StreamNotFound)
	}
}

/// FR-048: el administrador deshabilita el stream de un cliente. El cliente
/// no puede volver a habilitarlo (FR-071).
pub struct DisableStream {
	authenticator: Arc<dyn AdminAuthenticator>,
	uow: Arc<dyn UnitOfWork>,
	audit: Arc<dyn StreamAuditTrail>,
	clock: Arc<dyn Clock>,
}

impl DisableStream {
	pub fn new(
		authenticator: Arc<dyn AdminAuthenticator>,
		uow: Arc<dyn UnitOfWork>,
		audit: Arc<dyn StreamAuditTrail>,
		clock: Arc<dyn Clock>,
	) -> Self {
		Self {
			authenticator,
			uow,
			audit,
			clock,
		}
	}

	/// Idempotente: deshabilitar un stream ya deshabilitado confirma sin
	/// registrar otro evento.
	pub async fn handle(
		&self,
		authorization: Option<&str>,
		raw_client_id: &str,
	) -> Result<(), AuditAdminError> {
		let admin = self.authenticator.authenticate(authorization).await?;
		let client_id = parse_client(raw_client_id)?;
		let now = self.clock.now();
		let mut tx = self.uow.begin().await?;
		let mut stream = tx
			.streams()
			.lock_by_client(&client_id)
			.await?
			.ok_or(AuditAdminError::StreamNotFound)?;
		if stream.disable_by_administrator(now) {
			tx.streams().save(&stream).await?;
			tx.commit().await?;
			emit(
				self.audit.as_ref(),
				StreamAuditKind::Disabled,
				AuditActor::Administrator(admin.id().clone()),
				&client_id,
				now,
			)
			.await;
		}
		Ok(())
	}
}
