//! Dominio de `audit-and-security`: la copia central de eventos de seguridad
//! y las alertas de detección.
//! Libre de frameworks, HTTP y E/S.

mod administrator;
mod alert;
mod alert_id;
mod alert_repository;
mod alert_subject;
mod central_event;
mod client_id;
mod client_ip;
mod detection_type;
mod detection_window;
mod error;
mod event_type;
mod ip_block;
mod ip_block_id;
mod ip_block_repository;
mod kid;
mod origin_context;
mod repository;
mod subject;
mod webhook_delivery;
mod webhook_delivery_repository;

pub use administrator::AdministratorId;
pub use alert::{Alert, AlertSnapshot, ThresholdEvidence};
pub use alert_id::AlertId;
pub use alert_repository::AlertRepository;
pub use alert_subject::AlertSubject;
pub use central_event::{CentralEvent, CentralEventSnapshot, NewCentralEvent, RETENTION_SECS};
pub use client_id::ClientId;
pub use client_ip::ClientIp;
pub use detection_type::{
	ACCOUNT_MANY_IPS_WINDOW_SECS, DetectionType, IP_MANY_ACCOUNTS_WINDOW_SECS,
	OperationalFailureKind, Threshold, WebhookAlertType,
};
pub use detection_window::DetectionWindow;
pub use error::InvalidValue;
pub use event_type::EventType;
pub use ip_block::{BlockEndCause, IP_BLOCK_DURATION_SECS, IpBlock, IpBlockEnd, IpBlockSnapshot};
pub use ip_block_id::IpBlockId;
pub use ip_block_repository::IpBlockRepository;
pub use kid::Kid;
pub use origin_context::OriginContext;
pub use repository::CentralEventRepository;
pub use subject::Subject;
pub use webhook_delivery::{
	WEBHOOK_LEASE_SECS, WEBHOOK_MAX_BACKOFF_SECS, WEBHOOK_TIMEOUT_SECS, WebhookDelivery,
	WebhookDeliverySnapshot, retry_delay_secs,
};
pub use webhook_delivery_repository::WebhookDeliveryRepository;
