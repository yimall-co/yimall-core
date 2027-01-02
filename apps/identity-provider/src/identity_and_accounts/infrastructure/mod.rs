//! Adaptadores de `identity-and-accounts`: implementan los puertos de la capa
//! de aplicación y del dominio. Sin reglas de negocio.

pub mod account_pages_acl;
mod adapters;
pub mod admin_auth;
pub mod administrator_acl;
mod argon2_hasher;
mod background;
mod dev_email_sender;
pub mod leaked_probe_acl;
mod legal_documents;
mod local_leaked_passwords;
pub mod memory;
pub mod notices_acl;
pub mod postgres;
mod smtp_email_sender;
mod system_clock;
mod totp_cipher;

pub use adapters::IdentityAdapters;
pub use admin_auth::StaticTokenAdminAuthenticator;
pub use argon2_hasher::{Argon2Settings, Argon2SettingsError, Argon2idPasswordHasher};
pub use background::{
	DEFAULT_HOUSEKEEPING_INTERVAL, HOUSEKEEPING_INTERVAL_VAR, HousekeepingConfigError,
	IdentityBackground, housekeeping_interval_from_lookup, spawn_housekeeping,
};
pub use dev_email_sender::DevEmailSender;
pub use legal_documents::{
	DATA_POLICY_URL_VAR, InvalidLegalUrl, TERMS_URL_VAR, legal_documents_from_lookup,
};
pub use local_leaked_passwords::LocalLeakedPasswords;
pub use smtp_email_sender::SmtpEmailSender;
pub use system_clock::SystemClock;
pub use totp_cipher::{
	AesGcmSecretCipher, TOTP_KEY_VAR, TotpKey, TotpKeyError, UnconfiguredSecretCipher,
};
