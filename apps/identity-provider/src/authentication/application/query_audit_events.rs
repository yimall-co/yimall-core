//! Query of the audit trail by the administrator, and the audit of the query
//! itself (US-013: FR-087, FR-088, BR-022, BR-028).
//!
//! FR-087 and BR-028 fix the filters (`sub`, type, date range), the order
//! (newest first) and the page size (100). The audit of the query is not asked
//! by the SPEC of this context; it follows the pattern of
//! `identity-and-accounts` (BR-025 there: «cada consulta se audita») and is
//! local only (provisional, listed as a doubt of T-07a).

use std::sync::Arc;

use thiserror::Error;

use super::audit_trail::record_alone;
use super::instant::{Bound, parse as parse_instant};
use super::ports::{
	AdminAuthError, AdminAuthenticator, AuditEventFilter, AuditEventPage, AuditQueries, Clock,
	UnitOfWork,
};
use crate::authentication::domain::{AuditKind, AuthnAuditEvent, RequestContext, Subject};
use crate::shared_kernel::DomainError;

/// A filter with an invalid format. It names the parameter, never the value.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
#[error("invalid filter: {parameter}")]
pub struct InvalidFilter {
	pub parameter: &'static str,
}

/// The filters as they arrive at the edge: unvalidated text.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RawAuditFilters {
	pub kind: Option<String>,
	pub sub: Option<String>,
	pub from: Option<String>,
	pub to: Option<String>,
	pub page: Option<String>,
}

impl RawAuditFilters {
	/// Validates every filter and the page (1 by default). A parameter that is
	/// present but empty is invalid. Dates: `YYYY-MM-DD` (whole day, UTC) or
	/// `YYYY-MM-DDTHH:MM:SSZ`.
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
				.map(|raw| Subject::restore(raw).map_err(|_| invalid("sub")))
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

/// Why the query did not run.
#[derive(Debug, Error)]
pub enum AuditQueryError {
	#[error(transparent)]
	Authentication(#[from] AdminAuthError),
	#[error(transparent)]
	InvalidFilter(#[from] InvalidFilter),
	/// Storage failure, also if the query could not be audited.
	#[error(transparent)]
	Unavailable(#[from] DomainError),
}

/// Result: the page asked for and its number.
#[derive(Debug, Clone, PartialEq)]
pub struct QueriedAuditEvents {
	pub page: u32,
	pub result: AuditEventPage,
}

/// Authenticates the administrator and, only then, validates the filters,
/// queries and **audits the query**: the event has the administrator as actor
/// and, of the filters, only the `sub`.
pub struct QueryAuthnAuditEvents {
	authenticator: Arc<dyn AdminAuthenticator>,
	queries: Arc<dyn AuditQueries>,
	unit_of_work: Arc<dyn UnitOfWork>,
	clock: Arc<dyn Clock>,
}

impl QueryAuthnAuditEvents {
	pub fn new(
		authenticator: Arc<dyn AdminAuthenticator>,
		queries: Arc<dyn AuditQueries>,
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

	/// Authentication goes first and an invalid filter is rejected without
	/// querying or auditing (there was no query). The query is audited
	/// **after** reading, so its own event is not in what it returns, and
	/// **before** answering: if it cannot be audited nothing is handed over
	/// (the edge answers 503).
	pub async fn execute(
		&self,
		authorization: Option<&str>,
		filters: &RawAuditFilters,
		context: &RequestContext,
	) -> Result<QueriedAuditEvents, AuditQueryError> {
		let admin = self.authenticator.authenticate(authorization).await?;
		let (filter, page) = filters.parse()?;
		let result = self.queries.search(&filter, page).await?;
		let event = AuthnAuditEvent::audit_queried(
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

	const SUB: &str = "7d4f0c1e-3b52-4a0e-9a53-0c4b1f5f2a01";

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
		let (filter, page) = RawAuditFilters {
			kind: Some("session_closed".into()),
			sub: Some(SUB.into()),
			from: Some("2026-12-05".into()),
			to: Some("2026-12-07T23:59:59Z".into()),
			page: Some("2".into()),
		}
		.parse()
		.unwrap();
		assert_eq!(filter.kind, Some(AuditKind::SessionClosed));
		assert_eq!(filter.subject.unwrap().as_str(), SUB);
		assert_eq!(filter.from.unwrap().epoch_secs(), 1_796_428_800);
		assert_eq!(filter.to.unwrap().epoch_secs(), 1_796_601_600 + 86_399);
		assert_eq!(page, 2);
	}

	// FR-088: a malformed filter is named, never echoed
	#[test]
	fn each_invalid_filter_is_rejected_by_name_and_never_echoed() {
		let with = |f: fn(&mut RawAuditFilters)| {
			let mut filters = raw();
			f(&mut filters);
			filters
		};
		let cases = [
			(with(|f| f.kind = Some("nope".into())), "type"),
			(with(|f| f.kind = Some("session_created".into())), "type"),
			(with(|f| f.sub = Some(String::new())), "sub"),
			(with(|f| f.sub = Some("secreto-pii".into())), "sub"),
			(with(|f| f.from = Some("ayer".into())), "from"),
			(with(|f| f.to = Some("2026-02-30".into())), "to"),
			(with(|f| f.page = Some("0".into())), "page"),
			(with(|f| f.page = Some("+1".into())), "page"),
			(with(|f| f.page = Some(String::new())), "page"),
		];
		for (filters, parameter) in cases {
			let error = filters.parse().unwrap_err();
			assert_eq!(error, InvalidFilter { parameter });
			assert!(!error.to_string().contains("secreto-pii"));
		}
	}
}
