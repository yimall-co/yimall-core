//! Dominio de `audit-and-security`: la copia central de eventos de seguridad,
//! las alertas de detección y los streams SSF.
//! Libre de frameworks, HTTP y E/S.

mod administrator;
mod alert;
mod alert_id;
mod alert_repository;
mod alert_subject;
mod audit_event;
mod audit_event_repository;
mod central_event;
mod client_id;
mod client_ip;
mod credential_change;
mod delivery_endpoint;
mod delivery_method;
mod detection_type;
mod detection_window;
mod error;
mod event_type;
mod ip_block;
mod ip_block_id;
mod ip_block_repository;
mod kid;
mod origin_context;
mod pending_set;
mod pending_set_repository;
mod repository;
mod requested_events;
mod security_event_token;
mod signal_type;
mod stream;
mod stream_repository;
mod stream_status;
mod subject;
mod trusted_proxies;
mod webhook_delivery;
mod webhook_delivery_repository;

pub use administrator::AdministratorId;
pub use alert::{Alert, AlertSnapshot, ThresholdEvidence};
pub use alert_id::AlertId;
pub use alert_repository::AlertRepository;
pub use alert_subject::AlertSubject;
pub use audit_event::{AuditEvent, AuditEventKind, EventActor, NewAuditEvent};
pub use audit_event_repository::AuditEventRepository;
pub use central_event::{CentralEvent, CentralEventSnapshot, NewCentralEvent, RETENTION_SECS};
pub use client_id::ClientId;
pub use client_ip::ClientIp;
pub use credential_change::{ChangeType, CredentialType};
pub use delivery_endpoint::DeliveryEndpoint;
pub use delivery_method::{DeliveryMethod, POLL_URN, PUSH_URN};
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
pub use pending_set::{
	PendingSet, PendingSetSnapshot, SET_DELIVERY_LEASE_SECS, SET_EMISSION_WINDOW_SECS,
	SET_POLL_WINDOW_SECS, SET_PUSH_WINDOW_SECS, SET_SIGN_LEASE_SECS, SetDiscardReason, SetState,
};
pub use pending_set_repository::{AccountClientRepository, PendingSetRepository};
pub use repository::CentralEventRepository;
pub use requested_events::RequestedEvents;
pub use security_event_token::{
	Jti, SET_TYP, SecurityEventToken, SetEnvelope, VERIFICATION_EVENT_URI,
};
pub use signal_type::SignalType;
pub use stream::{Delivery, Stream, StreamError, StreamSnapshot};
pub use stream_repository::StreamRepository;
pub use stream_status::StreamStatus;
pub use subject::Subject;
pub use trusted_proxies::TrustedProxies;
pub use webhook_delivery::{
	WEBHOOK_LEASE_SECS, WEBHOOK_MAX_BACKOFF_SECS, WEBHOOK_TIMEOUT_SECS, WebhookDelivery,
	WebhookDeliverySnapshot, retry_delay_secs,
};
pub use webhook_delivery_repository::WebhookDeliveryRepository;
