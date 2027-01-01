//! Authentication of the administrator of `authentication` with the static token
//! `IDP_ADMIN_TOKEN`, only to set the service up: with `authorization` enabled
//! the access token of an administrator with `mfa` replaces it
//! (`administrator_acl`).

use std::fmt;

use async_trait::async_trait;
use sha2::{Digest, Sha256};

use crate::authentication::application::ports::{
	AdminAuthError, AdminAuthenticator, AdminIdentity,
};
use crate::authentication::domain::AdministratorId;
use crate::shared_kernel::{bearer_token, constant_time_eq};

/// Identifier a static token contributes as actor: a shared token has no
/// identity of its own.
pub const STATIC_ADMIN_ID: &str = "static-admin-token";

/// Provisional adapter of the `AdminAuthenticator` port.
///
/// **Documented deviation from FR-088, FR-102 and BR-033.** A static token
/// carries no `acr`, no real MFA and does not tell accounts apart: this adapter
/// never produces `InsufficientUserAuthentication`, `Forbidden` or
/// `Unavailable` (although the port models them); every failure is
/// `Unauthenticated`.
///
/// It compares the SHA-256 of the presented token with the configured one in
/// constant time. **Without a configured token it denies everything.**
pub struct StaticTokenAdminAuthenticator {
	expected: Option<Vec<u8>>,
}

impl StaticTokenAdminAuthenticator {
	/// An empty or absent `configured_token` leaves the administration API
	/// closed.
	pub fn new(configured_token: Option<&str>) -> Self {
		let expected = configured_token
			.filter(|token| !token.is_empty())
			.map(Self::digest);
		Self { expected }
	}

	fn digest(token: &str) -> Vec<u8> {
		Sha256::digest(token.as_bytes()).as_slice().to_vec()
	}
}

#[async_trait]
impl AdminAuthenticator for StaticTokenAdminAuthenticator {
	async fn authenticate(
		&self,
		authorization: Option<&str>,
	) -> Result<AdminIdentity, AdminAuthError> {
		let denied = AdminAuthError::Unauthenticated;
		let expected = self.expected.as_deref().ok_or(denied)?;
		let presented = authorization.and_then(bearer_token).ok_or(denied)?;
		if !constant_time_eq(&Self::digest(presented), expected) {
			return Err(denied);
		}
		let id = AdministratorId::parse(STATIC_ADMIN_ID).map_err(|_| denied)?;
		Ok(AdminIdentity::new(id))
	}
}

/// Prints neither the token nor its hash (NFR-007).
impl fmt::Debug for StaticTokenAdminAuthenticator {
	fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
		f.debug_struct("StaticTokenAdminAuthenticator")
			.field("configured", &self.expected.is_some())
			.finish()
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	const TOKEN: &str = "admin-token-0123456789-abcdef";

	fn authenticator() -> StaticTokenAdminAuthenticator {
		StaticTokenAdminAuthenticator::new(Some(TOKEN))
	}

	// Without a configured token everything is denied, even a plausible credential
	#[tokio::test]
	async fn without_a_configured_token_everything_is_denied() {
		for configured in [None, Some("")] {
			let acl = StaticTokenAdminAuthenticator::new(configured);
			for header in [
				None,
				Some(""),
				Some("Bearer"),
				Some(&*format!("Bearer {TOKEN}")),
			] {
				assert_eq!(
					acl.authenticate(header).await,
					Err(AdminAuthError::Unauthenticated)
				);
			}
		}
	}

	// FR-088: the configured token authenticates (case-insensitive scheme) as
	// the static administrator
	#[tokio::test]
	async fn the_configured_token_authenticates_as_the_static_administrator() {
		let acl = authenticator();
		for scheme in ["Bearer", "bearer", "BEARER"] {
			let identity = acl
				.authenticate(Some(&format!("{scheme} {TOKEN}")))
				.await
				.unwrap();
			assert_eq!(identity.id().as_str(), STATIC_ADMIN_ID, "{scheme}");
		}
	}

	// Anything else is `Unauthenticated`; never `Forbidden`, mfa or
	// `Unavailable` (documented deviation)
	#[tokio::test]
	async fn anything_else_is_unauthenticated() {
		let acl = authenticator();
		for header in [
			None,
			Some(""),
			Some("Bearer "),
			Some("Bearer other-token"),
			Some(&*format!("Basic {TOKEN}")),
			Some(TOKEN),
			Some(&*format!("Bearer {TOKEN}x")),
			Some(&*format!("Bearer {}", &TOKEN[1..])),
			Some(&*format!("Bearer {TOKEN} extra")),
		] {
			assert_eq!(
				acl.authenticate(header).await,
				Err(AdminAuthError::Unauthenticated),
				"{header:?}"
			);
		}
	}

	// NFR-007: Debug does not reveal the configured token
	#[test]
	fn debug_does_not_reveal_the_token() {
		let rendered = format!("{:?}", authenticator());
		assert!(!rendered.contains(TOKEN), "{rendered}");
		assert!(!rendered.contains("admin-token"), "{rendered}");
	}
}
