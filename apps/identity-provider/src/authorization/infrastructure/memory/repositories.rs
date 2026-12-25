//! Write repositories over the staged state of a transaction. Events are not
//! storage: the stored copies carry none.

use async_trait::async_trait;

use super::store::MemoryTransaction;
use crate::authorization::domain::{
	AccessToken, AccessTokenRepository, AttemptKey, AuditEvent, AuditRepository, AuthorizationCode,
	AuthorizationCodeRepository, CodeHash, FamilyId, Jti, LogoutRequest, LogoutRequestRepository,
	PendingAuthorizationRequest, PendingRequestHash, PendingRequestRepository, RefreshFamily,
	RefreshFamilyRepository, RefreshTokenHash, RevocationScope, TokenAttemptRepository,
	TokenAttempts, UsedAssertion, UsedAssertionRepository,
};
use crate::shared_kernel::{DomainError, Timestamp};

fn insert<T>(items: &mut Vec<T>, item: T, same: impl Fn(&T) -> bool) -> Result<(), DomainError> {
	if items.iter().any(same) {
		return Err(DomainError::conflict("the record already exists"));
	}
	items.push(item);
	Ok(())
}

fn replace<T>(items: &mut [T], item: T, same: impl Fn(&T) -> bool) -> Result<(), DomainError> {
	let slot = items
		.iter_mut()
		.find(|stored| same(stored))
		.ok_or_else(|| DomainError::not_found("the record does not exist"))?;
	*slot = item;
	Ok(())
}

fn stored_token(token: &AccessToken) -> AccessToken {
	let mut copy = token.clone();
	copy.pull_events();
	copy
}

fn stored_family(family: &RefreshFamily) -> RefreshFamily {
	let mut copy = family.clone();
	copy.pull_events();
	copy
}

#[async_trait]
impl PendingRequestRepository for MemoryTransaction {
	async fn insert(&mut self, request: &PendingAuthorizationRequest) -> Result<(), DomainError> {
		insert(&mut self.staged.pending_requests, request.clone(), |r| {
			r.data().id == request.data().id
		})
	}

	async fn find_for_update(
		&mut self,
		id: &PendingRequestHash,
	) -> Result<Option<PendingAuthorizationRequest>, DomainError> {
		Ok(self
			.staged
			.pending_requests
			.iter()
			.find(|r| &r.data().id == id)
			.cloned())
	}

	async fn save(&mut self, request: &PendingAuthorizationRequest) -> Result<(), DomainError> {
		replace(&mut self.staged.pending_requests, request.clone(), |r| {
			r.data().id == request.data().id
		})
	}
}

#[async_trait]
impl LogoutRequestRepository for MemoryTransaction {
	async fn insert(&mut self, request: &LogoutRequest) -> Result<(), DomainError> {
		insert(&mut self.staged.logout_requests, request.clone(), |r| {
			r.data().id == request.data().id
		})
	}

	async fn find_for_update(
		&mut self,
		id: &PendingRequestHash,
	) -> Result<Option<LogoutRequest>, DomainError> {
		Ok(self
			.staged
			.logout_requests
			.iter()
			.find(|r| &r.data().id == id)
			.cloned())
	}

	async fn save(&mut self, request: &LogoutRequest) -> Result<(), DomainError> {
		replace(&mut self.staged.logout_requests, request.clone(), |r| {
			r.data().id == request.data().id
		})
	}
}

#[async_trait]
impl AuthorizationCodeRepository for MemoryTransaction {
	async fn insert(&mut self, code: &AuthorizationCode) -> Result<(), DomainError> {
		insert(&mut self.staged.codes, code.clone(), |c| {
			c.data().hash == code.data().hash
		})
	}

	async fn find_for_update(
		&mut self,
		hash: &CodeHash,
	) -> Result<Option<AuthorizationCode>, DomainError> {
		Ok(self
			.staged
			.codes
			.iter()
			.find(|c| &c.data().hash == hash)
			.cloned())
	}

	async fn find_redeemable_for_update(
		&mut self,
		scope: &RevocationScope,
		now: Timestamp,
	) -> Result<Vec<AuthorizationCode>, DomainError> {
		Ok(self
			.staged
			.codes
			.iter()
			.filter(|c| {
				let data = c.data();
				data.redeemed_at.is_none()
					&& data.revocation.is_none()
					&& now.is_before(data.expires_at)
					&& scope.covers(c.links())
			})
			.cloned()
			.collect())
	}

	async fn save(&mut self, code: &AuthorizationCode) -> Result<(), DomainError> {
		replace(&mut self.staged.codes, code.clone(), |c| {
			c.data().hash == code.data().hash
		})
	}
}

