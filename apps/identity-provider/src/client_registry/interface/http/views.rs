//! Representación JSON de las vistas de administración.

use serde_json::{Map, Value, json};

use crate::client_registry::application::metadata_to_json;
use crate::client_registry::application::queries::{AuditEventView, ClientDetail, ClientSummary};

pub(super) fn summary(summary: &ClientSummary) -> Value {
	let mut out = Map::new();
	out.insert("client_id".into(), summary.client_id.as_str().into());
	if let Some(name) = &summary.client_name {
		out.insert("client_name".into(), name.as_str().into());
	}
	out.insert("status".into(), summary.status.as_str().into());
	out.insert("trust_level".into(), summary.trust_level.as_str().into());
	out.insert("origin".into(), summary.origin.as_str().into());
	out.insert(
		"registered_at".into(),
		summary.registered_at.epoch_secs().into(),
	);
	Value::Object(out)
}

pub(super) fn detail(detail: &ClientDetail) -> Value {
	json!({
		"client_id": detail.client_id.as_str(),
		"status": detail.status.as_str(),
		"trust_level": detail.trust_level.as_str(),
		"origin": detail.origin.as_str(),
		"registered_at": detail.registered_at.epoch_secs(),
		"metadata": metadata_to_json(&detail.metadata),
	})
}

pub(super) fn audit_event(event: &AuditEventView) -> Value {
	let mut out = Map::new();
	out.insert("event_type".into(), event.event_type.as_str().into());
	out.insert("occurred_at".into(), event.occurred_at.epoch_secs().into());
	out.insert("actor_kind".into(), event.actor_kind.as_str().into());
	if let Some(client_id) = &event.actor_client_id {
		out.insert("actor_client_id".into(), client_id.as_str().into());
	}
	out.insert("subject_kind".into(), event.subject_kind.as_str().into());
	out.insert("subject_id".into(), event.subject_id.as_str().into());
	Value::Object(out)
}
