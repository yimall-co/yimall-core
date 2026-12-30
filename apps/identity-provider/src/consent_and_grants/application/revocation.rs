//! Revoking one grant (FR-035): it is deleted, audited and announced in one
//! transaction. The tokens are revoked when the event is delivered.

use super::audit_trail::record_changes;
use super::ports::{Clock, UnitOfWork};
use crate::consent_and_grants::domain::{Actor, GrantKey, RequestContext, RevocationCause};
use crate::shared_kernel::DomainError;

/// `false` if there is no such grant.
pub(super) async fn revoke_grant(
	uow: &dyn UnitOfWork,
	clock: &dyn Clock,
	key: &GrantKey,
	(cause, actor): (RevocationCause, Actor),
	context: &RequestContext,
) -> Result<bool, DomainError> {
	let mut tx = uow.begin().await?;
	let Some(mut grant) = tx.grants().find_for_update(key).await? else {
		return Ok(false);
	};
	grant.revoke(cause, clock.now());
	tx.grants().delete(key).await?;
	record_changes(tx.as_mut(), &mut grant, &actor, context).await?;
	tx.commit().await?;
	Ok(true)
}
