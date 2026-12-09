//! Proyección JSON de las claves y de los eventos de auditoría para la API
//! de administración. Solo metadatos: nunca material privado ni parte
//! pública de la clave (FR-032, FR-034).

use serde_json::{Map, Value, json};

use crate::key_management::application::KeyView;
use crate::key_management::domain::{Actor, AuditEvent};
use crate::shared_kernel::Timestamp;

fn insert_date(out: &mut Map<String, Value>, name: &str, date: Option<Timestamp>) {
	if let Some(date) = date {
		out.insert(name.to_owned(), date.epoch_secs().into());
	}
}

/// FR-034: `kid`, `alg`, `use`, estado y las fechas que tenga (segundos
/// desde la época Unix, como la API de `client-registry`).
pub(super) fn key(view: &KeyView) -> Value {
	let mut out = Map::new();
	out.insert("kid".into(), view.kid.as_str().into());
	out.insert("alg".into(), view.algorithm.as_str().into());
	out.insert("use".into(), view.key_use.as_str().into());
	out.insert("status".into(), view.status.as_str().into());
	out.insert("generated_at".into(), view.generated_at.epoch_secs().into());
	insert_date(&mut out, "published_at", view.published_at);
	insert_date(&mut out, "activated_at", view.activated_at);
	insert_date(&mut out, "retired_at", view.retired_at);
	insert_date(&mut out, "expired_at", view.expired_at);
	insert_date(&mut out, "revoked_at", view.revoked_at);
	insert_date(&mut out, "discarded_at", view.discarded_at);
	Value::Object(out)
}

/// FR-035: tipo, `kid`, `alg`, fecha y actor.
pub(super) fn audit_event(event: &AuditEvent) -> Value {
	let mut out = Map::new();
	out.insert("event_type".into(), event.event_type().as_str().into());
	out.insert("kid".into(), event.kid().as_str().into());
	out.insert("alg".into(), event.algorithm().as_str().into());
	out.insert(
		"occurred_at".into(),
		event.occurred_at().epoch_secs().into(),
	);
	out.insert("actor_kind".into(), event.actor().kind().into());
	if let Actor::Administrator(id) = event.actor() {
		out.insert("administrator_id".into(), id.as_str().into());
	}
	Value::Object(out)
}

/// Respuesta de la revocación: la clave revocada y, si los hubo, la
/// descartada y la nueva.
pub(super) fn revocation(
	revoked: &KeyView,
	discarded: Option<&KeyView>,
	replacement: Option<&KeyView>,
) -> Value {
	let mut out = Map::new();
	out.insert("revoked".into(), key(revoked));
	if let Some(discarded) = discarded {
		out.insert("discarded".into(), key(discarded));
	}
	if let Some(replacement) = replacement {
		out.insert("replacement".into(), key(replacement));
	}
	Value::Object(out)
}

/// `{"key": …}`.
pub(super) fn single(view: &KeyView) -> Value {
	json!({ "key": key(view) })
}
