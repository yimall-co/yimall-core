//! Generación de las señales SSF a partir de los eventos guardados (US-014 a
//! US-018; FR-046, FR-051 a FR-057, FR-064, FR-070, FR-077 a FR-081, FR-087; BR-015,
//! BR-016, BR-022, BR-023).
//!
//! No abre su propia transacción: corre **dentro de la transacción de la
//! ingesta**, después de la copia y de las detecciones, de modo que la copia,
//! las alertas y los SETs pendientes se confirman o se descartan juntos
//! (ADR-004): una señal no se pierde por un fallo de almacenamiento (la
//! ingesta entera se reintenta). La firma ocurre después de confirmar y con
//! reintentos ([`SetSigning`]).
//!
//! # Destinatarios (BR-015)
//!
//! - `session-revoked`: los pares (`sub`, `client_id`) que trae el evento.
//! - `credential-change`, `account-enabled`, `credential-compromise`: la
//!   consulta de pertenencia **al emitir** (FR-053, FR-056, FR-057; ver la
//!   duda sobre BR-015 «estado anterior»). `credential-change` suma además
//!   los `client_id` de la revocación de `authorization` «cambio de
//!   contraseña» **si ya está guardada y trae la misma `correlation_id`**; no
//!   se espera ni se difiere.
//! - `account-disabled`: los `client_id` del evento, que se guardan para el
//!   `sub` (FR-054, FR-080).
//! - `account-purged`: los `client_id` del evento de `authorization` más los
//!   guardados (FR-055); con el evento de eliminación de
//!   `identity-and-accounts`, los guardados (FR-087). Se olvidan al usarlos.
//!
//! Solo se genera SET para destinatarios con stream cuyo cliente sea elegible
//! (FR-051) y que haya pedido ese tipo (FR-046). Con el stream `paused` o
//! `disabled` el SET se descarta, sin acumularse, y se audita (FR-064,
//! FR-070).
//!
//! # Claves provisionales de la carga (decisión 13)
//!
//! Además de `sub` y `client_id`: `client_ids` (arreglo de textos, más de un
//! cliente), `account_state` (`desactivada`, `en borrado` o `borrada`,
//! BR-023; `activa` o `desactivada` al cancelar un borrado, FR-081) y
//! `correlation_id` (une `credential-change` con su revocación).
//! Un evento de baja de cuenta **sin** `account_state` no genera ninguna
//! señal RISC `account-*` (FR-054).

use std::sync::Arc;

use serde_json::Value;

use super::ports::{
	ClientEligibility, ClientMembershipQuery, EligibilityError, StreamAuditKind, StreamAuditTrail,
	Transaction,
};
use super::set_signing::SetSigning;
use super::signal_rules::{SignalRules, SignalSource};
use super::stream_audit::emit_set;
use crate::audit_and_security::domain::{
	Alert, AlertSubject, CentralEvent, ClientId, CredentialType, DetectionType, Jti, OriginContext,
	PendingSet, SecurityEventToken, SetEnvelope, SignalType, StreamStatus, Subject,
};
use crate::shared_kernel::{DomainError, Timestamp};

/// Una señal por calcular: a quién y con qué propiedades.
struct Signal {
	kind: SignalType,
	sub: Subject,
	recipients: Vec<ClientId>,
	properties: Vec<(&'static str, &'static str)>,
	event_timestamp: Timestamp,
}

/// Lo que la generación deja para después de confirmar.
#[derive(Debug, Default)]
pub struct SignalBatch {
	/// SETs generados (pendientes de firma).
	issued: usize,
	/// SETs descartados por el estado del stream: (`client_id`, `jti`).
	discarded: Vec<(ClientId, Jti)>,
}

impl SignalBatch {
	/// SETs que quedaron pendientes en esta transacción.
	pub fn issued(&self) -> usize {
		self.issued
	}

	/// SETs descartados por el estado del stream en esta transacción.
	pub fn discarded(&self) -> usize {
		self.discarded.len()
	}
}

pub struct GenerateSignals {
	rules: SignalRules,
	issuer: String,
	membership: Arc<dyn ClientMembershipQuery>,
	eligibility: Arc<dyn ClientEligibility>,
	signing: Arc<SetSigning>,
	audit: Arc<dyn StreamAuditTrail>,
}

impl GenerateSignals {
	/// `issuer` es el `issuer` del Identity Provider (claim `iss`, FR-050).
	pub fn new(
		rules: SignalRules,
		issuer: impl Into<String>,
		membership: Arc<dyn ClientMembershipQuery>,
		eligibility: Arc<dyn ClientEligibility>,
		signing: Arc<SetSigning>,
		audit: Arc<dyn StreamAuditTrail>,
	) -> Self {
		Self {
			rules,
			issuer: issuer.into(),
			membership,
			eligibility,
			signing,
			audit,
		}
	}

	pub fn rules(&self) -> &SignalRules {
		&self.rules
	}

