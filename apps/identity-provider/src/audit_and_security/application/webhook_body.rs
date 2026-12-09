//! Cuerpo JSON del webhook de una alerta (FR-018, FR-074, FR-075, BR-021).

use serde_json::{Map, Value, json};

use super::instant::format_rfc3339;
use crate::audit_and_security::domain::Alert;
use crate::shared_kernel::DomainError;

/// Cuerpo del POST: `id`, `type` (FR-074), `subject` (solo la clave que
/// aplica: `ip`, `sub`, `client_id` o `kid`), `window_start` y `window_end`
/// (solo en las detecciones de umbral) y `occurred_at`, los tres en RFC 3339
/// UTC (FR-075). Se serializa una sola vez al crear la entrega: ese texto es
/// el que se firma y el que se reenvía en cada reintento.
pub(super) fn webhook_body(alert: &Alert) -> Result<String, DomainError> {
	let kind = alert
		.webhook_type()
		.ok_or_else(|| DomainError::unavailable("la alerta no tiene tipo de webhook"))?;
	let mut body = Map::new();
	body.insert("id".into(), alert.id().as_str().into());
	body.insert("type".into(), kind.as_str().into());
	body.insert(
		"subject".into(),
		json!({ alert.subject().kind_name(): alert.subject().value() }),
	);
	if let Some(window) = alert.window() {
		body.insert(
			"window_start".into(),
			Value::String(format_rfc3339(window.start())),
		);
		body.insert(
			"window_end".into(),
			Value::String(format_rfc3339(window.end())),
		);
	}
	body.insert(
		"occurred_at".into(),
		Value::String(format_rfc3339(alert.raised_at())),
	);
	serde_json::to_string(&Value::Object(body))
		.map_err(|_| DomainError::unavailable("no se pudo serializar el webhook"))
}

#[cfg(test)]
mod tests {
	use super::*;
	use crate::audit_and_security::domain::{
		AlertId, AlertSubject, ClientId, ClientIp, DetectionType, Kid, OperationalFailureKind,
		Subject,
	};
	use crate::shared_kernel::Timestamp;

	const SUB: &str = "7f3c2a10-1b2c-4d3e-8f4a-5b6c7d8e9f00";
	/// 2026-12-07T10:15:00Z.
	const T: i64 = 1_796_638_500;

	fn id() -> AlertId {
		AlertId::parse("00000000-0000-4000-8000-000000000001").unwrap()
	}

	fn body_of(alert: &Alert) -> Value {
		serde_json::from_str(&webhook_body(alert).unwrap()).unwrap()
	}

	// FR-018, FR-075: ventana y ocurrencia en RFC 3339 UTC
	#[test]
	fn a_threshold_alert_carries_its_window_in_rfc3339() {
		let alert = Alert::raise_threshold(
			id(),
			DetectionType::IpManyAccounts,
			AlertSubject::Ip(ClientIp::parse("203.0.113.7").unwrap()),
			50,
			20,
			Timestamp::from_epoch_secs(T),
		)
		.unwrap();
		assert_eq!(
			body_of(&alert),
			json!({
				"id": "00000000-0000-4000-8000-000000000001",
				"type": "ip_many_accounts",
				"subject": {"ip": "203.0.113.7"},
				"window_start": "2026-12-07T10:00:00Z",
				"window_end": "2026-12-07T10:15:00Z",
				"occurred_at": "2026-12-07T10:15:00Z",
			})
		);
	}

	// FR-074: los cinco valores de `type` y el campo del sujeto que aplica
	#[test]
	fn each_detection_maps_to_its_type_and_subject_field() {
		let now = Timestamp::from_epoch_secs(T);
		let account = Alert::raise_threshold(
			id(),
			DetectionType::AccountManyIps,
			AlertSubject::Account(Subject::parse(SUB).unwrap()),
			50,
			10,
			now,
		)
		.unwrap();
		let fact = |detection, subject, kind| {
			Alert::raise_fact(id(), detection, subject, kind, now).unwrap()
		};
		let reuse = fact(
			DetectionType::CredentialReuse,
			AlertSubject::Client(ClientId::parse("app-fletes").unwrap()),
			None,
		);
		let kid = || AlertSubject::Key(Kid::parse("k-2026-12").unwrap());
		let rotation = fact(
			DetectionType::OperationalFailure,
			kid(),
			Some(OperationalFailureKind::RotationFailure),
		);
		let limit = fact(
			DetectionType::OperationalFailure,
			kid(),
			Some(OperationalFailureKind::LimitDisable),
		);
		let cases = [
			(&account, "account_many_ips", json!({"sub": SUB})),
			(
				&reuse,
				"credential_reuse",
				json!({"client_id": "app-fletes"}),
			),
			(
				&rotation,
				"key_rotation_failure",
				json!({"kid": "k-2026-12"}),
			),
			(&limit, "key_disabled_by_limit", json!({"kid": "k-2026-12"})),
		];
		for (alert, kind, subject) in cases {
			let body = body_of(alert);
			assert_eq!(body["type"], kind);
			assert_eq!(body["subject"], subject);
			assert_eq!(body["occurred_at"], "2026-12-07T10:15:00Z");
		}
	}

	// FR-018: sin ventana en las detecciones por hecho
	#[test]
	fn a_fact_alert_has_no_window_fields() {
		let alert = Alert::raise_fact(
			id(),
			DetectionType::CredentialReuse,
			AlertSubject::Client(ClientId::parse("app-fletes").unwrap()),
			None,
			Timestamp::from_epoch_secs(T),
		)
		.unwrap();
		let body = body_of(&alert);
		assert!(body.get("window_start").is_none() && body.get("window_end").is_none());
	}
}
