//! The administrator (US-009, US-011): finds and revokes grants and reads the
//! audit trail. Every query is audited **before** it is answered: if it cannot
//! be audited, nothing is handed over.

use std::sync::Arc;

use super::api_error::page_number;
use super::instant::{Bound, parse as parse_instant};
use super::ports::{
	AccessControl, AuditFilter, AuditQueries, ClientDirectory, Clock, GrantFilter, GrantQueries,
	UnitOfWork,
};
use super::revocation::revoke_grant;
use super::user_grants::present;
use super::{ApiError, GrantsPage, record};
use crate::consent_and_grants::domain::{
	Actor, AuditEvent, AuditKind, ClientId, GrantKey, RequestContext, RevocationCause, Subject,
};
use crate::shared_kernel::DomainError;

/// The parameters as they arrive.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RawGrantFilter {
	pub sub: Option<String>,
	pub client_id: Option<String>,
	pub page: Option<String>,
}

/// The parameters as they arrive. Dates: `YYYY-MM-DD` (whole day, UTC) or
/// `YYYY-MM-DDTHH:MM:SSZ`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RawAuditFilter {
	pub kind: Option<String>,
	pub sub: Option<String>,
	pub from: Option<String>,
	pub to: Option<String>,
	pub page: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AuditPage {
	pub page: u32,
	pub events: Vec<AuditEvent>,
	pub has_more: bool,
}

/// `None` if the parameter is absent; one that is present must be valid.
fn parsed<T>(
	raw: Option<&str>,
	parameter: &'static str,
	parse: impl Fn(&str) -> Option<T>,
) -> Result<Option<T>, ApiError> {
	raw.map(|raw| parse(raw).ok_or(ApiError::InvalidRequest(parameter)))
		.transpose()
}

fn subject(raw: Option<&str>) -> Result<Option<Subject>, ApiError> {
	parsed(raw, "sub", |raw| Subject::parse(raw).ok())
}

impl RawGrantFilter {
	/// FR-032: one of the two filters is required.
	fn parse(&self) -> Result<(GrantFilter, u32), ApiError> {
		let filter = GrantFilter {
			sub: subject(self.sub.as_deref())?,
			client_id: parsed(self.client_id.as_deref(), "client_id", |raw| {
				ClientId::parse(raw).ok()
			})?,
		};
		if filter == GrantFilter::default() {
			return Err(ApiError::InvalidRequest("sub or client_id"));
		}
		Ok((filter, page_number(self.page.as_deref())?))
	}
}

impl RawAuditFilter {
	fn parse(&self) -> Result<(AuditFilter, u32), ApiError> {
		let filter = AuditFilter {
			kind: parsed(self.kind.as_deref(), "type", AuditKind::parse)?,
			sub: subject(self.sub.as_deref())?,
			from: parsed(self.from.as_deref(), "from", |raw| {
				parse_instant(raw, Bound::Start)
			})?,
			to: parsed(self.to.as_deref(), "to", |raw| {
				parse_instant(raw, Bound::End)
			})?,
		};
		Ok((filter, page_number(self.page.as_deref())?))
	}
}

pub struct AdminGrantsPorts {
	pub access: Arc<dyn AccessControl>,
	pub clients: Arc<dyn ClientDirectory>,
	pub grants: Arc<dyn GrantQueries>,
	pub audit: Arc<dyn AuditQueries>,
	pub uow: Arc<dyn UnitOfWork>,
	pub clock: Arc<dyn Clock>,
}

/// Every operation authenticates before it looks at anything else.
pub struct AdminGrants {
	ports: AdminGrantsPorts,
}

impl AdminGrants {
	pub fn new(ports: AdminGrantsPorts) -> Self {
		Self { ports }
	}

	/// FR-031, FR-032.
	pub async fn list(
		&self,
		authorization: Option<&str>,
		filter: &RawGrantFilter,
		context: &RequestContext,
	) -> Result<GrantsPage, ApiError> {
		let admin = self.ports.access.administrator(authorization).await?;
		let (filter, page) = filter.parse()?;
		let found = self.ports.grants.list(&filter, page).await?;
		let presented = present(self.ports.clients.as_ref(), page, found).await?;
		self.audited(AuditEvent::grants_queried(
			admin,
			filter.sub,
			filter.client_id,
			context,
			self.ports.clock.now(),
		))
		.await?;
		Ok(presented)
	}

	/// FR-033.
	pub async fn revoke(
		&self,
		authorization: Option<&str>,
		(sub, client_id): (&str, &str),
		context: &RequestContext,
	) -> Result<(), ApiError> {
		let admin = self.ports.access.administrator(authorization).await?;
		let sub = Subject::parse(sub).map_err(|_| ApiError::NotFound)?;
		let client_id = ClientId::parse(client_id).map_err(|_| ApiError::NotFound)?;
		let revoked = revoke_grant(
			self.ports.uow.as_ref(),
			self.ports.clock.as_ref(),
			&GrantKey::new(sub, client_id),
			(RevocationCause::Administrator, Actor::Administrator(admin)),
			context,
		)
		.await?;
		revoked.then_some(()).ok_or(ApiError::NotFound)
	}

	/// FR-050. The query itself is not in what it returns.
	pub async fn audit_events(
		&self,
		authorization: Option<&str>,
		filter: &RawAuditFilter,
		context: &RequestContext,
	) -> Result<AuditPage, ApiError> {
		let admin = self.ports.access.administrator(authorization).await?;
		let (filter, page) = filter.parse()?;
		let found = self.ports.audit.search(&filter, page).await?;
		self.audited(AuditEvent::audit_queried(
			admin,
			filter.sub,
			context,
			self.ports.clock.now(),
		))
		.await?;
		Ok(AuditPage {
			page,
			events: found.items,
			has_more: found.has_more,
		})
	}

	async fn audited(&self, event: AuditEvent) -> Result<(), DomainError> {
		let mut tx = self.ports.uow.begin().await?;
		record(tx.as_mut(), &event).await?;
		tx.commit().await
	}
}
