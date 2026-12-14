//! Consultas de lectura para otros contextos: cuenta por `sub` (US-013,
//! FR-046, FR-048) y comprobación de administrador (US-017, FR-062,
//! FR-095). Solo leen el estado confirmado: no bloquean filas; la única
//! escritura es la transacción mínima que audita la consulta de cuenta.

use std::sync::Arc;

use super::audit_trail::record_best_effort;
use super::ports::{AccountQuery, AccountView, AdministratorQuery, Clock, UnitOfWork};
use crate::identity_and_accounts::domain::{
	AccountAuditEvent, AccountId, AdministratorCheck, AuditActor, AuditKind, AuthenticationLevel,
	RequestContext,
};
use crate::shared_kernel::DomainError;

/// Estado y claims de una cuenta para `authorization`.
///
/// Cada consulta que devuelve una cuenta se audita y publica como
/// `account_queried` (actor `authorization`, FR-073) en una transacción
/// mínima; si falla, la consulta responde igual (no se niega una lectura por
/// un fallo de auditoría).
#[derive(Clone)]
pub struct QueryAccount {
	accounts: Arc<dyn AccountQuery>,
	unit_of_work: Arc<dyn UnitOfWork>,
	clock: Arc<dyn Clock>,
}

/// Contexto que consulta: el actor de la auditoría (FR-105).
const CALLER: &str = "authorization";

impl QueryAccount {
	pub fn new(
		accounts: Arc<dyn AccountQuery>,
		unit_of_work: Arc<dyn UnitOfWork>,
		clock: Arc<dyn Clock>,
	) -> Self {
		Self {
			accounts,
			unit_of_work,
			clock,
		}
	}

	/// `None` significa «no existe una cuenta activa, sin claims» (FR-048):
	/// `sub` desconocido, cuenta `borrada` y también `pendiente` (aún no es
	/// una cuenta usable; decisión menor de T-03, anotada como duda). La
	/// desactivada y la `en borrado` se devuelven con su estado y sus
	/// claims, para que `authorization` decida (BR-019).
	pub async fn execute(&self, sub: &AccountId) -> Result<Option<AccountView>, DomainError> {
		self.execute_with_context(sub, &RequestContext::none())
			.await
	}

	/// Como [`QueryAccount::execute`], con la IP y el navegador que el
	/// llamador conozca (van a la auditoría).
	pub async fn execute_with_context(
		&self,
		sub: &AccountId,
		context: &RequestContext,
	) -> Result<Option<AccountView>, DomainError> {
		let view = self
			.accounts
			.find_by_sub(sub)
			.await?
			.filter(|view| view.state.is_visible_to_authorization());
		if view.is_some() {
			let event = AccountAuditEvent::of_account(
				AuditKind::AccountQueried,
				sub.clone(),
				AuditActor::Context(CALLER.to_owned()),
				context,
				self.clock.now(),
			);
			record_best_effort(&self.unit_of_work, event).await;
		}
		Ok(view)
	}
}

/// ¿Quien presenta este `sub` es administrador? (US-017).
///
/// La validez y la caducidad del access token y la lectura de su `acr` son
/// de quien lo emitió (`authorization`/`authentication`): aquí llegan ya el
/// `sub` y el nivel de autenticación. El rol se consulta en cada solicitud,
/// así que retirarlo surte efecto con tokens vigentes (FR-062).
#[derive(Clone)]
pub struct CheckAdministrator {
	administrators: Arc<dyn AdministratorQuery>,
}

impl CheckAdministrator {
	pub fn new(administrators: Arc<dyn AdministratorQuery>) -> Self {
		Self { administrators }
	}

	pub async fn execute(
		&self,
		sub: &AccountId,
		level: AuthenticationLevel,
	) -> Result<AdministratorCheck, DomainError> {
		let standing = self.administrators.standing_by_sub(sub).await?;
		Ok(AdministratorCheck::decide(standing, level))
	}
}
