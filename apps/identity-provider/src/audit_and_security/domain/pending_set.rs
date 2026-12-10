//! SET pendiente de un stream (FR-049, FR-058, FR-061, FR-068; BR-025).
//!
//! Guarda lo que `T-06` necesita para entregar (JWS firmado, estado) y lo que
//! la emisión necesita para no perder la señal: los claims y la política de
//! reintentos de firma. Mientras `jws` es `None` el SET está **pendiente de
//! firma**: la firma se reintenta desde 1 s duplicando hasta 5 minutos, dentro
//! de las 24 horas siguientes a su generación; pasado ese plazo se descarta y
//! se audita (BR-025).

use std::fmt;

use super::{InvalidValue, Jti, SecurityEventToken, retry_delay_secs};
use crate::audit_and_security::domain::ClientId;
use crate::shared_kernel::Timestamp;

/// Plazo para lograr firmar un SET (BR-025): 24 horas desde que se generó.
pub const SET_EMISSION_WINDOW_SECS: i64 = 24 * 60 * 60;
/// Arrendamiento de la firma de un SET tomado por un ejecutor: si éste muere,
/// otro lo retoma pasado este tiempo.
pub const SET_SIGN_LEASE_SECS: i64 = 30;
/// Plazo de un SET push sin confirmar: 24 horas desde su generación (FR-059,
/// FR-060, BR-017).
pub const SET_PUSH_WINDOW_SECS: i64 = 24 * 60 * 60;
/// Plazo de un SET poll sin reconocer: 7 días desde su generación (FR-062,
/// BR-017).
pub const SET_POLL_WINDOW_SECS: i64 = 7 * 24 * 60 * 60;
/// Arrendamiento de la entrega push de un SET tomado por un ejecutor: cubre
/// los 10 s del intento con holgura; si el ejecutor muere, otro lo retoma
/// pasado este tiempo.
pub const SET_DELIVERY_LEASE_SECS: i64 = 60;

/// Estado de entrega de un SET.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SetState {
	/// Aún no se entregó ni se descartó.
	Pending,
	/// Push confirmado o poll reconocido (FR-060, FR-062).
	Delivered,
	/// Descartado (ver [`SetDiscardReason`]).
	Discarded,
}

impl SetState {
	pub fn as_str(&self) -> &'static str {
		match self {
			Self::Pending => "pending",
			Self::Delivered => "delivered",
			Self::Discarded => "discarded",
		}
	}

	pub fn parse(raw: &str) -> Result<Self, InvalidValue> {
		match raw {
			"pending" => Ok(Self::Pending),
			"delivered" => Ok(Self::Delivered),
			"discarded" => Ok(Self::Discarded),
			_ => Err(InvalidValue::new("set_state")),
		}
	}
}

/// Por qué se descartó un SET (FR-068).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SetDiscardReason {
	/// No se logró firmar dentro de las 24 horas (BR-025).
	EmissionExhausted,
	/// Push sin confirmar a las 24 horas (FR-060).
	PushWindowElapsed,
	/// Poll sin reconocer a los 7 días (FR-062).
	PollWindowElapsed,
}

impl SetDiscardReason {
	pub fn as_str(&self) -> &'static str {
		match self {
			Self::EmissionExhausted => "emission_exhausted",
			Self::PushWindowElapsed => "push_window_elapsed",
			Self::PollWindowElapsed => "poll_window_elapsed",
		}
	}

	pub fn parse(raw: &str) -> Result<Self, InvalidValue> {
		match raw {
			"emission_exhausted" => Ok(Self::EmissionExhausted),
			"push_window_elapsed" => Ok(Self::PushWindowElapsed),
			"poll_window_elapsed" => Ok(Self::PollWindowElapsed),
			_ => Err(InvalidValue::new("discard_reason")),
		}
	}
}

/// Estado persistido de un SET pendiente, para rehidratarlo.
#[derive(Clone, PartialEq, Eq)]
pub struct PendingSetSnapshot {
	pub jti: Jti,
	pub client_id: ClientId,
	pub event_uri: String,
	pub claims: String,
	pub jws: Option<String>,
	pub generated_at: Timestamp,
	pub state: SetState,
	pub sign_attempts: u32,
	pub next_sign_attempt_at: Timestamp,
	/// Entregas push fallidas (FR-059).
	pub delivery_attempts: u32,
	/// Siguiente intento de entrega push; `None` es «en cuanto esté firmado».
	pub next_delivery_attempt_at: Option<Timestamp>,
	pub resolved_at: Option<Timestamp>,
	pub discard_reason: Option<SetDiscardReason>,
}

