//! Evento de auditoría de cuentas (US-022, FR-073, FR-074, FR-105, BR-025).
//!
//! Es inmutable: se registra y se lee, nunca se modifica ni se borra, y se
//! conserva indefinidamente, también tras borrar la cuenta (NFR-013). No
//! lleva datos del perfil ni credenciales: solo el tipo, el `sub` afectado,
//! quien actúa, la IP, el navegador y el instante.

use super::account_id::AccountId;
use super::administrator::AdministratorId;
use super::request_context::{RequestContext, UserAgent};
use super::source_ip::SourceIp;
use crate::shared_kernel::Timestamp;

const MAX_CONTEXT_NAME_LEN: usize = 64;

/// Qué ocurrió. Los literales de las trece primeras variantes son los de la
/// decisión 13 del ODD y los que se publican en el outbox; `AuditQueried`
/// solo se audita en local (FR-073: la consulta del administrador).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AuditKind {
	AccountRegistered,
	EmailVerified,
	RegistrationCodeSent,
	RegistrationCodeFailed,
	SecondFactorEnrolled,
	SecondFactorConfirmed,
	BackupCodesGenerated,
	BackupCodeUsed,
	TotpVerified,
	TotpRejected,
	CredentialsVerified,
	CredentialsRejected,
	AccountQueried,
	/// La contraseña se reemplazó por una nueva (FR-039; recuperación de
	/// `authentication`). Literal provisional: la SPEC no lo fija y
	/// `audit-and-security` aún no lo registra (T-07 de `authentication`).
	PasswordReset,
	/// La cuenta recibió el rol `admin` (FR-066).
	AdminRoleGranted,
	/// A la cuenta se le retiró el rol `admin` (FR-066).
	AdminRoleRevoked,
	/// La cuenta se desactivó (FR-075).
	AccountDeactivated,
	/// La cuenta se reactivó (FR-076).
	AccountReactivated,
	/// La cuenta quedó `en borrado` (FR-077).
	AccountDeletionRequested,
	/// Se canceló el borrado (FR-078).
	AccountDeletionCanceled,
	/// Se eliminaron los datos de la cuenta (FR-034, FR-094).
	AccountDeleted,
	/// Falló el correo que avisa un cambio al usuario (FR-081). No se publica.
	AccountNoticeFailed,
	/// La persona cambió datos de su perfil (FR-022). No se publica: FR-107
	/// no lo nombra.
	ProfileUpdated,
	/// El correo de la cuenta es otro (FR-025).
	EmailChanged,
	/// La persona cambió su contraseña (FR-027).
	PasswordChanged,
	/// El administrador consultó esta auditoría (FR-073). No se publica.
	AuditQueried,
}

impl AuditKind {
	pub const ALL: [AuditKind; 26] = [
		Self::AccountRegistered,
		Self::EmailVerified,
		Self::RegistrationCodeSent,
		Self::RegistrationCodeFailed,
		Self::SecondFactorEnrolled,
		Self::SecondFactorConfirmed,
		Self::BackupCodesGenerated,
		Self::BackupCodeUsed,
		Self::TotpVerified,
		Self::TotpRejected,
		Self::CredentialsVerified,
		Self::CredentialsRejected,
		Self::AccountQueried,
		Self::PasswordReset,
		Self::AdminRoleGranted,
		Self::AdminRoleRevoked,
		Self::AccountDeactivated,
		Self::AccountReactivated,
		Self::AccountDeletionRequested,
		Self::AccountDeletionCanceled,
		Self::AccountDeleted,
		Self::AccountNoticeFailed,
		Self::ProfileUpdated,
		Self::EmailChanged,
		Self::PasswordChanged,
		Self::AuditQueried,
	];

