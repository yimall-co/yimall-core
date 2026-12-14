//! Casos de uso de entrada en proceso de US-012 para `authentication`:
//! guardar y comprobar factores y códigos de respaldo (FR-040 a FR-044,
//! FR-088, FR-089; BR-029). Sin rutas HTTP, sin sesiones y sin límite de
//! intentos: eso es de `authentication`.
//!
//! Solo operan cuentas `activa`. Las comprobaciones (`VerifyTotp`,
//! `UseBackupCode`) responden con un rechazo uniforme —cuenta inexistente o
//! no activa, sin factor, código mal formado, incorrecto o ya usado—; las
//! operaciones de guardado fallan con [`FactorsError`].
//!
//! # Concurrencia
//!
//! Toda operación que escribe toma **primero** el candado consultivo de la
//! cuenta (`SecondFactorRepository::lock_account`) y relee dentro de la
//! transacción: dos comprobaciones simultáneas del mismo código TOTP o de
//! respaldo solo pueden aceptarlo una vez (FR-044).

mod backup_codes;
mod enrollment;
mod verification;

use thiserror::Error;

use super::audit_trail::record;
use super::ports::{PasswordHashError, SecretCipherError, Transaction};
use crate::identity_and_accounts::domain::{
	Account, AccountAuditEvent, AccountId, AccountState, AuditActor, AuditKind, FactorEvent,
	RequestContext,
};
use crate::shared_kernel::DomainError;

/// Contexto que guarda y comprueba factores en nombre del usuario: el actor de
/// los eventos que no inicia la persona (FR-105).
const CALLER: &str = "authentication";

fn caller() -> AuditActor {
	AuditActor::Context(CALLER.to_owned())
}

/// Audita y publica, dentro de `tx`, los eventos de dominio de un factor o de
/// los códigos de respaldo. `stored` es el literal con el que se publica la
/// activación de un factor (`FactorStored`): el de quien lo guarda
/// (`second_factor_enrolled`) o el de quien lo confirma
/// (`second_factor_confirmed`).
async fn record_factor_events(
	tx: &mut dyn Transaction,
	events: Vec<FactorEvent>,
	stored: AuditKind,
	actor: &AuditActor,
	context: &RequestContext,
) -> Result<(), DomainError> {
	for event in events {
		let (kind, account_id, at) = match event {
			FactorEvent::FactorStored { account_id, at, .. } => (stored, account_id, at),
			FactorEvent::BackupCodesIssued { account_id, at } => {
				(AuditKind::BackupCodesGenerated, account_id, at)
			}
			FactorEvent::BackupCodeUsed { account_id, at } => {
				(AuditKind::BackupCodeUsed, account_id, at)
			}
		};
		let audit = AccountAuditEvent::of_account(kind, account_id, actor.clone(), context, at);
		record(tx, audit).await?;
	}
	Ok(())
}

pub use backup_codes::GenerateBackupCodes;
pub use enrollment::{
	ConfirmTotp, EnrollTotp, ListSecondFactors, StoreEmailFactor, StoreTotpFactor, TotpEnrollment,
};
pub use verification::{UseBackupCode, VerifyTotp};

/// Resultado de presentar un código (TOTP o de respaldo). `Rejected` es
/// uniforme: no revela por qué.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CodeOutcome {
	Accepted,
	Rejected,
}

/// Fallo de una operación de factores que no es un rechazo de código.
#[derive(Debug, Error)]
pub enum FactorsError {
	/// La cuenta no existe o no está `activa`.
	#[error("la cuenta no existe o no está activa")]
	AccountNotActive,
	/// Falta `IDP_ACCOUNTS_TOTP_KEY`: el TOTP está deshabilitado. No describe
	/// la clave.
	#[error("el segundo factor TOTP no está configurado")]
	NotConfigured,
	/// La cuenta ya tiene un TOTP activo (cambiarlo exige retirarlo antes).
	#[error("la cuenta ya tiene un factor TOTP activo")]
	AlreadyEnrolled,
	/// No hay una inscripción TOTP pendiente de confirmar.
	#[error("no hay una inscripción TOTP pendiente")]
	NoPendingEnrollment,
	/// El secreto recibido no es base32 ni tiene un tamaño admitido.
	#[error("el secreto TOTP no es válido")]
	InvalidSecret,
	#[error(transparent)]
	Unavailable(#[from] DomainError),
}

impl From<SecretCipherError> for FactorsError {
	fn from(error: SecretCipherError) -> Self {
		match error {
			SecretCipherError::NotConfigured => Self::NotConfigured,
			_ => Self::Unavailable(DomainError::unavailable(
				"no se pudo proteger o leer el secreto del factor",
			)),
		}
	}
}

impl From<PasswordHashError> for FactorsError {
	fn from(_: PasswordHashError) -> Self {
		Self::Unavailable(DomainError::unavailable(
			"no se pudo calcular o comprobar el hash del código",
		))
	}
}

fn entropy_failure(_: getrandom::Error) -> FactorsError {
	FactorsError::Unavailable(DomainError::unavailable(
		"el sistema no entregó aleatoriedad",
	))
}

fn corrupt_factor() -> FactorsError {
	FactorsError::Unavailable(DomainError::unavailable(
		"un factor TOTP guardado no tiene secreto",
	))
}

/// Con el candado de la cuenta ya tomado: la cuenta si existe y está activa.
async fn active_account(
	tx: &mut dyn Transaction,
	id: &AccountId,
) -> Result<Option<Account>, DomainError> {
	Ok(tx
		.accounts()
		.find_by_id(id)
		.await?
		.filter(|account| account.state() == AccountState::Active))
}
