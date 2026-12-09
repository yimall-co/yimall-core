//! Capa de aplicación de `key-management`: casos de uso y puertos.

mod admin_key_queries;
mod algorithm_catalog;
mod bootstrap_keys;
mod custody;
mod decrypt_request_object;
mod discovery;
mod key_admin_error;
mod key_factory;
mod key_inventory;
mod key_operation_error;
mod key_queries;
pub mod ports;
mod published_events;
mod published_jwks;
mod revoke_key;
mod rotate_algorithm;
mod rotation_policy;
mod rotation_scheduler;
mod sign_payload;
#[cfg(test)]
pub(crate) mod test_support;

pub use admin_key_queries::AdminKeyQueries;
pub use algorithm_catalog::{AlgorithmCatalog, GetAlgorithmCatalog, NONE_ALG};
pub use bootstrap_keys::{BootstrapKeys, BootstrapOutcome};
pub use custody::{Custody, DegradedReason};
pub use decrypt_request_object::DecryptRequestObject;
pub use discovery::{DiscoveryComposer, DiscoveryError, RequiredContexts};
pub use key_admin_error::KeyAdminError;
pub use key_inventory::KeyInventory;
pub use key_operation_error::KeyOperationError;
pub use key_queries::{KeyQueries, KeyView};
pub use published_events::{
	KEY_AGGREGATE_TYPE, KEY_EVENT_SCHEMA_VERSION, is_published, outbox_message,
};
pub use published_jwks::PublishedJwks;
pub use revoke_key::{RevokeKey, RevokeOutcome};
pub use rotate_algorithm::RotateAlgorithm;
pub use rotation_policy::POLL_INTERVAL;
pub use rotation_scheduler::{RotationAction, RotationActionKind, RotationScheduler, TickReport};
pub use sign_payload::{SET_TYP, SignPayload, SignRequest};