	/// Genera, en `tx` (sin confirmar), los SETs que `event` y las alertas
	/// `raised` por él originan. Un error es transitorio: la ingesta entera
	/// se reintenta.
	pub async fn generate(
		&self,
		tx: &mut dyn Transaction,
		event: &CentralEvent,
		raised: &[Alert],
		now: Timestamp,
	) -> Result<SignalBatch, DomainError> {
		let mut signals = self.signals_of_event(tx, event, now).await?;
		for alert in raised {
			signals.extend(self.signals_of_alert(alert).await?);
		}
		let mut batch = SignalBatch::default();
		for signal in &signals {
			for client_id in &signal.recipients {
				self.deliver(tx, signal, client_id, now, &mut batch).await?;
			}
		}
		Ok(batch)
	}

	/// Tras confirmar: audita los SETs descartados (FR-064, FR-070, FR-068) e
	/// intenta firmar los nuevos. Nada de esto deshace la ingesta: un SET sin
	/// firmar sigue pendiente y se reintenta.
	pub async fn finish(&self, batch: &SignalBatch, now: Timestamp) {
		for (client_id, jti) in &batch.discarded {
			emit_set(
				self.audit.as_ref(),
				StreamAuditKind::SetDiscardedStreamNotEnabled,
				client_id,
				jti.as_str(),
				now,
			)
			.await;
		}
		if batch.issued > 0 && self.signing.run_once().await.is_err() {
			eprintln!("audit-and-security: no se pudieron firmar ahora los SETs nuevos");
		}
	}

	async fn signals_of_event(
		&self,
		tx: &mut dyn Transaction,
		event: &CentralEvent,
		now: Timestamp,
	) -> Result<Vec<Signal>, DomainError> {
		let Some(source) = self.rules.classify(event) else {
			return Ok(Vec::new());
		};
		// Todas las señales son sobre un usuario: sin `sub` no hay a quién
		// señalar.
		let Some(sub) = event.subject().cloned() else {
			return Ok(Vec::new());
		};
		let at = event.occurred_at();
		let signal = |kind, recipients, properties| Signal {
			kind,
			sub: sub.clone(),
			recipients,
			properties,
			event_timestamp: at,
		};
		Ok(match source {
			SignalSource::PasswordChangeRevocation => Vec::new(),
			SignalSource::SessionRevocation => vec![signal(
				SignalType::SessionRevoked,
				event_clients(event),
				Vec::new(),
			)],
			SignalSource::AccountRemoval => match account_state(event) {
				// Sin estado (cierre de sesión de `authentication`): ninguna
				// señal RISC `account-*` (FR-054, FR-055, FR-080).
				None => Vec::new(),
				Some(AccountState::Deactivated | AccountState::PendingDeletion) => {
					let clients = event_clients(event);
					// FR-054, FR-080: se guardan aunque algún stream no los
					// reciba. Después ya no quedan tokens que los indiquen.
					tx.account_clients().remember(&sub, &clients, now).await?;
					vec![signal(SignalType::AccountDisabled, clients, Vec::new())]
				}
				Some(AccountState::Deleted) => {
					let mut clients = event_clients(event);
					merge(&mut clients, take_remembered(tx, &sub).await?);
					// FR-055: sin `client_id` guardados ni del evento, no hay SET.
					vec![signal(SignalType::AccountPurged, clients, Vec::new())]
				}
			},
			SignalSource::CredentialChange(credential, change) => {
				let mut clients = self.members(&sub).await?;
				if credential == CredentialType::Password {
					merge(&mut clients, self.correlated_revocation(tx, event).await?);
				}
				vec![signal(
					SignalType::CredentialChange,
					clients,
					vec![
						("credential_type", credential.as_str()),
						("change_type", change.as_str()),
					],
				)]
			}
			SignalSource::AccountErasure => vec![signal(
				SignalType::AccountPurged,
				take_remembered(tx, &sub).await?,
				Vec::new(),
			)],
			// FR-081: se canceló el borrado, pero la cuenta sigue deshabilitada.
			SignalSource::AccountReactivation
				if matches!(account_state(event), Some(AccountState::Deactivated)) =>
			{
				Vec::new()
			}
			SignalSource::AccountReactivation => vec![signal(
				SignalType::AccountEnabled,
				self.members(&sub).await?,
				Vec::new(),
			)],
		})
	}

	/// FR-057: la alerta «muchas IP, una cuenta» origina `credential-compromise`.
	async fn signals_of_alert(&self, alert: &Alert) -> Result<Vec<Signal>, DomainError> {
		let (DetectionType::AccountManyIps, AlertSubject::Account(sub)) =
			(alert.detection(), alert.subject())
		else {
			return Ok(Vec::new());
		};
		Ok(vec![Signal {
			kind: SignalType::CredentialCompromise,
			sub: sub.clone(),
			recipients: self.members(sub).await?,
			properties: vec![("credential_type", CredentialType::Password.as_str())],
			event_timestamp: alert.raised_at(),
		}])
	}