/// Un SET generado para el stream de un cliente.
#[derive(Clone, PartialEq, Eq)]
pub struct PendingSet {
	jti: Jti,
	client_id: ClientId,
	event_uri: String,
	claims: String,
	jws: Option<String>,
	generated_at: Timestamp,
	state: SetState,
	sign_attempts: u32,
	next_sign_attempt_at: Timestamp,
	delivery_attempts: u32,
	next_delivery_attempt_at: Option<Timestamp>,
	resolved_at: Option<Timestamp>,
	discard_reason: Option<SetDiscardReason>,
}

impl PendingSet {
	/// SET recién generado: pendiente de firma, con el primer intento ya
	/// debido.
	pub fn issue(token: &SecurityEventToken, now: Timestamp) -> Self {
		Self {
			jti: token.jti().clone(),
			client_id: token.audience().clone(),
			event_uri: token.event_uri().to_owned(),
			claims: token.claims_json(),
			jws: None,
			generated_at: now,
			state: SetState::Pending,
			sign_attempts: 0,
			next_sign_attempt_at: now,
			delivery_attempts: 0,
			next_delivery_attempt_at: None,
			resolved_at: None,
			discard_reason: None,
		}
	}

	/// Rehidratación: valida la coherencia estructural, no políticas.
	pub fn restore(snapshot: PendingSetSnapshot) -> Result<Self, InvalidValue> {
		let PendingSetSnapshot {
			jti,
			client_id,
			event_uri,
			claims,
			jws,
			generated_at,
			state,
			sign_attempts,
			next_sign_attempt_at,
			delivery_attempts,
			next_delivery_attempt_at,
			resolved_at,
			discard_reason,
		} = snapshot;
		let coherent = !claims.is_empty()
			&& !event_uri.is_empty()
			&& jws.as_deref().is_none_or(|jws| !jws.is_empty())
			&& match state {
				SetState::Pending => resolved_at.is_none() && discard_reason.is_none(),
				SetState::Delivered => {
					jws.is_some() && resolved_at.is_some() && discard_reason.is_none()
				}
				SetState::Discarded => resolved_at.is_some() && discard_reason.is_some(),
			};
		if !coherent {
			return Err(InvalidValue::new("pending_set"));
		}
		Ok(Self {
			jti,
			client_id,
			event_uri,
			claims,
			jws,
			generated_at,
			state,
			sign_attempts,
			next_sign_attempt_at,
			delivery_attempts,
			next_delivery_attempt_at,
			resolved_at,
			discard_reason,
		})
	}

	/// ¿Hay que (re)intentar la firma en `now`? Pendiente, sin firmar y con
	/// su instante cumplido.
	pub fn is_due_for_signing(&self, now: Timestamp) -> bool {
		self.state == SetState::Pending
			&& self.jws.is_none()
			&& !now.is_before(self.next_sign_attempt_at)
	}

	/// ¿Se agotó el plazo de 24 horas para emitirlo (BR-025)?
	pub fn emission_expired(&self, now: Timestamp) -> bool {
		!now.is_before(self.generated_at.plus_secs(SET_EMISSION_WINDOW_SECS))
	}

	/// Guarda el JWS firmado. Solo un SET pendiente y sin firmar.
	pub fn attach_signature(&mut self, jws: String) -> Result<(), InvalidValue> {
		if self.state != SetState::Pending || self.jws.is_some() || jws.is_empty() {
			return Err(InvalidValue::new("pending_set"));
		}
		self.jws = Some(jws);
		Ok(())
	}

	/// Un intento de firma fallido en `now`: reprograma el siguiente
	/// (1 s, 2 s, 4 s… hasta 5 minutos, BR-025).
	pub fn record_sign_failure(&mut self, now: Timestamp) -> Result<(), InvalidValue> {
		if self.state != SetState::Pending || self.jws.is_some() {
			return Err(InvalidValue::new("pending_set"));
		}
		self.sign_attempts = self.sign_attempts.saturating_add(1);
		self.next_sign_attempt_at = now.plus_secs(retry_delay_secs(self.sign_attempts));
		Ok(())
	}

	/// Aparta el SET durante el arrendamiento de la firma.
	pub fn lease_signing(&mut self, now: Timestamp) {
		self.next_sign_attempt_at = now.plus_secs(SET_SIGN_LEASE_SECS);
	}

	/// ¿Hay que (re)intentar la entrega push en `now`? Pendiente, firmado y
	/// con su siguiente intento cumplido (o sin programar).
	pub fn is_due_for_push(&self, now: Timestamp) -> bool {
		self.state == SetState::Pending
			&& self.jws.is_some()
			&& self
				.next_delivery_attempt_at
				.is_none_or(|next| !now.is_before(next))
	}

