//! Administration of tokens (US-020: FR-110 to FR-114, FR-118, FR-124,
//! FR-130).
//!
//! The caller presents an access token of this Identity Provider. The SPEC
//! names no audience or scope for this API: the token must be directed to the
//! issuer (as for userinfo, FR-081), so one handed to a resource server
//! without `openid` cannot be replayed here; no scope is asked for.

use std::collections::HashMap;
use std::sync::Arc;

use super::ports::{
	ADMIN_PAGE_SIZE, AdministratorDirectory, AdministratorStatus, ClientDirectory, Clock,
	RegisteredClient, TokenQueries, TokenSummary, UnitOfWork,
};
use super::revocation::revoke_all;
use super::{Introspection, record};
use crate::authorization::domain::{
	AdminOperation, AuditContext, AuditEvent, AuditFact, ClientId, RevocationCause,
	RevocationScope, Subject, TokenFilter, TokenKind, TokenSubject,
};
use crate::shared_kernel::{DomainError, Timestamp};

/// The filter as received: exactly one of the two must be there.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RawTokenFilter {
	pub client_id: Option<String>,
	pub sub: Option<String>,
}

/// One request of the API. The filter is validated only after the caller.
#[derive(Clone)]
pub struct AdminRequest {
	/// The raw `Authorization` header.
	pub authorization: Option<String>,
	/// `None`: the request is malformed.
	pub filter: Option<RawTokenFilter>,
	pub context: AuditContext,
}

impl std::fmt::Debug for AdminRequest {
	fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
		f.debug_struct("AdminRequest")
			.field(
				"authorization",
				&self.authorization.as_ref().map(|_| "<redacted>"),
			)
			.field("filter", &self.filter)
			.finish_non_exhaustive()
	}
}

/// BR-019.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AdminError {
	Unauthenticated,
	/// 401 `insufficient_user_authentication` (FR-130).
	MfaRequired,
	Forbidden,
	InvalidRequest,
	NotFound,
	Unavailable,
}

/// FR-120: without a dependency nothing is done.
impl From<DomainError> for AdminError {
	fn from(_: DomainError) -> Self {
		// Without the detail: it could carry data of a dependency.
		eprintln!("identity-provider: authorization: token administration unavailable");
		Self::Unavailable
	}
}

/// A page of active tokens and families (FR-112, FR-124).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AdminPage {
	pub items: Vec<TokenSummary>,
	pub page: u32,
	pub next_page: Option<u32>,
}

pub struct TokenAdministrationPorts {
	pub introspection: Arc<Introspection>,
	pub administrators: Arc<dyn AdministratorDirectory>,
	pub clients: Arc<dyn ClientDirectory>,
	pub tokens: Arc<dyn TokenQueries>,
	pub uow: Arc<dyn UnitOfWork>,
	pub clock: Arc<dyn Clock>,
}

pub struct TokenAdministration {
	ports: TokenAdministrationPorts,
}

impl TokenAdministration {
	pub fn new(ports: TokenAdministrationPorts) -> Self {
		Self { ports }
	}

	/// FR-110, FR-111: in order, the caller, the request, the client. Returns
	/// how many access tokens and families were revoked.
	pub async fn revoke(&self, request: AdminRequest) -> Result<usize, AdminError> {
		let administrator = self.authorize(request.authorization.as_deref()).await?;
		let filter = parse_filter(request.filter)?;
		if let TokenFilter::Client(client) = &filter {
			self.known_client(client).await?;
		}
		let scope = match &filter {
			TokenFilter::Client(client) => RevocationScope::Client(client.clone()),
			TokenFilter::User(sub) => RevocationScope::User(sub.clone()),
		};
		let now = self.ports.clock.now();
		let mut tx = self.ports.uow.begin().await?;
		// Before any row lock (decision D-13).
		tx.lock_revocation(&scope).await?;
		let operation = operation(
			administrator,
			AdminOperation::Revoke,
			filter,
			now,
			&request.context,
		);
		record(tx.as_mut(), &operation).await?;
		let revoked = revoke_all(
			tx.as_mut(),
			&scope,
			RevocationCause::Administrator,
			now,
			&request.context,
		)
		.await?;
		tx.commit().await?;
		// ID tokens are recorded along with their access token (D-11): they
		// are not tokens of their own to count.
		Ok(revoked
			.iter()
			.filter(|token| token.kind != TokenKind::Id)
			.count())
	}

	/// FR-112, FR-124. `page` starts at 1; `None` is the first. The query is
	/// audited before anything is answered.
	pub async fn active_tokens(
		&self,
		request: AdminRequest,
		page: Option<String>,
	) -> Result<AdminPage, AdminError> {
		let administrator = self.authorize(request.authorization.as_deref()).await?;
		let filter = parse_filter(request.filter)?;
		let page = match page {
			Some(raw) => raw
				.parse::<u32>()
				.ok()
				.filter(|page| *page > 0)
				.ok_or(AdminError::InvalidRequest)?,
			None => 1,
		};
		if let TokenFilter::Client(client) = &filter {
			self.known_client(client).await?;
		}
		let now = self.ports.clock.now();
		let found = self.usable_page(&filter, page, now).await?;
		let mut tx = self.ports.uow.begin().await?;
		let operation = operation(
			administrator,
			AdminOperation::Query,
			filter,
			now,
			&request.context,
		);
		record(tx.as_mut(), &operation).await?;
		tx.commit().await?;
		Ok(found)
	}

