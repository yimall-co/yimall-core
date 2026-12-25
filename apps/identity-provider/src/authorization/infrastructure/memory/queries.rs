//! Reads over the committed state, without the transaction lock.

use async_trait::async_trait;

use super::store::{InMemoryStore, State};
use crate::authorization::application::ports::{
	ADMIN_PAGE_SIZE, CodeOwner, CodeQueries, PendingRequestQueries, TokenAttemptQueries, TokenPage,
	TokenQueries, TokenSummary,
};
use crate::authorization::domain::{
	AccessToken, AttemptKey, ClientId, CodeHash, Jti, LogoutRequest, PendingAuthorizationRequest,
	PendingRequestHash, RefreshFamily, RefreshTokenHash, Subject, TokenFilter, TokenKind,
};
use crate::shared_kernel::{DomainError, Timestamp};

/// Every active token and family, newest first.
fn active(state: &State, now: Timestamp) -> Vec<TokenSummary> {
	let access = state
		.access_tokens
		.iter()
		.filter(|t| t.is_active(now, None))
		.map(|t| {
			let data = t.data();
			TokenSummary {
				identifier: data.token.jti.as_str().to_owned(),
				kind: TokenKind::Access,
				client_id: data.token.client_id.clone(),
				sub: data.token.subject.as_str().to_owned(),
				scopes: data.token.scopes.clone(),
				audience: data.token.audience.values().to_vec(),
				issued_at: data.issued_at,
				expires_at: data.expires_at,
			}
		});
	let families = state
		.families
		.iter()
		.filter(|f| f.is_active(now, None))
		.map(|f| {
			let data = f.data();
			TokenSummary {
				identifier: data.family.id.as_str().to_owned(),
				kind: TokenKind::Refresh,
				client_id: data.family.client_id.clone(),
				sub: data.family.authentication.sub.as_str().to_owned(),
				scopes: data.family.scopes.clone(),
				audience: data.family.resources.to_strings(),
				issued_at: data.created_at,
				expires_at: data.expires_at,
			}
		});
	let mut all: Vec<TokenSummary> = access.chain(families).collect();
	all.sort_by(|a, b| {
		b.issued_at
			.cmp(&a.issued_at)
			.then_with(|| a.identifier.cmp(&b.identifier))
	});
	all
}

fn distinct(clients: impl Iterator<Item = ClientId>) -> Vec<ClientId> {
	let mut all: Vec<ClientId> = clients.collect();
	all.sort();
	all.dedup();
	all
}

#[async_trait]
impl TokenQueries for InMemoryStore {
	async fn access_token(&self, jti: &Jti) -> Result<Option<AccessToken>, DomainError> {
		Ok(self
			.state()?
			.access_tokens
			.iter()
			.find(|t| &t.data().token.jti == jti)
			.cloned())
	}

	async fn family_of_token(
		&self,
		hash: &RefreshTokenHash,
	) -> Result<Option<RefreshFamily>, DomainError> {
		let state = self.state()?;
		let id = state
			.token_hashes
			.iter()
			.find(|(stored, _)| stored == hash)
			.map(|(_, id)| id);
		Ok(state
			.families
			.iter()
			.find(|f| Some(&f.data().family.id) == id)
			.cloned())
	}

	async fn active_tokens(
		&self,
		filter: &TokenFilter,
		page: u32,
		now: Timestamp,
	) -> Result<TokenPage, DomainError> {
		let state = self.state()?;
		let mut found = active(&state, now);
		found.retain(|token| match filter {
			TokenFilter::Client(client) => &token.client_id == client,
			TokenFilter::User(sub) => token.sub == sub.as_str(),
		});
		let total = found.len();
		let skip = usize::try_from(page.saturating_sub(1))
			.unwrap_or(usize::MAX)
			.saturating_mul(ADMIN_PAGE_SIZE);
		Ok(TokenPage {
			items: found.into_iter().skip(skip).take(ADMIN_PAGE_SIZE).collect(),
			total,
		})
	}

	async fn active_client_ids(
		&self,
		sub: &Subject,
		now: Timestamp,
	) -> Result<Vec<ClientId>, DomainError> {
		let state = self.state()?;
		Ok(distinct(
			active(&state, now)
				.into_iter()
				.filter(|token| token.sub == sub.as_str())
				.map(|token| token.client_id),
		))
	}

	async fn clients_with_active_tokens(
		&self,
		now: Timestamp,
	) -> Result<Vec<ClientId>, DomainError> {
		let state = self.state()?;
		Ok(distinct(
			active(&state, now).into_iter().map(|token| token.client_id),
		))
	}
}

#[async_trait]
impl PendingRequestQueries for InMemoryStore {
	async fn open_request(
		&self,
		id: &PendingRequestHash,
		now: Timestamp,
	) -> Result<Option<PendingAuthorizationRequest>, DomainError> {
		Ok(self
			.state()?
			.pending_requests
			.iter()
			.find(|r| &r.data().id == id && r.is_alive_at(now) && r.data().completed_at.is_none())
			.cloned())
	}

	async fn open_logout(
		&self,
		id: &PendingRequestHash,
		now: Timestamp,
	) -> Result<Option<LogoutRequest>, DomainError> {
		Ok(self
			.state()?
			.logout_requests
			.iter()
			.find(|r| &r.data().id == id && r.is_open_at(now))
			.cloned())
	}
}

#[async_trait]
impl TokenAttemptQueries for InMemoryStore {
	async fn retry_after(
		&self,
		key: &AttemptKey,
		now: Timestamp,
	) -> Result<Option<i64>, DomainError> {
		Ok(self
			.state()?
			.attempts
			.iter()
			.find(|a| a.key() == key)
			.and_then(|a| a.retry_after(now)))
	}
}

#[async_trait]
impl CodeQueries for InMemoryStore {
	async fn code_owner(&self, hash: &CodeHash) -> Result<Option<CodeOwner>, DomainError> {
		Ok(self
			.state()?
			.codes
			.iter()
			.find(|c| &c.data().hash == hash)
			.map(|c| {
				let data = c.data();
				CodeOwner {
					client_id: data.client_id.clone(),
					sub: data.authentication.sub.clone(),
					sid: data.authentication.sid.clone(),
				}
			}))
	}
}
