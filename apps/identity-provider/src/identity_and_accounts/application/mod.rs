//! Capa de aplicación de `identity-and-accounts`: casos de uso y puertos.

mod account_administration;
mod account_lifecycle;
mod account_notice_subscriber;
mod admin_role;
mod audit_trail;
mod find_account_by_email;
mod housekeeping;
pub mod instant;
mod legal_documents;
mod my_account;
pub mod ports;
mod query_account;
mod query_audit_events;
mod register_account;
mod resend_verification_code;
mod second_factors;
mod set_password;
mod validate_account_data;
mod verification_dispatch;
mod verify_credentials;
mod verify_email;

pub use account_administration::AccountAdministrationError;
pub use account_lifecycle::{
	AccountLifecycle, EraseDueAccounts, LifecycleAction, ManageAccountLifecycle,
};
pub use account_notice_subscriber::{AccountNoticeSubscriber, PasswordChangeSubscriber};
pub use admin_role::{
	AdminRoleChange, DefineFirstAdministrator, FirstAdministratorError, ManageAdminRole,
};
pub use audit_trail::{ACCOUNT_AGGREGATE_TYPE, IDENTITY_EVENT_SCHEMA_VERSION, outbox_message};
pub use find_account_by_email::{FindAccountByEmail, RecoveryAccount};
pub use housekeeping::{PurgeExpired, VERIFICATION_RETENTION_SECS};
pub use legal_documents::LegalDocuments;
pub use my_account::{
	EmailChangeError, EmailConfirmationError, MyAccount, MyAccountError, MyAccountPorts,
	OwnAccount, OwnDeletionError, PasswordChangeError, ProfileEdit, ProfileEditError,
};
pub use query_account::{CheckAdministrator, QueryAccount};
pub use query_audit_events::{
	AuditQueryError, InvalidFilter, QueriedAuditEvents, QueryAccountAuditEvents, RawAuditFilters,
};
pub use register_account::{
	DEFAULT_TERMS_VERSION, RegisterAccount, RegisterCommand, RegisterError, RegistrationAccepted,
	RegistrationPolicy, RegistrationRejection,
};
pub use resend_verification_code::ResendVerificationCode;
pub use second_factors::{
	CodeOutcome, ConfirmTotp, EnrollTotp, FactorsError, GenerateBackupCodes, ListSecondFactors,
	StoreEmailFactor, StoreTotpFactor, TotpEnrollment, UseBackupCode, VerifyTotp,
};
pub use set_password::{SetPassword, SetPasswordOutcome};
pub use validate_account_data::{PasswordValidationError, ValidateAccountData};
pub use verify_credentials::{
	CredentialsOutcome, VerifiedCredentials, VerifyCredentials, VerifyCredentialsError,
};
pub use verify_email::{VerifyEmail, VerifyError};
