//! Entrega poll de SETs (US-020, RFC 8936, FR-037, FR-061, FR-068, BR-017,
//! BR-020, decisión 15).
//!
//! `POST /ssf/poll` autentica **antes** de leer el cuerpo (FR-037). Solo
//! atiende a clientes con un stream `enabled` de entrega poll. Cuerpo:
//! `{"maxEvents"?, "returnImmediately"?, "ack"?: [jti], "setErrs"?:
//! {jti: {err, description}}}`; respuesta `{"sets": {jti: jws},
//! "moreAvailable": bool}`.
//!
//! - `maxEvents`: 100 por omisión, tope 1000 (más se recorta), 0 = solo
//!   acuses (respuesta sin SETs).
//! - `returnImmediately`: se acepta y se **ignora** (siempre inmediato; sin
//!   long-polling), pero un valor que no sea booleano es `invalid_request`.
//! - `ack`: marca como entregado cada SET propio y pendiente (idempotente);
//!   un `jti` ajeno, desconocido o ya resuelto se ignora sin revelar si
//!   existe. Cada acuse efectivo se audita (FR-068).
//! - `setErrs`: se acepta; por cada SET propio se audita solo el `jti` (ni el
//!   código ni la descripción libre se copian) y ese SET no se reenvía en esta
//!   respuesta.

use std::collections::BTreeSet;
use std::sync::Arc;

use serde_json::{Map, Value};

use super::ports::{
	AuditActor, ClientAuthenticator, ClientEligibility, Clock, PendingSetStore, StreamAuditKind,
	StreamAuditTrail, StreamQueries,
};
use super::stream_audit::emit_set_by;
use super::stream_client_error::StreamClientError;
use crate::audit_and_security::domain::{ClientId, DeliveryMethod, Jti, SetState, StreamStatus};

/// `maxEvents` por omisión (decisión 15).
pub const DEFAULT_MAX_EVENTS: u32 = 100;
/// Tope de `maxEvents` (decisión 15).
pub const MAX_EVENTS_CAP: u32 = 1000;
/// Tope de entradas de `ack` y de `setErrs` por solicitud.
const MAX_LISTED: usize = 1000;

/// Solicitud de poll ya interpretada.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PollRequest {
	pub max_events: u32,
	pub ack: Vec<String>,
	pub set_errs: Vec<String>,
}

impl PollRequest {
	/// Interpreta el cuerpo. Un cuerpo vacío equivale a `{}`; lo demás exige
	/// un objeto JSON con los tipos de RFC 8936.
	pub fn from_json(body: &[u8]) -> Result<Self, StreamClientError> {
		let invalid = |field| StreamClientError::InvalidRequest(field);
		let root = if body.iter().all(u8::is_ascii_whitespace) {
			Map::new()
		} else {
			match serde_json::from_slice(body).map_err(|_| invalid("body"))? {
				Value::Object(root) => root,
				_ => return Err(invalid("body")),
			}
		};
		let max_events = match root.get("maxEvents") {
			None | Some(Value::Null) => DEFAULT_MAX_EVENTS,
			Some(value) => {
				let requested = value.as_u64().ok_or(invalid("maxEvents"))?;
				u32::try_from(requested.min(u64::from(MAX_EVENTS_CAP)))
					.map_err(|_| invalid("maxEvents"))?
			}
		};
		match root.get("returnImmediately") {
			None | Some(Value::Null | Value::Bool(_)) => {}
			Some(_) => return Err(invalid("returnImmediately")),
		}
		let ack = match root.get("ack") {
			None | Some(Value::Null) => Vec::new(),
			Some(Value::Array(items)) if items.len() <= MAX_LISTED => items
				.iter()
				.map(|item| item.as_str().map(str::to_owned).ok_or(invalid("ack")))
				.collect::<Result<Vec<_>, _>>()?,
			Some(_) => return Err(invalid("ack")),
		};
		let set_errs = match root.get("setErrs") {
			None | Some(Value::Null) => Vec::new(),
			Some(Value::Object(errors)) if errors.len() <= MAX_LISTED => {
				if errors.values().any(|entry| !entry.is_object()) {
					return Err(invalid("setErrs"));
				}
				errors.keys().cloned().collect()
			}
			Some(_) => return Err(invalid("setErrs")),
		};
		Ok(Self {
			max_events,
			ack,
			set_errs,
		})
	}
}

/// Respuesta del poll.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PollOutcome {
	/// `(jti, JWS)` de los SETs pendientes, del más antiguo al más reciente.
	pub sets: Vec<(String, String)>,
	pub more_available: bool,
}