#[async_trait]
impl AccessTokenRepository for MemoryTransaction {
	async fn insert(&mut self, token: &AccessToken) -> Result<(), DomainError> {
		insert(&mut self.staged.access_tokens, stored_token(token), |t| {
			t.data().token.jti == token.data().token.jti
		})
	}

	async fn find_for_update(&mut self, jti: &Jti) -> Result<Option<AccessToken>, DomainError> {
		Ok(self
			.staged
			.access_tokens
			.iter()
			.find(|t| &t.data().token.jti == jti)
			.cloned())
	}

	async fn find_active_for_update(
		&mut self,
		scope: &RevocationScope,
		now: Timestamp,
	) -> Result<Vec<AccessToken>, DomainError> {
		Ok(self
			.staged
			.access_tokens
			.iter()
			.filter(|t| t.is_active(now, None) && scope.covers(t.links()))
			.cloned()
			.collect())
	}

	async fn save(&mut self, token: &AccessToken) -> Result<(), DomainError> {
		replace(&mut self.staged.access_tokens, stored_token(token), |t| {
			t.data().token.jti == token.data().token.jti
		})
	}
}

#[async_trait]
impl RefreshFamilyRepository for MemoryTransaction {
	async fn insert(&mut self, family: &RefreshFamily) -> Result<(), DomainError> {
		let data = &family.data().family;
		insert(&mut self.staged.families, stored_family(family), |f| {
			f.data().family.id == data.id
		})?;
		self.staged
			.token_hashes
			.push((data.token.clone(), data.id.clone()));
		Ok(())
	}

	async fn find_for_update(
		&mut self,
		id: &FamilyId,
	) -> Result<Option<RefreshFamily>, DomainError> {
		Ok(self
			.staged
			.families
			.iter()
			.find(|f| &f.data().family.id == id)
			.cloned())
	}

	async fn find_by_token_for_update(
		&mut self,
		hash: &RefreshTokenHash,
	) -> Result<Option<RefreshFamily>, DomainError> {
		let Some(id) = self
			.staged
			.token_hashes
			.iter()
			.find(|(stored, _)| stored == hash)
			.map(|(_, id)| id.clone())
		else {
			return Ok(None);
		};
		RefreshFamilyRepository::find_for_update(self, &id).await
	}

	async fn find_active_for_update(
		&mut self,
		scope: &RevocationScope,
		now: Timestamp,
	) -> Result<Vec<RefreshFamily>, DomainError> {
		Ok(self
			.staged
			.families
			.iter()
			.filter(|f| f.is_active(now, None) && scope.covers(f.links()))
			.cloned()
			.collect())
	}

	async fn save(&mut self, family: &RefreshFamily) -> Result<(), DomainError> {
		let data = &family.data().family;
		replace(&mut self.staged.families, stored_family(family), |f| {
			f.data().family.id == data.id
		})?;
		if !self
			.staged
			.token_hashes
			.iter()
			.any(|(hash, _)| hash == &data.token)
		{
			self.staged
				.token_hashes
				.push((data.token.clone(), data.id.clone()));
		}
		Ok(())
	}
}

#[async_trait]
impl UsedAssertionRepository for MemoryTransaction {
	async fn record_if_new(
		&mut self,
		assertion: &UsedAssertion,
		now: Timestamp,
	) -> Result<bool, DomainError> {
		let same = |a: &UsedAssertion| {
			a.client_id() == assertion.client_id() && a.jti() == assertion.jti()
		};
		if self
			.staged
			.assertions
			.iter()
			.any(|a| same(a) && now.is_before(a.expires_at()))
		{
			return Ok(false);
		}
		self.staged.assertions.retain(|a| !same(a));
		self.staged.assertions.push(assertion.clone());
		Ok(true)
	}
}

#[async_trait]
impl TokenAttemptRepository for MemoryTransaction {
	async fn find_for_update(&mut self, key: &AttemptKey) -> Result<TokenAttempts, DomainError> {
		Ok(self
			.staged
			.attempts
			.iter()
			.find(|a| a.key() == key)
			.cloned()
			.unwrap_or_else(|| TokenAttempts::new(key.clone())))
	}

	async fn save(&mut self, attempts: &TokenAttempts) -> Result<(), DomainError> {
		self.staged.attempts.retain(|a| a.key() != attempts.key());
		self.staged.attempts.push(attempts.clone());
		Ok(())
	}
}

#[async_trait]
impl AuditRepository for MemoryTransaction {
	async fn append(&mut self, event: &AuditEvent) -> Result<(), DomainError> {
		self.staged.audit.push(event.clone());
		Ok(())
	}
}
