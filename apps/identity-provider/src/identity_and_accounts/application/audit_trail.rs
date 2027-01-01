//! Registro de un hecho en la auditoría local y en el *outbox* (US-022,
//! US-025, FR-073, FR-107, BR-033).
//!
//! Los dos se escriben en la **misma transacción** que el hecho: o quedan los
//! tres o ninguno. La auditoría local es la fuente de verdad; el evento del
//! *outbox* lleva su mismo identificador de origen (UUID v4 que asigna el
//! escritor del outbox), que los suscriptores usan para descartar duplicados.
//!
//! # Carga del evento publicado
//!
//! Objeto JSON de primer nivel (contrato provisional con `audit-and-security`,
//! que lee `sub` e `ip` y guarda el resto tal cual): `event_type`, `sub`,
//! `actor` (`{kind, id?}`), `occurred_at` (segundos Unix) y, si se conocen,
//! `ip` y `user_agent`. Nunca datos del perfil, contraseñas, códigos, secretos
//! ni tokens. `account_deletion_canceled` lleva además `account_state`: el estado
//! al que volvió la cuenta, `activa` o `desactivada` (FR-107). No lleva
//! `client_ids` ni `correlation_id`: ningún evento los necesita.

use std::sync::Arc;

use serde_json::{Map, Value, json};

use super::ports::{Transaction, UnitOfWork};
use crate::identity_and_accounts::domain::AccountAuditEvent;
use crate::outbox::NewOutboxMessage;
use crate::shared_kernel::DomainError;

/// Versión del contrato de los eventos publicados (ADR-004: dentro de una
/// versión solo se permiten cambios aditivos).
pub const IDENTITY_EVENT_SCHEMA_VERSION: u16 = 1;
/// Tipo de agregado de los eventos de cuenta; su identificador es el `sub`.
pub const ACCOUNT_AGGREGATE_TYPE: &str = "account";

/// El evento del *outbox* de un evento de auditoría, o `None` si no se
/// publica (`audit_queried`, `account_notice_failed` y `profile_updated`
/// quedan en local) o no tiene `sub`.
pub fn outbox_message(event: &AccountAuditEvent) -> Option<NewOutboxMessage> {
	if !event.kind().is_published() {
		return None;
	}
	let subject = event.subject()?;
	let mut actor = Map::new();
	actor.insert("kind".into(), event.actor().kind_name().into());
	if let Some(id) = event.actor().value() {
		actor.insert("id".into(), id.into());
	}
	let mut payload = json!({
		"event_type": event.kind().as_str(),
		"sub": subject.as_str(),
		"actor": Value::Object(actor),
		"occurred_at": event.occurred_at().epoch_secs(),
	});
	if let Some(ip) = event.ip() {
		payload["ip"] = ip.to_string().into();
	}
	if let Some(user_agent) = event.user_agent() {
		payload["user_agent"] = user_agent.as_str().into();
	}
	Some(NewOutboxMessage {
		schema_version: IDENTITY_EVENT_SCHEMA_VERSION,
		event_type: event.kind().as_str().to_owned(),
		aggregate_type: ACCOUNT_AGGREGATE_TYPE.to_owned(),
		aggregate_id: subject.as_str().to_owned(),
		payload,
		occurred_at: event.occurred_at(),
	})
}

/// Guarda el evento en el *outbox* (si se publica) y en la auditoría local,
/// dentro de `tx`, sin confirmar.
pub(super) async fn record(
	tx: &mut dyn Transaction,
	event: AccountAuditEvent,
) -> Result<(), DomainError> {
	record_with_state(tx, event, None).await
}

/// Como [`record`]; el evento publicado lleva además el estado de la cuenta.
pub(super) async fn record_with_state(
	tx: &mut dyn Transaction,
	event: AccountAuditEvent,
	account_state: Option<&'static str>,
) -> Result<(), DomainError> {
	let event = match outbox_message(&event) {
		Some(mut message) => {
			if let Some(state) = account_state {
				message.payload["account_state"] = state.into();
			}
			let id = tx.outbox().enqueue(message).await?;
			event.with_source_event_id(id.as_str())
		}
		None => event,
	};
	tx.audit().append(&event).await
}

/// Registra un hecho que ya ocurrió y no tiene transacción propia (una
/// lectura o un rechazo): abre una transacción mínima, escribe y confirma.
pub(super) async fn record_alone(
	unit_of_work: &Arc<dyn UnitOfWork>,
	event: AccountAuditEvent,
) -> Result<(), DomainError> {
	let mut tx = unit_of_work.begin().await?;
	record(tx.as_mut(), event).await?;
	tx.commit().await
}