pub struct PollSets {
	authenticator: Arc<dyn ClientAuthenticator>,
	eligibility: Arc<dyn ClientEligibility>,
	streams: Arc<dyn StreamQueries>,
	store: Arc<dyn PendingSetStore>,
	audit: Arc<dyn StreamAuditTrail>,
	clock: Arc<dyn Clock>,
}

impl PollSets {
	pub fn new(
		authenticator: Arc<dyn ClientAuthenticator>,
		eligibility: Arc<dyn ClientEligibility>,
		streams: Arc<dyn StreamQueries>,
		store: Arc<dyn PendingSetStore>,
		audit: Arc<dyn StreamAuditTrail>,
		clock: Arc<dyn Clock>,
	) -> Self {
		Self {
			authenticator,
			eligibility,
			streams,
			store,
			audit,
			clock,
		}
	}

	/// FR-061. Autentica y comprueba la elegibilidad (401/403/503) antes de
	/// leer el cuerpo; luego exige un stream `enabled` con entrega poll.
	pub async fn poll(
		&self,
		authorization: Option<&str>,
		body: &[u8],
	) -> Result<PollOutcome, StreamClientError> {
		let identity = self.authenticator.authenticate(authorization).await?;
		let client_id = identity.client_id().clone();
		self.eligibility.check(&client_id).await?;
		let request = PollRequest::from_json(body)?;
		let stream = self
			.streams
			.find(&client_id)
			.await?
			.ok_or(StreamClientError::NotFound)?;
		if stream.delivery().method() != DeliveryMethod::Poll {
			return Err(StreamClientError::NotPoll);
		}
		if stream.status() != StreamStatus::Enabled {
			return Err(StreamClientError::NotEnabled);
		}
		let now = self.clock.now();
		self.acknowledge(&client_id, &request.ack).await?;
		let reported = self.report_errors(&client_id, &request.set_errs).await?;
		if request.max_events == 0 {
			let more = !self
				.store
				.deliverable_for_client(&client_id, 1)
				.await?
				.is_empty();
			return Ok(PollOutcome {
				sets: Vec::new(),
				more_available: more,
			});
		}
		let wanted = request.max_events as usize;
		let fetch = u32::try_from(wanted + 1 + reported.len()).unwrap_or(u32::MAX);
		// Un SET que ya cumplió los 7 días espera al barrido de
		// `ExpirePollSets`: no se devuelve.
		let mut deliverable: Vec<_> = self
			.store
			.deliverable_for_client(&client_id, fetch)
			.await?
			.into_iter()
			.filter(|set| !reported.contains(set.jti().as_str()) && !set.poll_window_elapsed(now))
			.collect();
		let more_available = deliverable.len() > wanted;
		deliverable.truncate(wanted);
		Ok(PollOutcome {
			sets: deliverable
				.into_iter()
				.filter_map(|set| {
					let jws = set.jws()?.to_owned();
					Some((set.jti().as_str().to_owned(), jws))
				})
				.collect(),
			more_available,
		})
	}

	/// Acusa los SETs propios, pendientes y firmados; ignora el resto sin
	/// distinguir entre ajeno, desconocido o ya resuelto (idempotente).
	async fn acknowledge(
		&self,
		client_id: &ClientId,
		jtis: &[String],
	) -> Result<(), StreamClientError> {
		for raw in jtis {
			let Ok(jti) = Jti::parse(raw) else { continue };
			let Some(mut set) = self.store.find(&jti).await? else {
				continue;
			};
			let now = self.clock.now();
			if set.client_id() != client_id
				|| set.state() != SetState::Pending
				|| set.mark_delivered(now).is_err()
			{
				continue;
			}
			self.store.save(&set).await?;
			emit_set_by(
				self.audit.as_ref(),
				StreamAuditKind::SetPollAcknowledged,
				AuditActor::Client(client_id.clone()),
				client_id,
				jti.as_str(),
				now,
			)
			.await;
		}
		Ok(())
	}

	/// Audita los `setErrs` de SETs propios (solo el `jti`) y devuelve los
	/// `jti` a no reenviar en esta respuesta.
	async fn report_errors(
		&self,
		client_id: &ClientId,
		jtis: &[String],
	) -> Result<BTreeSet<String>, StreamClientError> {
		let mut reported = BTreeSet::new();
		for raw in jtis {
			let Ok(jti) = Jti::parse(raw) else { continue };
			let Some(set) = self.store.find(&jti).await? else {
				continue;
			};
			if set.client_id() != client_id {
				continue;
			}
			emit_set_by(
				self.audit.as_ref(),
				StreamAuditKind::SetReceiverError,
				AuditActor::Client(client_id.clone()),
				client_id,
				jti.as_str(),
				self.clock.now(),
			)
			.await;
			reported.insert(jti.as_str().to_owned());
		}
		Ok(reported)
	}
}
