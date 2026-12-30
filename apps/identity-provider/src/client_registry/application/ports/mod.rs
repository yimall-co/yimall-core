//! Puertos de la capa de aplicación (ACL y servicios técnicos).
//!
//! Los puertos de escritura de los agregados (`ClientRepository`,
//! `InitialAccessTokenRepository`, `AuditLog`) viven en el dominio; aquí
//! están los que necesita la aplicación y el alcance transaccional que los
//! agrupa (`UnitOfWork`, D-1).

mod admin_authenticator;
mod algorithm_catalog;
mod clock;
mod consent_notices;
mod event_publisher;
mod jwks_fetcher;
mod registration_attempt_log;
mod secret_generator;
mod secret_hasher;
mod unit_of_work;

pub use admin_authenticator::{AdminAuthError, AdminAuthenticator};
pub use algorithm_catalog::AlgorithmCatalogPort;
pub use clock::Clock;
pub use consent_notices::ConsentNotices;
pub use event_publisher::{DomainEvent, EventPublisher};
pub use jwks_fetcher::JwksFetcher;
pub use registration_attempt_log::RegistrationAttemptLog;
pub use secret_generator::{
	ClientSecret, InitialAccessTokenValue, RegistrationAccessToken, SecretGenerator,
};
pub use secret_hasher::SecretHasher;
pub use unit_of_work::{Transaction, UnitOfWork};
