//! Tells `authorization` to revoke the tokens of each revoked grant (FR-035,
//! FR-036). The relay retries a notice that is not confirmed after one second
//! and doubles the wait up to five minutes, without limit. Delivery is at
//! least once, so the events already delivered are remembered (ADR-004): a repeat
//! could revoke the tokens of a later consent.

use std::sync::Arc;

use async_trait::async_trait;
use serde_json::Value;

use super::ports::{Clock, TokenRevocation, UnitOfWork};
use crate::consent_and_grants::domain::{
	AuditKind, Cause, ClientId, GrantKey, NoticeId, NoticeSource, RevocationCause, Subject,
};
use crate::outbox::{OutboxMessage, OutboxSubscriber, SubscriberError, SubscriberRegistry};
use crate::shared_kernel::DomainError;

const NAME: &str = "consent-and-grants.token-revocation";

pub struct TokenRevocationSubscriber {
	tokens: Arc<dyn TokenRevocation>,
	uow: Arc<dyn UnitOfWork>,
	clock: Arc<dyn Clock>,
}

impl TokenRevocationSubscriber {
	pub fn register(
		tokens: Arc<dyn TokenRevocation>,
		uow: Arc<dyn UnitOfWork>,
		clock: Arc<dyn Clock>,
		registry: SubscriberRegistry,
	) -> SubscriberRegistry {
		registry.subscribe(
			AuditKind::GrantRevoked.as_str(),
			Arc::new(Self { tokens, uow, clock }),
		)
	}
}

fn transient(_: DomainError) -> SubscriberError {
	SubscriberError::Transient("the revocation was not confirmed".to_owned())
}

fn text<'a>(payload: &'a Value, key: &str) -> Option<&'a str> {
	payload.get(key).and_then(Value::as_str)
}

fn revoked_grant(payload: &Value) -> Option<(GrantKey, RevocationCause)> {
	let sub = Subject::parse(text(payload, "sub")?).ok()?;
	let client_id = ClientId::parse(text(payload, "client_id")?).ok()?;
	let cause = match Cause::parse(text(payload, "cause")?)? {
		Cause::User => RevocationCause::User,
		Cause::Administrator => RevocationCause::Administrator,
		Cause::ClientRevoked => RevocationCause::ClientRevoked,
		Cause::AccountDeleted | Cause::TrustLevelChange => return None,
	};
	Some((GrantKey::new(sub, client_id), cause))
}

#[async_trait]
impl OutboxSubscriber for TokenRevocationSubscriber {
	fn name(&self) -> &str {
		NAME
	}

	async fn handle(&self, message: &OutboxMessage) -> Result<(), SubscriberError> {
		if message.event_type != AuditKind::GrantRevoked.as_str() {
			return Ok(());
		}
		let (grant, cause) = revoked_grant(&message.payload).ok_or_else(|| {
			SubscriberError::Permanent("a revocation without its grant or cause".to_owned())
		})?;
		let event = NoticeId::new(NoticeSource::ConsentAndGrants, message.event_id.as_str())
			.map_err(|_| SubscriberError::Permanent("an event without identifier".to_owned()))?;
		let mut tx = self.uow.begin().await.map_err(transient)?;
		if tx.notices().is_applied(&event).await.map_err(transient)? {
			return Ok(());
		}
		// No transaction is kept open while the other context answers.
		drop(tx);
		self.tokens
			.grant_revoked(&grant, cause)
			.await
			.map_err(transient)?;
		let mut tx = self.uow.begin().await.map_err(transient)?;
		tx.notices()
			.mark_applied(&event, self.clock.now())
			.await
			.map_err(transient)?;
		tx.commit().await.map_err(transient)
	}
}
