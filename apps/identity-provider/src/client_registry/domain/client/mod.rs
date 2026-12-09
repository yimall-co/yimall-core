//! Agregado `Client` y sus value objects.
//!
//! Un módulo por concepto del glosario del SPEC. Los value objects son
//! inmutables y sus constructores devuelven `DomainError::InvalidArgument`
//! con el `ArgumentKind` correspondiente: `InvalidRedirectUri` para redirect
//! URIs e `InvalidClientMetadata` para el resto.
//!
//! - `ClientMetadata::validate` es el único camino para obtener metadatos
//!   válidos (registro y actualización); `from_primitives` y `Client::restore`
//!   solo rehidratan lo ya guardado, sin reaplicar políticas (D-36).
//! - `Client` es la raíz del agregado: protege el ciclo de vida, el nivel de
//!   confianza y los hashes del secreto y del registration access token.
//! - `ClientRepository` es el puerto de escritura; los eventos de dominio
//!   (`ClientEvent`) los extrae la aplicación con `Client::pull_events`.

mod absolute_url;
mod actor;
mod aggregate;
mod algorithm_policy;
mod application_type;
mod client_id;
mod client_secret_hash;
mod client_status;
mod encryption_algorithms;
mod event;
mod grant_type;
mod jwks;
mod metadata;
mod metadata_draft;
mod metadata_primitives;
mod post_logout_redirect_uri;
mod redirect_uri;
mod registration_origin;
mod repository;
mod response_type;
#[cfg(test)]
mod restore_tests;
mod scope;
mod scope_catalog;
mod signing_alg;
mod subject_type;
#[cfg(test)]
pub(crate) mod test_support;
mod token_endpoint_auth_method;
mod token_hash;
mod trust_level;

pub use absolute_url::AbsoluteUrl;
pub use actor::Actor;
pub use aggregate::{Client, ClientSnapshot, RegistrationData};
pub use algorithm_policy::{AlgorithmCatalog, AlgorithmPolicy};
pub use application_type::ApplicationType;
pub use client_id::ClientId;
pub use client_secret_hash::ClientSecretHash;
pub use client_status::ClientStatus;
pub use encryption_algorithms::EncryptionAlgorithms;
pub use event::ClientEvent;
pub use grant_type::GrantType;
pub use jwks::{Jwks, JwksSource};
pub use metadata::{ClientMetadata, ValidationContext};
pub use metadata_draft::ClientMetadataDraft;
pub use metadata_primitives::{ClientMetadataPrimitives, EncryptionPrimitives};
pub use post_logout_redirect_uri::PostLogoutRedirectUri;
pub use redirect_uri::{RedirectUri, RedirectUris};
pub use registration_origin::RegistrationOrigin;
pub use repository::ClientRepository;
pub use response_type::ResponseType;
pub use scope::{Scope, ScopeSet};
pub use scope_catalog::ScopeCatalog;
pub use signing_alg::{OptionalSigningAlg, SigningAlg};
pub use subject_type::SubjectType;
pub use token_endpoint_auth_method::TokenEndpointAuthMethod;
pub use token_hash::TokenHash;
pub use trust_level::TrustLevel;
