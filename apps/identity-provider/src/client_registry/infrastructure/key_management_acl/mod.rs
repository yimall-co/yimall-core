//! Adaptadores en proceso hacia `key-management` (ACL).
//!
//! - [`InProcessAlgorithmCatalog`]: implementa el puerto
//!   `AlgorithmCatalogPort` de `client-registry` llamando a la consulta de
//!   catálogo de `key-management` y traduciendo la respuesta a tipos propios.
//! - [`ClientRegistryDiscoveryContributor`]: aporta el
//!   `registration_endpoint` de `client-registry` al documento de
//!   descubrimiento que compone `key-management` (FR-029).
//!
//! Este módulo es el único lugar de `client-registry` que conoce tipos de
//! `key-management`.

mod catalog;
mod discovery;

pub use catalog::InProcessAlgorithmCatalog;
pub use discovery::ClientRegistryDiscoveryContributor;