	/// ¿Se agotaron las 24 horas del push (FR-060)? A las 24 h exactas ya.
	pub fn push_window_elapsed(&self, now: Timestamp) -> bool {
		!now.is_before(self.generated_at.plus_secs(SET_PUSH_WINDOW_SECS))
	}

	/// ¿Se agotaron los 7 días del poll (FR-062)? A los 7 días exactos ya.
	pub fn poll_window_elapsed(&self, now: Timestamp) -> bool {
		!now.is_before(self.generated_at.plus_secs(SET_POLL_WINDOW_SECS))
	}

	/// Aparta el SET durante el arrendamiento de la entrega push.
	pub fn lease_delivery(&mut self, now: Timestamp) {
		self.next_delivery_attempt_at = Some(now.plus_secs(SET_DELIVERY_LEASE_SECS));
	}

	/// Un envío push no confirmado en `now`: reprograma el siguiente
	/// (1 s, 2 s, 4 s… hasta 5 minutos, FR-059) sin pasar del fin de las
	/// 24 horas, para que el descarte ocurra a tiempo.
	pub fn record_push_failure(&mut self, now: Timestamp) -> Result<(), InvalidValue> {
		if self.state != SetState::Pending || self.jws.is_none() {
			return Err(InvalidValue::new("pending_set"));
		}
		self.delivery_attempts = self.delivery_attempts.saturating_add(1);
		let next = now.plus_secs(retry_delay_secs(self.delivery_attempts));
		let end = self.generated_at.plus_secs(SET_PUSH_WINDOW_SECS);
		self.next_delivery_attempt_at = Some(if next.is_before(end) { next } else { end });
		Ok(())
	}

	/// Push confirmado o poll reconocido. Solo un SET pendiente y firmado.
	pub fn mark_delivered(&mut self, now: Timestamp) -> Result<(), InvalidValue> {
		if self.state != SetState::Pending || self.jws.is_none() {
			return Err(InvalidValue::new("pending_set"));
		}
		self.state = SetState::Delivered;
		self.resolved_at = Some(now);
		Ok(())
	}

	/// Descarta un SET pendiente (FR-068).
	pub fn discard(
		&mut self,
		reason: SetDiscardReason,
		now: Timestamp,
	) -> Result<(), InvalidValue> {
		if self.state != SetState::Pending {
			return Err(InvalidValue::new("pending_set"));
		}
		self.state = SetState::Discarded;
		self.resolved_at = Some(now);
		self.discard_reason = Some(reason);
		Ok(())
	}

	pub fn jti(&self) -> &Jti {
		&self.jti
	}

	pub fn client_id(&self) -> &ClientId {
		&self.client_id
	}

	/// URI del evento del SET.
	pub fn event_uri(&self) -> &str {
		&self.event_uri
	}

	/// Claims exactos que se firman.
	pub fn claims(&self) -> &str {
		&self.claims
	}

	/// JWS compacto firmado, si ya se firmó.
	pub fn jws(&self) -> Option<&str> {
		self.jws.as_deref()
	}

	pub fn generated_at(&self) -> Timestamp {
		self.generated_at
	}

	pub fn state(&self) -> SetState {
		self.state
	}

	pub fn sign_attempts(&self) -> u32 {
		self.sign_attempts
	}

	pub fn next_sign_attempt_at(&self) -> Timestamp {
		self.next_sign_attempt_at
	}

	/// Envíos push fallidos hasta ahora.
	pub fn delivery_attempts(&self) -> u32 {
		self.delivery_attempts
	}

	/// Siguiente intento de entrega push (`None`: en cuanto esté firmado).
	pub fn next_delivery_attempt_at(&self) -> Option<Timestamp> {
		self.next_delivery_attempt_at
	}

	pub fn resolved_at(&self) -> Option<Timestamp> {
		self.resolved_at
	}

	pub fn discard_reason(&self) -> Option<SetDiscardReason> {
		self.discard_reason
	}
}

// Ni los claims ni el JWS (llevan el `sub`) salen en el Debug (NFR-005).
impl fmt::Debug for PendingSet {
	fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
		f.debug_struct("PendingSet")
			.field("jti", &self.jti)
			.field("client_id", &self.client_id)
			.field("state", &self.state)
			.field("signed", &self.jws.is_some())
			.field("claims", &"<redacted>")
			.finish()
	}
}

impl fmt::Debug for PendingSetSnapshot {
	fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
		f.debug_struct("PendingSetSnapshot")
			.field("jti", &self.jti)
			.field("claims", &"<redacted>")
			.field("jws", &"<redacted>")
			.finish_non_exhaustive()
	}
}