	/// Literal estable: el de la API, la persistencia y el outbox.
	pub fn as_str(&self) -> &'static str {
		match self {
			Self::AccountRegistered => "account_registered",
			Self::EmailVerified => "email_verified",
			Self::RegistrationCodeSent => "registration_code_sent",
			Self::RegistrationCodeFailed => "registration_code_failed",
			Self::SecondFactorEnrolled => "second_factor_enrolled",
			Self::SecondFactorConfirmed => "second_factor_confirmed",
			Self::BackupCodesGenerated => "backup_codes_generated",
			Self::BackupCodeUsed => "backup_code_used",
			Self::TotpVerified => "totp_verified",
			Self::TotpRejected => "totp_rejected",
			Self::CredentialsVerified => "credentials_verified",
			Self::CredentialsRejected => "credentials_rejected",
			Self::AccountQueried => "account_queried",
			Self::PasswordReset => "password_reset",
			Self::AdminRoleGranted => "admin_role_granted",
			Self::AdminRoleRevoked => "admin_role_revoked",
			Self::AccountDeactivated => "account_deactivated",
			Self::AccountReactivated => "account_reactivated",
			Self::AccountDeletionRequested => "account_deletion_requested",
			Self::AccountDeletionCanceled => "account_deletion_canceled",
			Self::AccountDeleted => "account_deleted",
			Self::AccountNoticeFailed => "account_notice_failed",
			Self::ProfileUpdated => "profile_updated",
			Self::EmailChanged => "email_changed",
			Self::PasswordChanged => "password_changed",
			Self::AuditQueried => "audit_queried",
		}
	}

	pub fn parse(raw: &str) -> Option<Self> {
		Self::ALL.into_iter().find(|kind| kind.as_str() == raw)
	}

	/// ¿Se publica en el outbox hacia `audit-and-security`? Todos los de la
	/// decisión 13 y los cambios de rol y de estado; la consulta de la propia
	/// auditoría y el fallo de un aviso solo quedan en local.
	pub fn is_published(&self) -> bool {
		!matches!(
			self,
			Self::AuditQueried | Self::AccountNoticeFailed | Self::ProfileUpdated
		)
	}
}

/// Quién actúa (FR-074, FR-105).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AuditActor {
	/// La propia persona dueña de la cuenta (su `sub`).
	Account(AccountId),
	/// Un administrador.
	Administrator(AdministratorId),
	/// El contexto que llama (p. ej. `authentication`): no es una persona.
	Context(String),
	/// Un proceso programado: no es una persona.
	System,
}

/// El nombre del contexto que llama no es válido (minúsculas, dígitos y
/// guiones, hasta 64).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InvalidContextName;

impl AuditActor {
	pub fn context(name: &str) -> Result<Self, InvalidContextName> {
		let valid = !name.is_empty()
			&& name.len() <= MAX_CONTEXT_NAME_LEN
			&& name
				.bytes()
				.all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-');
		valid
			.then(|| Self::Context(name.to_owned()))
			.ok_or(InvalidContextName)
	}

	/// Clase para la persistencia y la API.
	pub fn kind_name(&self) -> &'static str {
		match self {
			Self::Account(_) => "account",
			Self::Administrator(_) => "administrator",
			Self::Context(_) => "context",
			Self::System => "system",
		}
	}

	/// Identificador del actor; `sistema` no tiene.
	pub fn value(&self) -> Option<&str> {
		match self {
			Self::Account(id) => Some(id.as_str()),
			Self::Administrator(id) => Some(id.as_str()),
			Self::Context(name) => Some(name),
			Self::System => None,
		}
	}

	/// Rehidratación desde la clase y el valor guardados.
	pub fn restore(kind: &str, value: Option<&str>) -> Option<Self> {
		match (kind, value) {
			("account", Some(value)) => AccountId::restore(value).ok().map(Self::Account),
			("administrator", Some(value)) => {
				AdministratorId::parse(value).ok().map(Self::Administrator)
			}
			("context", Some(value)) => Self::context(value).ok(),
			("system", None) => Some(Self::System),
			_ => None,
		}
	}

	/// ¿Lo inicia una persona? (FR-105: si no, IP y navegador van vacíos
	/// salvo que quien llama los haya pasado).
	pub fn is_person(&self) -> bool {
		matches!(self, Self::Account(_) | Self::Administrator(_))
	}
}

