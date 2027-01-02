//! Dominio de `identity-and-accounts`: libre de frameworks, HTTP, base de
//! datos y E/S. Los conceptos del dominio son *Value Objects* inmutables.
//!
//! Cada VO separa el constructor de negocio (`parse`/`validate`, que aplica
//! las políticas vigentes) de la rehidratación (`restore`, que solo comprueba
//! la forma de un valor ya guardado).

mod account;
mod account_id;
mod admin_role;
mod administrator;
mod alias;
mod audit_event;
mod backup_code;
mod base32;
mod birth_date;
mod email;
mod email_change;
mod encrypted_secret;
mod erased_account;
mod error;
mod password;
mod person_name;
mod phone;
mod profile;
mod rate_limit;
mod registration_verification;
mod repositories;
mod request_context;
mod second_factor;
mod secret;
mod source_ip;
mod token;
mod totp;
mod verification_code;

pub use account::{
	Account, AccountError, AccountEvent, AccountOrigin, AccountState, DELETION_GRACE_SECS,
	RestoredAccount, ScheduledDeletion, StateChange, TermsAcceptance,
};
pub use account_id::{AccountId, InvalidAccountId};
pub use admin_role::AdminRole;
pub use administrator::{
	AdministratorCheck, AdministratorId, AdministratorStanding, AuthenticationLevel,
	InvalidAdministratorId,
};
pub use alias::{Alias, MAX_ALIAS_CHARS, MIN_ALIAS_CHARS};
pub use audit_event::{
	AccountAuditEvent, AuditActor, AuditKind, InvalidContextName, RestoredAuditEvent,
};
pub use backup_code::{
	BACKUP_CODE_COUNT, BACKUP_CODE_LEN, BackupCodeEntry, BackupCodeError, BackupCodeSet,
	BackupCodeValue,
};
pub use birth_date::{BirthDate, CalendarDate, MINIMUM_AGE_YEARS};
pub use email::{Email, MAX_EMAIL_CHARS};
pub use email_change::{EmailChange, RestoredEmailChange};
pub use encrypted_secret::{
	EncryptedSecret, InvalidEncryptedSecret, MIN_ENCRYPTED_LEN, NONCE_LEN, SECRET_FORMAT_VERSION,
	TAG_LEN,
};
pub use erased_account::ErasedAccount;
pub use error::{
	FieldIssue, FieldRule, PasswordRejection, PasswordRule, ProfileField, ProfileValidationError,
};
pub use password::{
	CandidatePassword, InvalidPasswordHash, MAX_PASSWORD_CHARS, MIN_PASSWORD_CHARS, PasswordHash,
};
pub use person_name::{MAX_NAME_CHARS, PersonName};
pub use phone::Phone;
pub use profile::{Profile, RawProfile};
pub use rate_limit::{
	IP_WINDOW_SECS, LimitDecision, MAX_REGISTRATIONS_PER_IP, MAX_SENDS_PER_EMAIL, SEND_WINDOW_SECS,
	WindowUsage, evaluate, evaluate_ip, evaluate_sends, window_start,
};
pub use registration_verification::{
	CODE_VALIDITY_SECS, MAX_FAILED_ATTEMPTS, RegistrationVerification, RestoredVerification,
	SubmitOutcome,
};
pub use repositories::{
	ALIAS_CONFLICT, AccountAuditRepository, AccountRepository, BackupCodeRepository,
	EmailChangeRepository, RegistrationAttemptRepository, SecondFactorRepository, SendReservation,
	VerificationRepository, VerificationSendRepository,
};
pub use request_context::{MAX_USER_AGENT_CHARS, RequestContext, UserAgent};
pub use second_factor::{
	FactorError, FactorEvent, FactorKind, FactorStatus, RestoredFactor, SecondFactor,
};
pub use secret::SecretText;
pub use source_ip::SourceIp;
pub use token::{BrowserToken, InvalidTokenHash, TokenHash};
pub use totp::{
	GENERATED_SECRET_BYTES, InvalidTotpSecret, MAX_SECRET_BYTES, MIN_SECRET_BYTES, TOTP_DIGITS,
	TOTP_PERIOD_SECS, TOTP_WINDOW_STEPS, TotpSecret, is_well_formed_code, step_of,
};
pub use verification_code::{CODE_DIGITS, VerificationCode};