	/// Consulta de pertenencia «al emitir». Si no responde, la ingesta se
	/// reintenta (BR-025).
	async fn members(&self, sub: &Subject) -> Result<Vec<ClientId>, DomainError> {
		let mut clients = Vec::new();
		merge(
			&mut clients,
			self.membership
				.clients_of(sub)
				.await
				.map_err(|_| DomainError::unavailable("la consulta de pertenencia falló"))?,
		);
		Ok(clients)
	}

	/// `client_id` de la revocación de `authorization` «cambio de contraseña»
	/// del mismo cambio, si ya está guardada y la une una `correlation_id`
	/// explícita de la carga. Si no, nada: no se espera ni se difiere.
	async fn correlated_revocation(
		&self,
		tx: &mut dyn Transaction,
		event: &CentralEvent,
	) -> Result<Vec<ClientId>, DomainError> {
		let Some(Value::String(correlation)) = event.payload().get("correlation_id") else {
			return Ok(Vec::new());
		};
		let revocations = tx
			.correlated_events()
			.with_correlation(
				OriginContext::Authorization,
				self.rules.password_change_revocation_types(),
				correlation,
			)
			.await?;
		let mut clients = Vec::new();
		for revocation in revocations
			.iter()
			.filter(|revocation| revocation.subject() == event.subject())
		{
			merge(&mut clients, event_clients(revocation));
		}
		Ok(clients)
	}

	/// Un SET para un destinatario, o su descarte (FR-051, FR-046, FR-064,
	/// FR-070).
	async fn deliver(
		&self,
		tx: &mut dyn Transaction,
		signal: &Signal,
		client_id: &ClientId,
		now: Timestamp,
		batch: &mut SignalBatch,
	) -> Result<(), DomainError> {
		let Some(stream) = tx.streams().lock_by_client(client_id).await? else {
			return Ok(());
		};
		match self.eligibility.check(client_id).await {
			Ok(()) => {}
			Err(EligibilityError::Ineligible) => return Ok(()),
			Err(EligibilityError::Unavailable) => {
				return Err(DomainError::unavailable(
					"la consulta de elegibilidad no está disponible",
				));
			}
		}
		// FR-046: solo lo que el cliente pidió y BR-016 permite.
		if !stream.delivered_events().contains(&signal.kind) {
			return Ok(());
		}
		let jti = Jti::generate()?;
		if stream.status() != StreamStatus::Enabled {
			batch.discarded.push((client_id.clone(), jti));
			return Ok(());
		}
		let token = SecurityEventToken::signal(
			SetEnvelope {
				issuer: &self.issuer,
				jti,
				audience: client_id.clone(),
				issued_at: now,
			},
			signal.kind,
			&signal.sub,
			signal.event_timestamp,
			&signal.properties,
		)
		.map_err(|_| DomainError::unavailable("no se pudo preparar el SET"))?;
		tx.pending_sets()
			.insert(&PendingSet::issue(&token, now))
			.await?;
		batch.issued += 1;
		Ok(())
	}
}

/// Los `client_id` guardados al darse de baja la cuenta (FR-054, FR-080),
/// que se olvidan.
async fn take_remembered(
	tx: &mut dyn Transaction,
	sub: &Subject,
) -> Result<Vec<ClientId>, DomainError> {
	let stored = tx.account_clients().recall(sub).await?;
	tx.account_clients().forget(sub).await?;
	Ok(stored)
}

/// Estado alcanzado por la cuenta (BR-023), con los literales de la SPEC.
enum AccountState {
	Deactivated,
	PendingDeletion,
	Deleted,
}

fn account_state(event: &CentralEvent) -> Option<AccountState> {
	match event.payload().get("account_state")?.as_str()? {
		"desactivada" => Some(AccountState::Deactivated),
		"en borrado" => Some(AccountState::PendingDeletion),
		"borrada" => Some(AccountState::Deleted),
		_ => None,
	}
}

/// `client_id` del evento: el de primer nivel y los de `client_ids`; los
/// malformados se ignoran (la copia ya se guardó).
fn event_clients(event: &CentralEvent) -> Vec<ClientId> {
	let mut clients: Vec<ClientId> = event.client_id().cloned().into_iter().collect();
	if let Some(Value::Array(items)) = event.payload().get("client_ids") {
		let listed = items
			.iter()
			.filter_map(Value::as_str)
			.filter_map(|raw| ClientId::parse(raw).ok());
		merge(&mut clients, listed);
	}
	clients
}

/// Añade a `into` los de `more` que no estén, conservando el orden.
fn merge(into: &mut Vec<ClientId>, more: impl IntoIterator<Item = ClientId>) {
	for client in more {
		if !into.contains(&client) {
			into.push(client);
		}
	}
}

#[cfg(test)]
mod tests;
