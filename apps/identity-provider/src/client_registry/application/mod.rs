//! Capa de aplicación de `client-registry`.
//!
//! Contiene los puertos (`ports`), el lado de lectura (`queries`), los DTOs
//! de entrada y salida (`dto`) y los casos de uso de registro y de gestión
//! por el propio cliente (RFC 7591, RFC 7592), los de administración, la
//! consulta interna para otros contextos y la auditoría. Cada caso de uso es un
//! handler que recibe sus puertos como `Arc<dyn Port>`: la transacción
//! cubre los agregados que cambia (D-1), los eventos se auditan dentro de
//! ella y se publican después de confirmarla. Depende del dominio y nunca de
//! `infrastructure` ni de `interface`.

mod admin_client_lifecycle;
mod admin_command;
mod admin_error;
mod admin_queries;
mod config;
mod consent_notice_subscriber;
mod delete_client_registration;
pub mod dto;
mod get_client_configuration;
mod internal_lookup;
mod issue_initial_access_token;
pub mod ports;
mod published_events;
pub mod queries;
mod register_client;
mod revoke_initial_access_token;
mod support;
mod update_client_configuration;

pub use admin_client_lifecycle::{
	DemoteClient, PromoteClient, ReactivateClient, RevokeClient, RotateClientSecretByAdmin,
	RotatedClientSecret, SuspendClient,
};
pub use admin_command::AdminClientCommand;
pub use admin_error::AdminError;
pub use admin_queries::{GetClientDetail, ListAuditEvents, ListClients};
pub use config::RegistryConfig;
pub use consent_notice_subscriber::ConsentNoticeSubscriber;
pub use delete_client_registration::{DeleteClientRegistration, DeleteClientRegistrationCommand};
pub use dto::{ClientInformation, RegistrationRequest, metadata_to_json};
pub use get_client_configuration::{GetClientConfiguration, GetClientConfigurationQuery};
pub use internal_lookup::{
	LookupClient, SecretVerification, VerifyClientSecret, VerifyClientSecretCommand,
};
pub use issue_initial_access_token::{IssueInitialAccessToken, IssuedInitialAccessToken};
pub use published_events::{
	CLIENT_AGGREGATE_TYPE, CLIENT_EVENT_SCHEMA_VERSION, is_published, outbox_message,
};
pub use register_client::{RegisterClient, RegisterClientCommand};
pub use revoke_initial_access_token::{RevokeInitialAccessToken, RevokeInitialAccessTokenCommand};
pub use update_client_configuration::{
	UpdateClientConfiguration, UpdateClientConfigurationCommand,
};
