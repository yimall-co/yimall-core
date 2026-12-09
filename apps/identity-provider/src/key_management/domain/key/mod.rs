//! Agregado `Key`: ciclo de vida de una clave criptográfica.

mod aggregate;
mod event;
mod repository;
#[cfg(test)]
pub(crate) mod test_support;
#[cfg(test)]
mod tests;

pub use aggregate::{Key, KeySnapshot, NewKey};
pub use event::{KeyEvent, KeyEventKind};
pub use repository::KeyRepository;
