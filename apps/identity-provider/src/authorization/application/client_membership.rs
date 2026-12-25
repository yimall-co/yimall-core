//! Which clients hold something active of a user (FR-141), for
//! `audit-and-security`.

use std::collections::BTreeMap;
use std::sync::Arc;

use super::ports::{ADMIN_PAGE_SIZE, ClientDirectory, Clock, TokenQueries};
use crate::authorization::domain::{ClientId, Subject, TokenFilter};
use crate::shared_kernel::{DomainError, Timestamp};

pub struct ClientMembership {
	tokens: Arc<dyn TokenQueries>,
	clients: Arc<dyn ClientDirectory>,
	clock: Arc<dyn Clock>,
}

impl ClientMembership {
	pub fn new(
		tokens: Arc<dyn TokenQueries>,
		clients: Arc<dyn ClientDirectory>,
		clock: Arc<dyn Clock>,
	) -> Self {
		Self {
			tokens,
			clients,
			clock,
		}
	}

	/// Each distinct `client_id`, sorted. An error means the answer is unknown.
	pub async fn clients_of(&self, sub: &Subject) -> Result<Vec<ClientId>, DomainError> {
		let now = self.clock.now();
		let filter = TokenFilter::User(sub.clone());
		// The newest of each client: enough to tell a suspension mark apart.
		let mut newest = BTreeMap::<ClientId, Timestamp>::new();
		for page in 1.. {
			let items = self.tokens.active_tokens(&filter, page, now).await?.items;
			let last = items.len() < ADMIN_PAGE_SIZE;
			for token in items {
				let at = newest.entry(token.client_id).or_insert(token.issued_at);
				*at = (*at).max(token.issued_at);
			}
			if last {
				break;
			}
		}
		let mut found = Vec::new();
		for (client_id, issued_at) in newest {
			// What a client that is not active holds counts as revoked, as
			// does what was issued up to its suspension mark (D-05).
			let usable = self
				.clients
				.find(client_id.as_str())
				.await?
				.is_some_and(|client| {
					client.is_active()
						&& client
							.tokens_invalid_before
							.is_none_or(|mark| issued_at.is_after(mark))
				});
			if usable {
				found.push(client_id);
			}
		}
		Ok(found)
	}
}