/// Como [`record_alone`] pero **sin propagar el fallo**: la auditoría de una
/// lectura o de un rechazo no niega el resultado ya decidido (decisión menor
/// de T-05). Deja una línea sin datos en el registro de operación.
pub(super) async fn record_best_effort(
	unit_of_work: &Arc<dyn UnitOfWork>,
	event: AccountAuditEvent,
) {
	if record_alone(unit_of_work, event).await.is_err() {
		eprintln!("identity-and-accounts: no se pudo auditar un hecho de la cuenta");
	}
}

#[cfg(test)]
mod tests {
	use super::*;
	use crate::identity_and_accounts::domain::{
		AccountId, AdministratorId, AuditActor, AuditKind, RequestContext, SourceIp,
	};
	use crate::shared_kernel::Timestamp;

	fn event(kind: AuditKind, ctx: &RequestContext) -> AccountAuditEvent {
		let sub = AccountId::generate().unwrap();
		AccountAuditEvent::of_account(
			kind,
			sub.clone(),
			AuditActor::Account(sub),
			ctx,
			Timestamp::from_epoch_secs(42),
		)
	}

	// Decisión 13 / FR-107: tipo, agregado, versión y carga mínima
	#[test]
	fn the_message_carries_the_literal_the_aggregate_and_the_minimal_payload() {
		let ip = SourceIp::new("::ffff:203.0.113.7".parse().unwrap());
		let ctx = RequestContext::none().with_ip(ip).with_user_agent("curl/8");
		let e = event(AuditKind::CredentialsRejected, &ctx);
		let sub = e.subject().unwrap().as_str().to_owned();
		let message = outbox_message(&e).unwrap();
		assert_eq!(message.schema_version, 1);
		assert_eq!(message.event_type, "credentials_rejected");
		assert_eq!(message.aggregate_type, "account");
		assert_eq!(message.aggregate_id, sub);
		assert_eq!(
			message.payload,
			json!({
				"event_type": "credentials_rejected",
				"sub": sub,
				"actor": {"kind": "account", "id": sub},
				"occurred_at": 42,
				"ip": "203.0.113.7",
				"user_agent": "curl/8",
			})
		);
	}

	// FR-105: sin IP ni navegador, la carga no los trae
	#[test]
	fn absent_ip_and_agent_are_absent_from_the_payload() {
		let e = AccountAuditEvent::of_account(
			AuditKind::AccountQueried,
			AccountId::generate().unwrap(),
			AuditActor::context("authorization").unwrap(),
			&RequestContext::none(),
			Timestamp::from_epoch_secs(1),
		);
		let payload = outbox_message(&e).unwrap().payload;
		assert!(payload.get("ip").is_none() && payload.get("user_agent").is_none());
		assert_eq!(
			payload["actor"],
			json!({"kind": "context", "id": "authorization"})
		);
		let system = AccountAuditEvent::of_account(
			AuditKind::EmailVerified,
			AccountId::generate().unwrap(),
			AuditActor::System,
			&RequestContext::none(),
			Timestamp::from_epoch_secs(1),
		);
		assert_eq!(
			outbox_message(&system).unwrap().payload["actor"],
			json!({"kind": "system"})
		);
	}

	// La consulta y el fallo de un aviso quedan en local; el resto se publica
	#[test]
	fn only_the_published_kinds_have_a_message() {
		for kind in AuditKind::ALL {
			let e = event(kind, &RequestContext::none());
			assert_eq!(
				outbox_message(&e).is_some(),
				!matches!(
					kind,
					AuditKind::AuditQueried
						| AuditKind::AccountNoticeFailed
						| AuditKind::ProfileUpdated
				),
				"{kind:?}"
			);
		}
		let queried = AccountAuditEvent::audit_queried(
			AdministratorId::parse("admin-1").unwrap(),
			None,
			&RequestContext::none(),
			Timestamp::from_epoch_secs(1),
		);
		assert!(outbox_message(&queried).is_none());
	}

	// El mensaje nunca lleva claves de perfil ni de credenciales
	#[test]
	fn the_payload_has_only_the_documented_top_level_keys() {
		let ctx = RequestContext::none()
			.with_ip(SourceIp::new("203.0.113.7".parse().unwrap()))
			.with_user_agent("ua");
		for kind in AuditKind::ALL.into_iter().filter(AuditKind::is_published) {
			let payload = outbox_message(&event(kind, &ctx)).unwrap().payload;
			let mut keys: Vec<&str> = payload
				.as_object()
				.unwrap()
				.keys()
				.map(String::as_str)
				.collect();
			keys.sort_unstable();
			assert_eq!(
				keys,
				[
					"actor",
					"event_type",
					"ip",
					"occurred_at",
					"sub",
					"user_agent"
				],
				"{kind:?}"
			);
		}
	}
}
