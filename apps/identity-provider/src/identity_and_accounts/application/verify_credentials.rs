//! Caso de uso `VerifyCredentials` (US-011: FR-036, FR-037, BR-003, NFR-007).
//!
//! Puerto de entrada en proceso para `authentication`: dado un correo y una
//! contraseña responde si son correctos y, si lo son, el `sub` y el estado
//! de la cuenta. `authentication` nunca lee la contraseña guardada. Este
//! caso de uso no crea sesiones, no cuenta fallos ni limita intentos: eso es
//! de `authentication`.
//!
//! # Rechazo uniforme y tiempo homogéneo
//!
//! Un correo inexistente (o mal formado), una contraseña incorrecta, una
//! cuenta `pendiente` y una `borrada` dan **el mismo** [`Rejected`]. Todos
//! ejecutan **una** verificación Argon2id: si no hay hash que comparar (o la
//! cuenta no puede autenticarse) se verifica contra un **hash ficticio**
//! válido, calculado una sola vez con el mismo hasher —y por tanto con los
//! mismos parámetros— que los hashes reales, de modo que el coste sea el de
//! una verificación real (NFR-007). Limitación: si una cuenta guarda un hash
//! con parámetros anteriores, su verificación cuesta menos que la ficticia
//! hasta que el rehash lo actualice; el hash ficticio se calcula en la
//! primera consulta sin cuenta, que cuesta un hash más una sola vez.
//!
//! # Rehash transparente
//!
//! Si la contraseña es correcta y el hash usa parámetros inferiores a los
//! vigentes, se vuelve a guardar con los actuales en una transacción propia
//! (con el candado del correo, comparando el hash leído para no pisar un
//! cambio de contraseña concurrente). Es una mejora oportunista: si falla, el
//! acceso no se niega y el hash se actualizará en la siguiente verificación.
//!
//! # Auditoría (T-05)
//!
//! Cada resultado con una cuenta conocida se audita y publica
//! (`credentials_verified` o `credentials_rejected`, actor `authentication`)
//! en una transacción mínima. Si esa transacción falla **no cambia el
//! resultado**: no se niega un acceso por un fallo de auditoría de una
//! lectura. Un correo sin cuenta no tiene `sub` que auditar y no genera
//! evento (sin `sub` tampoco contaría para las detecciones, FR-010 de
//! `audit-and-security`).

use std::sync::Arc;

use thiserror::Error;
use tokio::sync::OnceCell;

use super::audit_trail::record_best_effort;
use super::ports::{Clock, PasswordHashError, PasswordHasher, UnitOfWork};
use crate::identity_and_accounts::domain::{
	AccountAuditEvent, AccountId, AccountState, AuditActor, AuditKind, CandidatePassword, Email,
	PasswordHash, RequestContext, SecretText,
};
use crate::shared_kernel::DomainError;

/// Respuesta positiva: la contraseña es correcta. El estado permite a
/// `authentication` distinguir `activa` de `desactivada` y `en borrado`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VerifiedCredentials {
	pub sub: AccountId,
	pub state: AccountState,
}

/// Resultado de la verificación. `Rejected` es uniforme (FR-037): no revela
/// si el correo existe, si la contraseña era otra ni el estado de la cuenta.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CredentialsOutcome {
	Verified(VerifiedCredentials),
	Rejected,
}

/// Fallo que no es un rechazo: el almacenamiento o el hasher no respondieron.
#[derive(Debug, Error)]
pub enum VerifyCredentialsError {
	#[error(transparent)]
	Unavailable(#[from] DomainError),
}

impl From<PasswordHashError> for VerifyCredentialsError {
	fn from(_: PasswordHashError) -> Self {
		Self::Unavailable(DomainError::unavailable(
			"no se pudo verificar la contraseña",
		))
	}
}

/// Contexto que llama a este caso de uso: el actor de los eventos (FR-105).
const CALLER: &str = "authentication";

/// Contraseña de la que sale el hash ficticio. No corresponde a ninguna
/// cuenta: solo fija el coste.
const DUMMY_PASSWORD: &str = "ficticia-sin-cuenta-NFR-007";

#[derive(Clone)]
pub struct VerifyCredentials {
	hasher: Arc<dyn PasswordHasher>,
	unit_of_work: Arc<dyn UnitOfWork>,
	clock: Arc<dyn Clock>,
	dummy_hash: Arc<OnceCell<PasswordHash>>,
}

impl VerifyCredentials {
	pub fn new(
		hasher: Arc<dyn PasswordHasher>,
		unit_of_work: Arc<dyn UnitOfWork>,
		clock: Arc<dyn Clock>,
	) -> Self {
		Self {
			hasher,
			unit_of_work,
			clock,
			dummy_hash: Arc::new(OnceCell::new()),
		}
	}