/// Un evento de auditoría ya construido.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AccountAuditEvent {
	kind: AuditKind,
	subject: Option<AccountId>,
	actor: AuditActor,
	ip: Option<SourceIp>,
	user_agent: Option<UserAgent>,
	occurred_at: Timestamp,
	source_event_id: Option<String>,
}

impl AccountAuditEvent {
	/// Hecho sobre una cuenta (los trece tipos de la decisión 13).
	pub fn of_account(
		kind: AuditKind,
		subject: AccountId,
		actor: AuditActor,
		context: &RequestContext,
		occurred_at: Timestamp,
	) -> Self {
		Self {
			kind,
			subject: Some(subject),
			actor,
			ip: context.ip(),
			user_agent: context.user_agent().cloned(),
			occurred_at,
			source_event_id: None,
		}
	}

	/// El administrador consultó la auditoría (FR-073). `subject` es el
	/// `sub` del filtro, si lo hubo; ningún otro valor de filtro se guarda.
	pub fn audit_queried(
		administrator: AdministratorId,
		subject: Option<AccountId>,
		context: &RequestContext,
		occurred_at: Timestamp,
	) -> Self {
		Self {
			kind: AuditKind::AuditQueried,
			subject,
			actor: AuditActor::Administrator(administrator),
			ip: context.ip(),
			user_agent: context.user_agent().cloned(),
			occurred_at,
			source_event_id: None,
		}
	}

	/// Rehidratación desde lo guardado.
	pub fn restore(restored: RestoredAuditEvent) -> Self {
		Self {
			kind: restored.kind,
			subject: restored.subject,
			actor: restored.actor,
			ip: restored.ip,
			user_agent: restored.user_agent,
			occurred_at: restored.occurred_at,
			source_event_id: restored.source_event_id,
		}
	}

	/// Enlaza el evento con el del outbox (FR-107): mismo identificador.
	pub fn with_source_event_id(mut self, id: &str) -> Self {
		self.source_event_id = Some(id.to_owned());
		self
	}

	pub fn kind(&self) -> AuditKind {
		self.kind
	}

	pub fn subject(&self) -> Option<&AccountId> {
		self.subject.as_ref()
	}

	pub fn actor(&self) -> &AuditActor {
		&self.actor
	}

	pub fn ip(&self) -> Option<SourceIp> {
		self.ip
	}

	pub fn user_agent(&self) -> Option<&UserAgent> {
		self.user_agent.as_ref()
	}

	pub fn occurred_at(&self) -> Timestamp {
		self.occurred_at
	}

	/// Identificador del evento en el outbox, si se publicó.
	pub fn source_event_id(&self) -> Option<&str> {
		self.source_event_id.as_deref()
	}
}

/// Datos con los que se rehidrata un evento guardado.
pub struct RestoredAuditEvent {
	pub kind: AuditKind,
	pub subject: Option<AccountId>,
	pub actor: AuditActor,
	pub ip: Option<SourceIp>,
	pub user_agent: Option<UserAgent>,
	pub occurred_at: Timestamp,
	pub source_event_id: Option<String>,
}

#[cfg(test)]
mod tests {
	use super::*;

