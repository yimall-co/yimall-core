//! Stream SSF de un cliente receptor (FR-038 a FR-048, FR-063 a FR-067,
//! FR-070 a FR-072, BR-012, BR-013, BR-018, BR-027).

use thiserror::Error;

use super::{
	ClientId, DeliveryEndpoint, DeliveryMethod, InvalidValue, RequestedEvents, SignalType,
	StreamStatus,
};
use crate::shared_kernel::Timestamp;

/// Por qué una operación sobre el stream no se aplicó.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum StreamError {
	/// El administrador deshabilitó el stream: el cliente no lo reactiva ni
	/// lo mueve (FR-071, BR-027).
	#[error("el administrador deshabilitó el stream")]
	DisabledByAdministrator,
	/// El stream está pausado por la suspensión de su cliente: el estado no
	/// cambia hasta que se reactive (FR-063, FR-065).
	#[error("el stream está pausado por la suspensión del cliente")]
	SuspendedClient,
	/// Configuración incoherente (p. ej. push sin endpoint).
	#[error("configuración de entrega inválida")]
	InvalidDelivery(InvalidValue),
}

/// Cómo se entrega: método y, solo para push, el endpoint del receptor. Un
/// endpoint con poll no se guarda (el de poll es del transmisor).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Delivery {
	method: DeliveryMethod,
	endpoint: Option<DeliveryEndpoint>,
}

impl Delivery {
	pub fn new(
		method: DeliveryMethod,
		endpoint: Option<DeliveryEndpoint>,
	) -> Result<Self, InvalidValue> {
		match (method, endpoint) {
			(DeliveryMethod::Push, Some(endpoint)) => Ok(Self {
				method,
				endpoint: Some(endpoint),
			}),
			(DeliveryMethod::Push, None) => Err(InvalidValue::new("endpoint_url")),
			(DeliveryMethod::Poll, _) => Ok(Self {
				method,
				endpoint: None,
			}),
		}
	}

	pub fn method(&self) -> DeliveryMethod {
		self.method
	}

	pub fn endpoint(&self) -> Option<&DeliveryEndpoint> {
		self.endpoint.as_ref()
	}
}

/// Estado persistido de un stream, para rehidratarlo.
#[derive(Debug, Clone, PartialEq)]
pub struct StreamSnapshot {
	pub client_id: ClientId,
	pub delivery: Delivery,
	pub requested: RequestedEvents,
	pub status: StreamStatus,
	pub disabled_by_administrator: bool,
	pub suspended_from: Option<StreamStatus>,
	pub created_at: Timestamp,
	pub updated_at: Timestamp,
}

/// Un stream por `client_id` (BR-012). El estado lo cambian el cliente, el
/// administrador y el ciclo de vida del cliente (US-021); este agregado
/// protege que ninguno pise lo que otro decidió.
#[derive(Debug, Clone, PartialEq)]
pub struct Stream {
	client_id: ClientId,
	delivery: Delivery,
	requested: RequestedEvents,
	status: StreamStatus,
	/// El administrador lo deshabilitó: solo se elimina (FR-071).
	disabled_by_administrator: bool,
	/// Estado previo a la suspensión del cliente (FR-072); `Some` mientras
	/// el stream está pausado por esa causa.
	suspended_from: Option<StreamStatus>,
	created_at: Timestamp,
	updated_at: Timestamp,
}

impl Stream {
	/// FR-038: un stream nuevo nace `enabled`.
	pub fn create(
		client_id: ClientId,
		delivery: Delivery,
		requested: RequestedEvents,
		now: Timestamp,
	) -> Self {
		Self {
			client_id,
			delivery,
			requested,
			status: StreamStatus::Enabled,
			disabled_by_administrator: false,
			suspended_from: None,
			created_at: now,
			updated_at: now,
		}
	}