#[cfg(test)]
mod tests {
	use super::*;
	use crate::audit_and_security::domain::{SetEnvelope, Subject};

	const T0: i64 = 1_800_000_000;

	fn set() -> PendingSet {
		let token = SecurityEventToken::signal(
			SetEnvelope {
				issuer: "https://idp.yimall.co",
				jti: Jti::parse("jti-1").unwrap(),
				audience: ClientId::parse("app").unwrap(),
				issued_at: Timestamp::from_epoch_secs(T0),
			},
			crate::audit_and_security::domain::SignalType::SessionRevoked,
			&Subject::parse("7f3c2a10-1b2c-4d3e-8f4a-5b6c7d8e9f00").unwrap(),
			Timestamp::from_epoch_secs(T0),
			&[],
		)
		.unwrap();
		PendingSet::issue(&token, Timestamp::from_epoch_secs(T0))
	}

	fn at(secs: i64) -> Timestamp {
		Timestamp::from_epoch_secs(T0 + secs)
	}

	#[test]
	fn a_new_set_is_pending_unsigned_and_due() {
		let set = set();
		assert_eq!(set.state(), SetState::Pending);
		assert!(set.jws().is_none());
		assert!(set.is_due_for_signing(at(0)));
		assert_eq!(set.client_id().as_str(), "app");
	}

	// BR-025: 1 s, 2 s, 4 s ... hasta 5 minutos
	#[test]
	fn br025_sign_retries_back_off_from_one_second_up_to_five_minutes() {
		let mut set = set();
		let mut delays = Vec::new();
		let mut now = 0;
		for _ in 0..11 {
			set.record_sign_failure(at(now)).unwrap();
			let delay = T0 + now;
			delays.push(set.next_sign_attempt_at().epoch_secs() - delay);
			now += 1000;
		}
		assert_eq!(delays, [1, 2, 4, 8, 16, 32, 64, 128, 256, 300, 300]);
		assert!(!set.is_due_for_signing(at(now - 1000)));
		assert!(set.is_due_for_signing(at(now)));
	}

	// BR-025: 24 horas exactas ya agotan el plazo
	#[test]
	fn br025_the_emission_window_is_twenty_four_hours() {
		let set = set();
		assert!(!set.emission_expired(at(SET_EMISSION_WINDOW_SECS - 1)));
		assert!(set.emission_expired(at(SET_EMISSION_WINDOW_SECS)));
	}

	#[test]
	fn signing_a_set_makes_it_deliverable_and_not_due() {
		let mut set = set();
		set.attach_signature("a.b.c".to_owned()).unwrap();
		assert_eq!(set.jws(), Some("a.b.c"));
		assert!(!set.is_due_for_signing(at(10)));
		assert!(set.attach_signature("x.y.z".to_owned()).is_err());
		assert!(set.record_sign_failure(at(1)).is_err());
		set.mark_delivered(at(5)).unwrap();
		assert_eq!(set.state(), SetState::Delivered);
		assert_eq!(set.resolved_at(), Some(at(5)));
	}

	fn signed() -> PendingSet {
		let mut set = set();
		set.attach_signature("a.b.c".to_owned()).unwrap();
		set
	}

	// FR-058: un SET firmado está debido para push de inmediato; uno sin
	// firmar no
	#[test]
	fn a_signed_set_is_due_for_push_at_once_and_an_unsigned_one_is_not() {
		assert!(signed().is_due_for_push(at(0)));
		assert!(!set().is_due_for_push(at(0)));
	}

	// FR-059: reintento a 1 s duplicando hasta 5 minutos
	#[test]
	fn fr059_push_retries_back_off_from_one_second_up_to_five_minutes() {
		let mut set = signed();
		let mut now = 100;
		let mut delays = Vec::new();
		for _ in 0..11 {
			set.record_push_failure(at(now)).unwrap();
			delays.push(set.next_delivery_attempt_at().unwrap().epoch_secs() - (T0 + now));
			now += 1000;
		}
		assert_eq!(delays, [1, 2, 4, 8, 16, 32, 64, 128, 256, 300, 300]);
		assert_eq!(set.delivery_attempts(), 11);
	}

	// El retry no se programa más allá del fin de las 24 horas
	#[test]
	fn the_last_push_retry_is_clamped_to_the_end_of_the_window() {
		let mut set = signed();
		set.record_push_failure(at(SET_PUSH_WINDOW_SECS - 1))
			.unwrap();
		assert_eq!(
			set.next_delivery_attempt_at(),
			Some(at(SET_PUSH_WINDOW_SECS))
		);
	}

