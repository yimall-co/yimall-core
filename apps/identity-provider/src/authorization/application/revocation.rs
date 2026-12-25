//! Revocation of everything a scope reaches, in the open transaction
//! (FR-116, FR-139, decision D-14).

use super::audit_trail::record;
use super::ports::Transaction;
use crate::authorization::domain::{
	AccessToken, AuditContext, AuditEvent, Jti, RevocationCause, RevocationScope, RevokedToken,
	TokenEvent, TokenKind,
};
use crate::shared_kernel::{DomainError, Timestamp};

/// Closes the redeemable codes, then revokes the refresh families and then the
/// access tokens of `scope` (the lock order of decision D-14), and records one
/// revocation event per user, with its outbox message.
///
/// The caller takes [`Transaction::lock_revocation`] first for a bulk scope,
/// and commits even if it answers an error. Returns how many were revoked, ID
/// tokens included.
pub async fn revoke_scope(
	tx: &mut dyn Transaction,
	scope: &RevocationScope,
	cause: RevocationCause,
	now: Timestamp,
	context: &AuditContext,
) -> Result<usize, DomainError> {
	let revoked = revoke_all(tx, scope, cause, now, context).await?;
	Ok(revoked.len())
}

/// [`revoke_scope`], answering what it revoked.
pub(super) async fn revoke_all(
	tx: &mut dyn Transaction,
	scope: &RevocationScope,
	cause: RevocationCause,
	now: Timestamp,
	context: &AuditContext,
) -> Result<Vec<RevokedToken>, DomainError> {
	for mut code in tx.codes().find_redeemable_for_update(scope, now).await? {
		if code.revoke(cause, now) {
			tx.codes().save(&code).await?;
		}
	}
	let mut revoked = Vec::new();
	for mut family in tx
		.refresh_families()
		.find_active_for_update(scope, now)
		.await?
	{
		if family.revoke(cause, now) {
			tx.refresh_families().save(&family).await?;
			collect(&mut revoked, family.pull_events());
		}
	}
	for mut token in tx
		.access_tokens()
		.find_active_for_update(scope, now)
		.await?
	{
		if token.revoke(cause, now) {
			tx.access_tokens().save(&token).await?;
			collect(&mut revoked, token.pull_events());
			revoked.extend(id_token_of(&token, cause, now));
		}
	}
	for event in AuditEvent::revocations(revoked.clone(), context) {
		record(tx, &event).await?;
	}
	Ok(revoked)
}

/// Revokes one access token, and records the `jti` of the ID token issued
/// with it, in the open transaction (FR-090). `false` if there was nothing to
/// revoke (FR-091).
pub async fn revoke_access_token(
	tx: &mut dyn Transaction,
	jti: &Jti,
	cause: RevocationCause,
	now: Timestamp,
	context: &AuditContext,
) -> Result<bool, DomainError> {
	let Some(mut token) = tx.access_tokens().find_for_update(jti).await? else {
		return Ok(false);
	};
	if !token.revoke(cause, now) {
		return Ok(false);
	}
	tx.access_tokens().save(&token).await?;
	let mut revoked = Vec::new();
	collect(&mut revoked, token.pull_events());
	revoked.extend(id_token_of(&token, cause, now));
	for event in AuditEvent::revocations(revoked, context) {
		record(tx, &event).await?;
	}
	Ok(true)
}

fn collect(revoked: &mut Vec<RevokedToken>, events: Vec<TokenEvent>) {
	revoked.extend(events.into_iter().filter_map(|event| match event {
		TokenEvent::Revoked(token) => Some(token),
		TokenEvent::Issued(_) => None,
	}));
}

/// An ID token cannot be taken back from its client: its `jti` is recorded as
/// revoked along with the access token it was issued with (decision D-11).
fn id_token_of(
	token: &AccessToken,
	cause: RevocationCause,
	now: Timestamp,
) -> Option<RevokedToken> {
	let data = &token.data().token;
	Some(RevokedToken {
		kind: TokenKind::Id,
		identifier: data.id_token_jti.as_ref()?.as_str().to_owned(),
		client_id: data.client_id.clone(),
		sub: data.subject.user().cloned(),
		cause,
		at: now,
	})
}
