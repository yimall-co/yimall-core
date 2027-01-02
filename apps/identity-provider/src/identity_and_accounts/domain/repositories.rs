//! Puertos de escritura del contexto. Viven en el dominio y se usan dentro de
//! una transacción (`UnitOfWork`). Los candados son consultivos y duran hasta
//! el fin de la transacción.

use async_trait::async_trait;

use super::account::Account;
use super::account_id::AccountId;
use super::alias::Alias;
use super::audit_event::AccountAuditEvent;
use super::backup_code::BackupCodeSet;
use super::email::Email;
use super::email_change::EmailChange;
use super::erased_account::ErasedAccount;
use super::rate_limit::WindowUsage;
use super::registration_verification::RegistrationVerification;
use super::second_factor::{FactorKind, SecondFactor};
use super::source_ip::SourceIp;
use super::token::TokenHash;
use crate::shared_kernel::{DomainError, Timestamp};

/// Detalle de `DomainError::Conflict` cuando `save` choca con el alias de otra
/// cuenta (carrera entre dos altas con el mismo alias y correos distintos).
pub const ALIAS_CONFLICT: &str = "alias";

#[async_trait]
pub trait AccountRepository: Send {
	/// Candado consultivo por correo normalizado: serializa las altas, los
	/// reemplazos y las verificaciones de ese correo hasta el fin de la
	/// transacción (FR-009, FR-011: queda una sola pendiente; la última en
	/// obtener el candado ve el resultado de la primera). Todo caso de uso
	/// que escriba cuentas, verificaciones o envíos de un correo lo toma
	/// **primero**.
	async fn lock_email(&mut self, email: &Email) -> Result<(), DomainError>;

	/// Candado consultivo del conjunto de administradores: serializa todo lo
	/// que pueda cambiar cuántos hay activos (FR-067). Se toma **antes** que
	/// el del correo.
	async fn lock_administrators(&mut self) -> Result<(), DomainError>;

	/// ¿Alguna cuenta tiene el rol `admin`, en cualquier estado (FR-065)?
	async fn has_administrator(&mut self) -> Result<bool, DomainError>;

	/// ¿Hay otra cuenta `activa` con el rol `admin` (FR-067, FR-104)?
	async fn has_active_administrator_other_than(
		&mut self,
		id: &AccountId,
	) -> Result<bool, DomainError>;

	async fn find_by_email(&mut self, email: &Email) -> Result<Option<Account>, DomainError>;

	/// La cuenta con ese `sub`, en cualquier estado.
	async fn find_by_id(&mut self, id: &AccountId) -> Result<Option<Account>, DomainError>;

	/// ¿Algún otro alias ocupa esa clave de unicidad (FR-016)? Lo ocupa toda
	/// cuenta que no esté `borrada`, también la pendiente (BR-003). `except`
	/// excluye a la cuenta que se está reemplazando.
	async fn alias_taken(
		&mut self,
		alias: &Alias,
		except: Option<&AccountId>,
	) -> Result<bool, DomainError>;

	/// Inserta o actualiza por `sub`. Un alias ya ocupado por otra cuenta es
	/// `DomainError::Conflict` con [`ALIAS_CONFLICT`].
	async fn save(&mut self, account: &Account) -> Result<(), DomainError>;

	/// Elimina la cuenta con sus factores, códigos de respaldo,
	/// verificaciones y envíos contados, y guarda solo `erased` (FR-034). Su
	/// correo y su alias quedan libres (FR-087). Se llama con el candado del
	/// correo ya tomado.
	async fn erase(&mut self, account: &Account, erased: &ErasedAccount)
	-> Result<(), DomainError>;

	/// La cuenta `en borrado` cuyo enlace de cancelación es `link` (FR-032).
	async fn find_by_cancel_link(
		&mut self,
		link: &TokenHash,
	) -> Result<Option<Account>, DomainError>;

	/// Lo que queda de una cuenta `borrada`.
	async fn find_erased(&mut self, id: &AccountId) -> Result<Option<ErasedAccount>, DomainError>;
}

/// Cambios de correo pendientes de verificar: uno por cuenta (FR-024).
#[async_trait]
pub trait EmailChangeRepository: Send {
	async fn find(&mut self, account: &AccountId) -> Result<Option<EmailChange>, DomainError>;

