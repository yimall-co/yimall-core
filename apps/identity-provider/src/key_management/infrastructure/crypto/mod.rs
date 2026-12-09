//! Adaptadores criptográficos: custodia (AES-256-GCM), generación de claves
//! (RustCrypto) y reloj. Sin reglas de negocio.

mod aes_gcm_cipher;
mod master_key;
mod rust_crypto_generator;
mod rust_crypto_jose;
mod system_clock;

pub use aes_gcm_cipher::AesGcmPrivateKeyCipher;
pub use master_key::{MASTER_KEY_LEN, MasterKey, MasterKeyError};
pub use rust_crypto_generator::RustCryptoKeyGenerator;
pub use rust_crypto_jose::RustCryptoJose;
pub use system_clock::SystemClock;