	// El arrendamiento aparta el SET y vence
	#[test]
	fn leasing_a_delivery_hides_the_set_until_the_lease_expires() {
		let mut set = signed();
		set.lease_delivery(at(10));
		assert!(!set.is_due_for_push(at(10 + SET_DELIVERY_LEASE_SECS - 1)));
		assert!(set.is_due_for_push(at(10 + SET_DELIVERY_LEASE_SECS)));
	}

	// FR-060, FR-062: bordes de 24 horas y de 7 días
	#[test]
	fn fr060_fr062_the_push_and_poll_windows_include_their_exact_end() {
		let set = signed();
		assert!(!set.push_window_elapsed(at(SET_PUSH_WINDOW_SECS - 1)));
		assert!(set.push_window_elapsed(at(SET_PUSH_WINDOW_SECS)));
		assert!(!set.poll_window_elapsed(at(SET_POLL_WINDOW_SECS - 1)));
		assert!(set.poll_window_elapsed(at(SET_POLL_WINDOW_SECS)));
		assert_eq!(SET_POLL_WINDOW_SECS, 7 * 24 * 3600);
	}

	#[test]
	fn an_unsigned_or_resolved_set_cannot_record_a_push_failure() {
		assert!(set().record_push_failure(at(1)).is_err());
		let mut delivered = signed();
		delivered.mark_delivered(at(1)).unwrap();
		assert!(delivered.record_push_failure(at(2)).is_err());
		assert!(!delivered.is_due_for_push(at(2)));
	}

	#[test]
	fn an_unsigned_set_cannot_be_delivered_but_can_be_discarded() {
		let mut set = set();
		assert!(set.mark_delivered(at(1)).is_err());
		set.discard(SetDiscardReason::EmissionExhausted, at(2))
			.unwrap();
		assert_eq!(set.state(), SetState::Discarded);
		assert_eq!(
			set.discard_reason(),
			Some(SetDiscardReason::EmissionExhausted)
		);
		assert!(
			set.discard(SetDiscardReason::EmissionExhausted, at(3))
				.is_err()
		);
		assert!(!set.is_due_for_signing(at(100)));
	}

	#[test]
	fn restore_rejects_incoherent_snapshots() {
		let good = |state, jws: Option<&str>, resolved, reason| PendingSetSnapshot {
			jti: Jti::parse("j").unwrap(),
			client_id: ClientId::parse("c").unwrap(),
			event_uri: "u".to_owned(),
			claims: "{}".to_owned(),
			jws: jws.map(str::to_owned),
			generated_at: at(0),
			state,
			sign_attempts: 0,
			next_sign_attempt_at: at(0),
			delivery_attempts: 0,
			next_delivery_attempt_at: None,
			resolved_at: resolved,
			discard_reason: reason,
		};
		assert!(PendingSet::restore(good(SetState::Pending, None, None, None)).is_ok());
		assert!(
			PendingSet::restore(good(SetState::Delivered, Some("j"), Some(at(1)), None)).is_ok()
		);
		assert!(PendingSet::restore(good(SetState::Delivered, None, Some(at(1)), None)).is_err());
		assert!(PendingSet::restore(good(SetState::Pending, None, Some(at(1)), None)).is_err());
		assert!(PendingSet::restore(good(SetState::Discarded, None, Some(at(1)), None)).is_err());
		assert!(
			PendingSet::restore(good(
				SetState::Discarded,
				None,
				Some(at(1)),
				Some(SetDiscardReason::PushWindowElapsed)
			))
			.is_ok()
		);
	}

	// NFR-005: sin claims ni JWS en el Debug
	#[test]
	fn debug_does_not_reveal_claims_or_jws() {
		let mut set = set();
		set.attach_signature("aaa.bbb.ccc".to_owned()).unwrap();
		let debug = format!("{set:?}");
		assert!(!debug.contains("7f3c2a10"));
		assert!(!debug.contains("aaa.bbb.ccc"));
	}

	#[test]
	fn state_and_reason_names_round_trip() {
		for state in [SetState::Pending, SetState::Delivered, SetState::Discarded] {
			assert_eq!(SetState::parse(state.as_str()), Ok(state));
		}
		for reason in [
			SetDiscardReason::EmissionExhausted,
			SetDiscardReason::PushWindowElapsed,
			SetDiscardReason::PollWindowElapsed,
		] {
			assert_eq!(SetDiscardReason::parse(reason.as_str()), Ok(reason));
		}
		assert!(SetState::parse("x").is_err());
		assert!(SetDiscardReason::parse("x").is_err());
	}
}