	/// Rehidratación: valida solo la coherencia estructural, no políticas.
	pub fn restore(snapshot: StreamSnapshot) -> Result<Self, InvalidValue> {
		let StreamSnapshot {
			client_id,
			delivery,
			requested,
			status,
			disabled_by_administrator,
			suspended_from,
			created_at,
			updated_at,
		} = snapshot;
		// Pausado por suspensión: nunca `enabled`; `disabled` solo si fue el
		// administrador quien lo deshabilitó durante la suspensión.
		let suspension_coherent = match suspended_from {
			None => true,
			Some(_) => {
				status == StreamStatus::Paused
					|| (status == StreamStatus::Disabled && disabled_by_administrator)
			}
		};
		// La marca del administrador exige `disabled` o una suspensión
		// vigente que lo recuerde.
		let admin_coherent = !disabled_by_administrator
			|| status == StreamStatus::Disabled
			|| suspended_from.is_some();
		if !suspension_coherent || !admin_coherent || updated_at.is_before(created_at) {
			return Err(InvalidValue::new("stream"));
		}
		Ok(Self {
			client_id,
			delivery,
			requested,
			status,
			disabled_by_administrator,
			suspended_from,
			created_at,
			updated_at,
		})
	}

	/// FR-041: reemplaza la entrega y los eventos pedidos; no toca el estado.
	pub fn reconfigure(&mut self, delivery: Delivery, requested: RequestedEvents, now: Timestamp) {
		self.delivery = delivery;
		self.requested = requested;
		self.updated_at = now;
	}

	/// FR-044, FR-071: el cliente pide un estado. Devuelve `true` si cambió.
	///
	/// Con el stream pausado por la suspensión de su cliente no se mueve
	/// (la pausa no se pisa); con el stream deshabilitado por el
	/// administrador solo se acepta `disabled` (sin cambio).
	pub fn request_status(
		&mut self,
		wanted: StreamStatus,
		now: Timestamp,
	) -> Result<bool, StreamError> {
		if self.suspended_from.is_some() {
			return Err(StreamError::SuspendedClient);
		}
		if self.disabled_by_administrator && wanted != StreamStatus::Disabled {
			return Err(StreamError::DisabledByAdministrator);
		}
		Ok(self.set_status(wanted, now))
	}

	/// FR-048: el administrador deshabilita. Idempotente; devuelve `true` si
	/// cambió algo. Si el cliente está suspendido, la suspensión se recuerda
	/// pero al reactivarlo el stream sigue `disabled`.
	pub fn disable_by_administrator(&mut self, now: Timestamp) -> bool {
		let changed = !self.disabled_by_administrator || self.status != StreamStatus::Disabled;
		self.disabled_by_administrator = true;
		self.status = StreamStatus::Disabled;
		if changed {
			self.updated_at = now;
		}
		changed
	}

	/// FR-063, FR-072: el cliente se suspendió. Pausa el stream recordando el
	/// estado previo. Un aviso repetido no cambia nada. `true` si cambió.
	pub fn suspend(&mut self, now: Timestamp) -> bool {
		if self.suspended_from.is_some() {
			return false;
		}
		self.suspended_from = Some(self.status);
		self.status = StreamStatus::Paused;
		self.updated_at = now;
		true
	}

	/// FR-065: el cliente se reactivó. Devuelve el stream al estado previo
	/// (un `disabled` sigue `disabled`; lo deshabilitado por el
	/// administrador también). `true` si cambió.
	pub fn resume(&mut self, now: Timestamp) -> bool {
		let Some(previous) = self.suspended_from.take() else {
			return false;
		};
		self.status = if self.disabled_by_administrator {
			StreamStatus::Disabled
		} else {
			previous
		};
		self.updated_at = now;
		true
	}

	fn set_status(&mut self, wanted: StreamStatus, now: Timestamp) -> bool {
		if self.status == wanted {
			return false;
		}
		self.status = wanted;
		self.updated_at = now;
		true
	}

	/// FR-046: tipos de señal que se entregan (pedidos ∩ BR-016).
	pub fn delivered_events(&self) -> Vec<SignalType> {
		self.requested.delivered()
	}