	pub async fn execute(
		&self,
		email: &str,
		password: &SecretText,
	) -> Result<CredentialsOutcome, VerifyCredentialsError> {
		self.execute_with_context(email, password, &RequestContext::none())
			.await
	}

	/// Como [`VerifyCredentials::execute`], con la IP y el navegador de quien
	/// intenta entrar (los conoce `authentication`): van a la auditoría y al
	/// evento publicado, que las detecciones de `audit-and-security` cuentan
	/// por `sub` e IP.
	pub async fn execute_with_context(
		&self,
		email: &str,
		password: &SecretText,
		context: &RequestContext,
	) -> Result<CredentialsOutcome, VerifyCredentialsError> {
		let candidate = CandidatePassword::for_verification(password.expose());

		// Lectura sin candado ni escritura: la verificación (cara) ocurre con
		// la transacción ya soltada.
		let account = match Email::parse(email) {
			Ok(email) => {
				let mut tx = self.unit_of_work.begin().await?;
				let found = tx.accounts().find_by_email(&email).await?;
				drop(tx);
				found
			}
			Err(_) => None,
		};

		let known_sub = account.as_ref().map(|account| account.id().clone());
		let Some(account) = account.filter(|account| account.state().can_authenticate()) else {
			// Mismo trabajo que con una contraseña incorrecta.
			let dummy = self.dummy_hash().await?;
			self.hasher.verify(&candidate, dummy).await?;
			self.audit(AuditKind::CredentialsRejected, known_sub, context)
				.await;
			return Ok(CredentialsOutcome::Rejected);
		};

		if !self
			.hasher
			.verify(&candidate, account.password_hash())
			.await?
		{
			self.audit(AuditKind::CredentialsRejected, known_sub, context)
				.await;
			return Ok(CredentialsOutcome::Rejected);
		}

		if self.hasher.needs_rehash(account.password_hash()) {
			self.try_rehash(&account, &candidate).await;
		}
		self.audit(AuditKind::CredentialsVerified, known_sub, context)
			.await;
		Ok(CredentialsOutcome::Verified(VerifiedCredentials {
			sub: account.id().clone(),
			state: account.state(),
		}))
	}

	/// Audita y publica el resultado si la cuenta es conocida; un fallo no
	/// cambia el resultado (ver el módulo).
	async fn audit(&self, kind: AuditKind, sub: Option<AccountId>, context: &RequestContext) {
		let Some(sub) = sub else {
			return;
		};
		let event = AccountAuditEvent::of_account(
			kind,
			sub,
			AuditActor::Context(CALLER.to_owned()),
			context,
			self.clock.now(),
		);
		record_best_effort(&self.unit_of_work, event).await;
	}

	/// El hash ficticio, calculado una vez con el hasher vigente.
	async fn dummy_hash(&self) -> Result<&PasswordHash, VerifyCredentialsError> {
		let hash = self
			.dummy_hash
			.get_or_try_init(|| async {
				self.hasher
					.hash(&CandidatePassword::for_verification(DUMMY_PASSWORD))
					.await
			})
			.await?;
		Ok(hash)
	}

	/// Guarda el hash actualizado si la cuenta sigue igual. Cualquier fallo
	/// se descarta: no debe negar un acceso ya verificado.
	async fn try_rehash(
		&self,
		account: &crate::identity_and_accounts::domain::Account,
		candidate: &CandidatePassword,
	) {
		let _ = self.rehash(account, candidate).await;
	}

	async fn rehash(
		&self,
		account: &crate::identity_and_accounts::domain::Account,
		candidate: &CandidatePassword,
	) -> Result<(), VerifyCredentialsError> {
		let upgraded = self.hasher.hash(candidate).await?;
		let mut tx = self.unit_of_work.begin().await?;
		tx.accounts().lock_email(account.email()).await?;
		let Some(mut current) = tx.accounts().find_by_email(account.email()).await? else {
			return Ok(());
		};
		// Otro cambio de hash (p. ej. una contraseña nueva) gana al rehash.
		if current.id() != account.id() || current.password_hash() != account.password_hash() {
			return Ok(());
		}
		current.rehash_password(upgraded);
		tx.accounts().save(&current).await?;
		tx.commit().await?;
		Ok(())
	}
}