	/// Inserta o sustituye el de la cuenta: el código anterior deja de valer.
	async fn save(&mut self, change: &EmailChange) -> Result<(), DomainError>;

	async fn delete(&mut self, account: &AccountId) -> Result<(), DomainError>;
}

#[async_trait]
pub trait VerificationRepository: Send {
	/// La verificación vigente del navegador con ese token, aunque esté
	/// caducada, usada o invalidada (quien decide es el dominio).
	async fn find_by_browser_token(
		&mut self,
		token: &TokenHash,
	) -> Result<Option<RegistrationVerification>, DomainError>;

	/// Inserta o sustituye la verificación de la cuenta: la anterior (y su
	/// token) dejan de valer.
	async fn save(&mut self, verification: &RegistrationVerification) -> Result<(), DomainError>;
}

/// Reserva de un envío contado, para devolverla si el correo no sale.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SendReservation(pub i64);

/// Contador de envíos de código por correo de destino (BR-004, FR-008).
#[async_trait]
pub trait VerificationSendRepository: Send {
	/// Envíos a `email` posteriores a `since`. Descarta los más antiguos. Se
	/// llama con el candado del correo ya tomado.
	async fn window(&mut self, email: &Email, since: Timestamp)
	-> Result<WindowUsage, DomainError>;

	/// Cuenta un envío en `at`.
	async fn reserve(
		&mut self,
		email: &Email,
		at: Timestamp,
	) -> Result<SendReservation, DomainError>;

	/// Descuenta un envío que finalmente no se realizó.
	async fn release(&mut self, reservation: SendReservation) -> Result<(), DomainError>;
}

/// Intentos de autorregistro por IP (BR-007, FR-012).
#[async_trait]
pub trait RegistrationAttemptRepository: Send {
	/// Candado consultivo por IP y uso de su ventana (intentos posteriores a
	/// `since`); descarta los intentos vencidos. Serializa los intentos de la
	/// misma IP hasta el fin de la transacción.
	async fn lock_window(
		&mut self,
		ip: &SourceIp,
		since: Timestamp,
	) -> Result<WindowUsage, DomainError>;

	async fn record(&mut self, ip: &SourceIp, at: Timestamp) -> Result<(), DomainError>;
}

/// Segundos factores (US-012). Una cuenta tiene a lo sumo uno de cada tipo.
#[async_trait]
pub trait SecondFactorRepository: Send {
	/// Candado consultivo por cuenta, hasta el fin de la transacción:
	/// serializa la inscripción, la comprobación de códigos TOTP y el
	/// consumo de códigos de respaldo de esa cuenta (FR-044). Todo caso de
	/// uso que escriba factores o códigos de respaldo lo toma **primero**.
	async fn lock_account(&mut self, account: &AccountId) -> Result<(), DomainError>;

	async fn find(
		&mut self,
		account: &AccountId,
		kind: FactorKind,
	) -> Result<Option<SecondFactor>, DomainError>;

	/// Todos los factores de la cuenta, pendientes o activos.
	async fn list(&mut self, account: &AccountId) -> Result<Vec<SecondFactor>, DomainError>;

	/// Inserta o actualiza por (cuenta, tipo). La cuenta debe existir.
	async fn save(&mut self, factor: &SecondFactor) -> Result<(), DomainError>;
}

/// Códigos de respaldo (US-012): un conjunto de 10 por cuenta.
#[async_trait]
pub trait BackupCodeRepository: Send {
	async fn find(&mut self, account: &AccountId) -> Result<Option<BackupCodeSet>, DomainError>;

	/// Sustituye **todo** el conjunto de la cuenta por este (regenerar
	/// invalida los anteriores, FR-042; también guarda un código usado). La
	/// cuenta debe existir.
	async fn save(&mut self, set: &BackupCodeSet) -> Result<(), DomainError>;
}

/// Auditoría de cuentas dentro de la transacción del hecho (FR-073): el
/// evento se confirma o se descarta junto con él. Solo se inserta; nada la
/// modifica ni la borra (NFR-013).
#[async_trait]
pub trait AccountAuditRepository: Send {
	async fn append(&mut self, event: &AccountAuditEvent) -> Result<(), DomainError>;
}
