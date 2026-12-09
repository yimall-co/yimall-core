//! Dominio de `key-management`: libre de frameworks, transporte y E/S. Las
//! invariantes viven en el agregado [`Key`] y en value objects inmutables.

mod actor;
mod algorithm;
pub mod audit;
mod content_encryption;
mod key;
mod key_status;
mod kid;
mod private_key;
mod public_jwk;

pub use actor::{Actor, AdministratorId};
pub use algorithm::{Algorithm, KeyType, KeyUse};
pub use audit::{AuditEvent, AuditEventType, AuditLog};
pub use content_encryption::ContentEncryption;
pub use key::{Key, KeyEvent, KeyEventKind, KeyRepository, KeySnapshot, NewKey};
pub use key_status::KeyStatus;
pub use kid::Kid;
pub use private_key::{EncryptedPrivateKey, NONCE_LEN, PRIVATE_KEY_FORMAT_VERSION, PrivateKeyDer};
pub use public_jwk::PublicJwk;
