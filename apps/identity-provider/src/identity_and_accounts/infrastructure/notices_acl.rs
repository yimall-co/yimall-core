//! ACL de los avisos de baja (FR-049): los casos de uso de entrada de
//! `authorization`, `authentication` y `consent-and-grants`, en proceso. Cada
//! una traduce a los tipos del contexto que recibe y acota su espera: sin
//! respuesta no hay confirmación y el relay reintenta.

use std::future::Future;
use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;

use crate::authentication::application::LoginFlow;
use crate::authentication::domain as authn;
use crate::authorization::application::RevocationNotices;
use crate::authorization::domain as authz;
use crate::consent_and_grants::application::{self as consent, LifecycleNotices};
use crate::consent_and_grants::domain::{self as consent_domain, NoticeId, NoticeSource};
use crate::identity_and_accounts::application::ports::{
	AccountNotices, PasswordChangeNotices, RemovedState,
};
use crate::identity_and_accounts::domain::AccountId;
use crate::outbox::EventId;
use crate::shared_kernel::{DomainError, Timestamp};

/// Mayor que los 2 segundos de una consulta: una cuenta puede tener muchas
/// sesiones, tokens o concesiones que cambiar.
const NOTICE_TIMEOUT: Duration = Duration::from_secs(10);

async fn bounded<E>(call: impl Future<Output = Result<(), E>>) -> Result<(), DomainError> {
	match tokio::time::timeout(NOTICE_TIMEOUT, call).await {
		Ok(Ok(())) => Ok(()),
		_ => Err(DomainError::unavailable("el aviso de baja no se confirmó")),
	}
}

fn unreadable<E>(_: E) -> DomainError {
	DomainError::unavailable("el contexto no entiende el aviso")
}

/// Revoca los tokens de la cuenta (FR-107 de `authorization`).
pub struct AuthorizationAccountNotices(Arc<RevocationNotices>);

impl AuthorizationAccountNotices {
	pub fn new(notices: Arc<RevocationNotices>) -> Self {
		Self(notices)
	}
}

#[async_trait]
impl AccountNotices for AuthorizationAccountNotices {
	async fn account_removed(
		&self,
		_: &EventId,
		sub: &AccountId,
		state: RemovedState,
	) -> Result<(), DomainError> {
		let sub = authz::Subject::parse(sub.as_str()).map_err(unreadable)?;
		let state = match state {
			RemovedState::Deactivated => authz::AccountState::Deactivated,
			RemovedState::PendingDeletion => authz::AccountState::PendingDeletion,
			RemovedState::Deleted => authz::AccountState::Deleted,
		};
		bounded(async { self.0.account_removed(&sub, state).await.map(drop) }).await
	}
}

/// Cierra las sesiones de la cuenta (FR-058 de `authentication`).
pub struct AuthenticationAccountNotices(LoginFlow);

impl AuthenticationAccountNotices {
	pub fn new(flow: LoginFlow) -> Self {
		Self(flow)
	}
}

#[async_trait]
impl AccountNotices for AuthenticationAccountNotices {
	async fn account_removed(
		&self,
		_: &EventId,
		sub: &AccountId,
		_: RemovedState,
	) -> Result<(), DomainError> {
		let sub = authn::Subject::restore(sub.as_str()).map_err(unreadable)?;
		bounded(
			self.0
				.close_sessions_of_account(&sub, authn::CloseCause::AccountRemoval, None),
		)
		.await
	}
}

/// Cierra las sesiones y avisa a la persona (FR-101 y FR-075 de
/// `authentication`).
#[async_trait]
impl PasswordChangeNotices for AuthenticationAccountNotices {
	async fn password_changed(&self, sub: &AccountId, at: Timestamp) -> Result<(), DomainError> {
		let sub = authn::Subject::restore(sub.as_str()).map_err(unreadable)?;
		bounded(
			self.0
				.close_sessions_of_account(&sub, authn::CloseCause::PasswordChange, Some(at)),
		)
		.await
	}
}

/// Elimina las concesiones de una cuenta borrada (FR-038 y FR-039 de
/// `consent-and-grants`).
pub struct ConsentAccountNotices(Arc<LifecycleNotices>);

impl ConsentAccountNotices {
	pub fn new(notices: Arc<LifecycleNotices>) -> Self {
		Self(notices)
	}
}

#[async_trait]
impl AccountNotices for ConsentAccountNotices {
	async fn account_removed(
		&self,
		event: &EventId,
		sub: &AccountId,
		state: RemovedState,
	) -> Result<(), DomainError> {
		let notice =
			NoticeId::new(NoticeSource::IdentityAndAccounts, event.as_str()).map_err(unreadable)?;
		let sub = consent_domain::Subject::parse(sub.as_str()).map_err(unreadable)?;
		let state = match state {
			RemovedState::Deactivated => consent::AccountState::Deactivated,
			RemovedState::PendingDeletion => consent::AccountState::PendingDeletion,
			RemovedState::Deleted => consent::AccountState::Deleted,
		};
		bounded(self.0.account_state_changed(&notice, &sub, state)).await
	}
}
