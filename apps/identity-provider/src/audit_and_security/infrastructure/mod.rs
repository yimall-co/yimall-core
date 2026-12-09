//! Adaptadores de `audit-and-security`: implementan los puertos de la capa de
//! aplicación y del dominio. Sin reglas de negocio.

mod adapters;
pub mod admin_auth;
pub mod memory;
mod noop_alert_sink;
pub mod postgres;
mod system_clock;
mod webhook_http;

pub use adapters::AuditAdapters;
pub use noop_alert_sink::NoopAlertSink;
pub use system_clock::SystemClock;
pub use webhook_http::{
	HttpWebhookSender, InvalidWebhookConfig, WebhookConfig, sign as sign_webhook,
};