	/// ¿Se entregan SETs ahora? (FR-070, FR-064).
	pub fn delivers(&self) -> bool {
		self.status.delivers()
	}

	pub fn client_id(&self) -> &ClientId {
		&self.client_id
	}

	pub fn delivery(&self) -> &Delivery {
		&self.delivery
	}

	pub fn requested(&self) -> &RequestedEvents {
		&self.requested
	}

	pub fn status(&self) -> StreamStatus {
		self.status
	}

	pub fn disabled_by_administrator(&self) -> bool {
		self.disabled_by_administrator
	}

	pub fn suspended_from(&self) -> Option<StreamStatus> {
		self.suspended_from
	}

	pub fn created_at(&self) -> Timestamp {
		self.created_at
	}

	pub fn updated_at(&self) -> Timestamp {
		self.updated_at
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	const T0: i64 = 1_800_000_000;

	fn at(offset: i64) -> Timestamp {
		Timestamp::from_epoch_secs(T0 + offset)
	}

	fn push() -> Delivery {
		Delivery::new(
			DeliveryMethod::Push,
			Some(DeliveryEndpoint::parse("https://fletes.co/ssf").unwrap()),
		)
		.unwrap()
	}

	fn stream() -> Stream {
		Stream::create(
			ClientId::parse("app-fletes").unwrap(),
			push(),
			RequestedEvents::parse(["session-revoked", "account-disabled"]).unwrap(),
			at(0),
		)
	}

	// FR-038: nace `enabled`
	#[test]
	fn a_new_stream_is_enabled() {
		let s = stream();
		assert_eq!(s.status(), StreamStatus::Enabled);
		assert!(s.delivers());
		assert!(!s.disabled_by_administrator() && s.suspended_from().is_none());
	}

	#[test]
	fn push_needs_an_endpoint_and_poll_drops_it() {
		assert!(Delivery::new(DeliveryMethod::Push, None).is_err());
		let endpoint = DeliveryEndpoint::parse("https://fletes.co/ssf").unwrap();
		let poll = Delivery::new(DeliveryMethod::Poll, Some(endpoint)).unwrap();
		assert!(poll.endpoint().is_none());
	}

	// FR-041: reconfigurar no cambia el estado
	#[test]
	fn reconfigure_replaces_delivery_and_events_but_not_status() {
		let mut s = stream();
		s.request_status(StreamStatus::Paused, at(5)).unwrap();
		s.reconfigure(
			Delivery::new(DeliveryMethod::Poll, None).unwrap(),
			RequestedEvents::parse(["account-enabled"]).unwrap(),
			at(10),
		);
		assert_eq!(s.delivery().method(), DeliveryMethod::Poll);
		assert_eq!(s.delivered_events(), vec![SignalType::AccountEnabled]);
		assert_eq!(s.status(), StreamStatus::Paused);
		assert_eq!(s.updated_at(), at(10));
	}

	// FR-044
	#[test]
	fn the_client_moves_between_states_and_a_repeat_changes_nothing() {
		let mut s = stream();
		assert_eq!(s.request_status(StreamStatus::Paused, at(1)), Ok(true));
		assert_eq!(s.request_status(StreamStatus::Paused, at(2)), Ok(false));
		assert_eq!(s.updated_at(), at(1));
		assert_eq!(s.request_status(StreamStatus::Enabled, at(3)), Ok(true));
		assert_eq!(s.request_status(StreamStatus::Disabled, at(4)), Ok(true));
		// lo que el propio cliente deshabilitó, el cliente lo reactiva
		assert_eq!(s.request_status(StreamStatus::Enabled, at(5)), Ok(true));
	}

	// FR-071, BR-027
	#[test]
	fn the_client_cannot_move_a_stream_the_administrator_disabled() {
		let mut s = stream();
		assert!(s.disable_by_administrator(at(1)));
		for wanted in [StreamStatus::Enabled, StreamStatus::Paused] {
			assert_eq!(
				s.request_status(wanted, at(2)),
				Err(StreamError::DisabledByAdministrator)
			);
		}
		assert_eq!(s.status(), StreamStatus::Disabled);
		assert_eq!(s.request_status(StreamStatus::Disabled, at(3)), Ok(false));
	}

	// FR-048: idempotente
	#[test]
	fn disabling_twice_changes_nothing_the_second_time() {
		let mut s = stream();
		assert!(s.disable_by_administrator(at(1)));
		assert!(!s.disable_by_administrator(at(9)));
		assert_eq!(s.updated_at(), at(1));
	}

	// FR-063, FR-072, FR-065 (US-021): previo enabled, paused y disabled
	#[test]
	fn reactivation_returns_the_state_before_the_suspension() {
		for previous in [
			StreamStatus::Enabled,
			StreamStatus::Paused,
			StreamStatus::Disabled,
		] {
			let mut s = stream();
			s.request_status(previous, at(1)).unwrap();
			assert!(s.suspend(at(2)));
			assert_eq!(s.status(), StreamStatus::Paused);
			assert_eq!(s.suspended_from(), Some(previous));
			assert!(!s.delivers());
			assert!(s.resume(at(3)));
			assert_eq!(s.status(), previous, "{previous:?}");
			assert_eq!(s.suspended_from(), None);
		}
	}

	// FR-067: el aviso repetido no pisa el estado previo recordado
	#[test]
	fn a_repeated_suspension_keeps_the_original_previous_state() {
		let mut s = stream();
		assert!(s.suspend(at(1)));
		assert!(!s.suspend(at(2)));
		assert_eq!(s.suspended_from(), Some(StreamStatus::Enabled));
		assert!(s.resume(at(3)));
		assert!(!s.resume(at(4)));
		assert_eq!(s.status(), StreamStatus::Enabled);
	}

	// la pausa por suspensión no se pisa (FR-071 aplicado a la suspensión)
	#[test]
	fn a_client_request_does_not_override_the_suspension_pause() {
		let mut s = stream();
		s.suspend(at(1));
		assert_eq!(
			s.request_status(StreamStatus::Enabled, at(2)),
			Err(StreamError::SuspendedClient)
		);
		assert_eq!(s.status(), StreamStatus::Paused);
	}

	// el administrador gana a la reactivación
	#[test]
	fn an_administrator_disable_during_the_suspension_survives_the_reactivation() {
		let mut s = stream();
		s.suspend(at(1));
		assert!(s.disable_by_administrator(at(2)));
		assert!(s.resume(at(3)));
		assert_eq!(s.status(), StreamStatus::Disabled);
		assert!(s.disabled_by_administrator());
	}

	#[test]
	fn restore_rejects_incoherent_snapshots() {
		let base = stream();
		let snapshot = |status, admin, suspended_from, updated_at| StreamSnapshot {
			client_id: base.client_id().clone(),
			delivery: base.delivery().clone(),
			requested: base.requested().clone(),
			status,
			disabled_by_administrator: admin,
			suspended_from,
			created_at: at(0),
			updated_at,
		};
		assert!(Stream::restore(snapshot(StreamStatus::Enabled, false, None, at(1))).is_ok());
		assert!(
			Stream::restore(snapshot(
				StreamStatus::Paused,
				false,
				Some(StreamStatus::Enabled),
				at(1)
			))
			.is_ok()
		);
		// suspendido y `enabled`
		assert!(
			Stream::restore(snapshot(
				StreamStatus::Enabled,
				false,
				Some(StreamStatus::Enabled),
				at(1)
			))
			.is_err()
		);
		// marca del administrador sin `disabled` ni suspensión
		assert!(Stream::restore(snapshot(StreamStatus::Enabled, true, None, at(1))).is_err());
		// actualizado antes de crearse
		assert!(Stream::restore(snapshot(StreamStatus::Enabled, false, None, at(-1))).is_err());
	}
}
