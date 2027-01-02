//! Adaptadores de `audit-and-security`: implementan los puertos de la capa de
//! aplicación y del dominio. Sin reglas de negocio.

mod adapters;
pub mod admin_auth;
pub mod administrator_acl;
pub mod authorization_acl;
mod background;
pub mod client_auth;
pub mod client_registry_acl;
pub mod config;
pub mod consent_acl;
pub mod key_management_acl;
mod membership;
pub mod memory;
mod noop_alert_sink;
pub mod postgres;
mod set_push_http;
mod stream_defaults;
mod system_clock;
mod webhook_http;

pub use adapters::AuditAdapters;
pub use background::{AuditBackground, BackgroundIntervals, PeriodicTask, spawn_periodic};
pub use config::{AuditConfig, AuditConfigError};
pub use membership::{StaticClientMembership, UnionClientMembership};
pub use noop_alert_sink::NoopAlertSink;
pub use set_push_http::{HttpSetPushSender, is_public_address};
pub use stream_defaults::{
	DeferredSetSigner, NoopStreamAuditTrail, UnavailableSetIssuer, UnavailableSetSigner,
};
pub use system_clock::SystemClock;
pub use webhook_http::{
	HttpWebhookSender, InvalidWebhookConfig, WebhookConfig, sign as sign_webhook,
};