	// Decisión 13 del ODD: literales exactos, más `password_reset` (T-05 de
	// `authentication`, provisional)
	#[test]
	fn the_literals_are_the_ones_of_decision_13() {
		let published: Vec<&str> = AuditKind::ALL
			.into_iter()
			.filter(AuditKind::is_published)
			.map(|kind| kind.as_str())
			.collect();
		assert_eq!(
			published,
			[
				"account_registered",
				"email_verified",
				"registration_code_sent",
				"registration_code_failed",
				"second_factor_enrolled",
				"second_factor_confirmed",
				"backup_codes_generated",
				"backup_code_used",
				"totp_verified",
				"totp_rejected",
				"credentials_verified",
				"credentials_rejected",
				"account_queried",
				"password_reset",
				"admin_role_granted",
				"admin_role_revoked",
				"account_deactivated",
				"account_reactivated",
				"account_deletion_requested",
				"account_deletion_canceled",
				"account_deleted",
				"email_changed",
				"password_changed",
			]
		);
		assert_eq!(AuditKind::AuditQueried.as_str(), "audit_queried");
		assert!(!AuditKind::AuditQueried.is_published());
	}

	#[test]
	fn every_literal_parses_back_and_unknown_ones_do_not() {
		for kind in AuditKind::ALL {
			assert_eq!(AuditKind::parse(kind.as_str()), Some(kind));
		}
		assert_eq!(AuditKind::parse("Account_Registered"), None);
		assert_eq!(AuditKind::parse(""), None);
	}

	#[test]
	fn the_actor_round_trips_and_only_people_are_persons() {
		let sub = AccountId::generate().unwrap();
		let admin = AdministratorId::parse("admin-1").unwrap();
		for actor in [
			AuditActor::Account(sub),
			AuditActor::Administrator(admin),
			AuditActor::context("authentication").unwrap(),
			AuditActor::System,
		] {
			assert_eq!(
				AuditActor::restore(actor.kind_name(), actor.value()),
				Some(actor.clone())
			);
		}
		assert!(AuditActor::Account(AccountId::generate().unwrap()).is_person());
		assert!(!AuditActor::System.is_person());
		assert!(!AuditActor::context("authentication").unwrap().is_person());
	}

	#[test]
	fn a_context_name_is_lowercase_digits_and_hyphens() {
		for bad in [
			"",
			"Authentication",
			"auth entication",
			"auth_n",
			&"a".repeat(65),
		] {
			assert!(AuditActor::context(bad).is_err(), "{bad:?}");
		}
		assert!(AuditActor::restore("system", Some("x")).is_none());
		assert!(AuditActor::restore("account", None).is_none());
	}

	// FR-074 / FR-105: la IP y el navegador salen del contexto o quedan ausentes
	#[test]
	fn the_event_takes_ip_and_agent_from_the_context_or_leaves_them_absent() {
		let sub = AccountId::generate().unwrap();
		let ip = SourceIp::new("203.0.113.7".parse().unwrap());
		let ctx = RequestContext::none().with_ip(ip).with_user_agent("curl/8");
		let with = AccountAuditEvent::of_account(
			AuditKind::EmailVerified,
			sub.clone(),
			AuditActor::Account(sub.clone()),
			&ctx,
			Timestamp::from_epoch_secs(5),
		);
		assert_eq!(with.ip(), Some(ip));
		assert_eq!(with.user_agent().unwrap().as_str(), "curl/8");
		let without = AccountAuditEvent::of_account(
			AuditKind::EmailVerified,
			sub.clone(),
			AuditActor::System,
			&RequestContext::none(),
			Timestamp::from_epoch_secs(5),
		);
		assert_eq!((without.ip(), without.user_agent()), (None, None));
		assert_eq!(without.subject(), Some(&sub));
	}

	#[test]
	fn a_query_event_has_the_administrator_as_actor_and_is_not_published() {
		let event = AccountAuditEvent::audit_queried(
			AdministratorId::parse("admin-1").unwrap(),
			None,
			&RequestContext::none(),
			Timestamp::from_epoch_secs(1),
		);
		assert_eq!(event.kind(), AuditKind::AuditQueried);
		assert_eq!(event.actor().kind_name(), "administrator");
		assert!(event.subject().is_none());
	}
}