	/// FR-114, FR-130: the administrator behind the `Authorization` header.
	async fn authorize(&self, authorization: Option<&str>) -> Result<Subject, AdminError> {
		let token = authorization
			.and_then(|header| header.split_once(' '))
			.filter(|(scheme, _)| scheme.eq_ignore_ascii_case("bearer"))
			.map(|(_, token)| token.trim())
			.ok_or(AdminError::Unauthenticated)?;
		let active = self
			.ports
			.introspection
			.internal(token)
			.await?
			.ok_or(AdminError::Unauthenticated)?;
		// A client on its own is authenticated and is nobody's account.
		let TokenSubject::User(sub) = active.subject else {
			return Err(AdminError::Forbidden);
		};
		if !active.audience.contains(&active.issuer) {
			return Err(AdminError::Unauthenticated);
		}
		let acr = active.acr.ok_or(AdminError::Unauthenticated)?;
		match self.ports.administrators.check(&sub, acr).await? {
			AdministratorStatus::Administrator => Ok(sub),
			AdministratorStatus::MfaRequired => Err(AdminError::MfaRequired),
			AdministratorStatus::NotAdministrator => Err(AdminError::Forbidden),
		}
	}

	/// FR-113: a suspended or revoked client is still known.
	async fn known_client(&self, client: &ClientId) -> Result<(), AdminError> {
		let found = self.ports.clients.find(client.as_str()).await?;
		found.map(drop).ok_or(AdminError::NotFound)
	}

	/// The page over what is still usable: what a client that is not active
	/// holds, or what was issued up to its suspension mark, counts as revoked
	/// (FR-097, decision D-05) although its record does not say so yet. The
	/// state of the account is left to its notice (FR-107): asking for it is
	/// audited by its owner, once per account.
	async fn usable_page(
		&self,
		filter: &TokenFilter,
		page: u32,
		now: Timestamp,
	) -> Result<AdminPage, AdminError> {
		let skip = usize::try_from(page - 1)
			.unwrap_or(usize::MAX)
			.saturating_mul(ADMIN_PAGE_SIZE);
		// One more than the page tells whether another one follows.
		let wanted = skip.saturating_add(ADMIN_PAGE_SIZE).saturating_add(1);
		let mut clients = HashMap::<ClientId, Option<RegisteredClient>>::new();
		let mut usable = Vec::new();
		let mut source = 1;
		while usable.len() < wanted {
			let items = self
				.ports
				.tokens
				.active_tokens(filter, source, now)
				.await?
				.items;
			let last = items.len() < ADMIN_PAGE_SIZE;
			for token in items {
				if !clients.contains_key(&token.client_id) {
					let client = self.ports.clients.find(token.client_id.as_str()).await?;
					clients.insert(token.client_id.clone(), client);
				}
				let alive = clients[&token.client_id].as_ref().is_some_and(|client| {
					client.is_active()
						&& client
							.tokens_invalid_before
							.is_none_or(|mark| token.issued_at.is_after(mark))
				});
				if alive {
					usable.push(token);
				}
			}
			if last {
				break;
			}
			source += 1;
		}
		let next_page = (usable.len() >= wanted).then(|| page.saturating_add(1));
		Ok(AdminPage {
			items: usable
				.into_iter()
				.skip(skip)
				.take(ADMIN_PAGE_SIZE)
				.collect(),
			page,
			next_page,
		})
	}
}

/// Exactly one of `client_id` and `sub`, well formed.
fn parse_filter(raw: Option<RawTokenFilter>) -> Result<TokenFilter, AdminError> {
	let invalid = |_| AdminError::InvalidRequest;
	match raw.ok_or(AdminError::InvalidRequest)? {
		RawTokenFilter {
			client_id: Some(client),
			sub: None,
		} => ClientId::parse(&client)
			.map(TokenFilter::Client)
			.map_err(invalid),
		RawTokenFilter {
			client_id: None,
			sub: Some(sub),
		} => Subject::parse(&sub).map(TokenFilter::User).map_err(invalid),
		_ => Err(AdminError::InvalidRequest),
	}
}

/// FR-118.
fn operation(
	administrator: Subject,
	operation: AdminOperation,
	filter: TokenFilter,
	now: Timestamp,
	context: &AuditContext,
) -> AuditEvent {
	let fact = AuditFact::AdministratorOperation {
		administrator: administrator.as_str().to_owned(),
		operation,
		filter,
	};
	AuditEvent::new(fact, now, context)
}
