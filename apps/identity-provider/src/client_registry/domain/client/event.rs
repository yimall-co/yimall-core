//! Eventos de dominio del agregado `Client`.

use super::{Actor, ClientId, RegistrationOrigin};
use crate::shared_kernel::Timestamp;

/// Hecho ocurrido en el ciclo de vida de un cliente (FR-087).
///
/// Lo registra el agregado; la capa de aplicación lo extrae con
/// `Client::pull_events` y lo publica tras confirmar la transacción. Cada
/// variante lleva lo necesario para interpretarla sola (FR-089): el cliente
/// afectado, el instante y el actor. **Nunca** incluye secretos, hashes ni
/// tokens (NFR-003).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ClientEvent {
	Registered {
		client_id: ClientId,
		occurred_at: Timestamp,
		actor: Actor,
		origin: RegistrationOrigin,
	},
	MetadataUpdated {
		client_id: ClientId,
		occurred_at: Timestamp,
		actor: Actor,
	},
	SecretRotated {
		client_id: ClientId,
		occurred_at: Timestamp,
		actor: Actor,
	},
	Suspended {
		client_id: ClientId,
		occurred_at: Timestamp,
		actor: Actor,
	},
	Reactivated {
		client_id: ClientId,
		occurred_at: Timestamp,
		actor: Actor,
	},
	/// Por el administrador o por el propio cliente (RFC 7592).
	Revoked {
		client_id: ClientId,
		occurred_at: Timestamp,
		actor: Actor,
	},
	Promoted {
		client_id: ClientId,
		occurred_at: Timestamp,
		actor: Actor,
	},
	Demoted {
		client_id: ClientId,
		occurred_at: Timestamp,
		actor: Actor,
	},
}

impl ClientEvent {
	/// Nombre estable del evento (en pasado), para auditoría y mensajería.
	pub fn name(&self) -> &'static str {
		match self {
			Self::Registered { .. } => "client_registered",
			Self::MetadataUpdated { .. } => "client_metadata_updated",
			Self::SecretRotated { .. } => "client_secret_rotated",
			Self::Suspended { .. } => "client_suspended",
			Self::Reactivated { .. } => "client_reactivated",
			Self::Revoked { .. } => "client_revoked",
			Self::Promoted { .. } => "client_promoted",
			Self::Demoted { .. } => "client_demoted",
		}
	}

	pub fn client_id(&self) -> &ClientId {
		match self {
			Self::Registered { client_id, .. }
			| Self::MetadataUpdated { client_id, .. }
			| Self::SecretRotated { client_id, .. }
			| Self::Suspended { client_id, .. }
			| Self::Reactivated { client_id, .. }
			| Self::Revoked { client_id, .. }
			| Self::Promoted { client_id, .. }
			| Self::Demoted { client_id, .. } => client_id,
		}
	}

	pub fn occurred_at(&self) -> Timestamp {
		match self {
			Self::Registered { occurred_at, .. }
			| Self::MetadataUpdated { occurred_at, .. }
			| Self::SecretRotated { occurred_at, .. }
			| Self::Suspended { occurred_at, .. }
			| Self::Reactivated { occurred_at, .. }
			| Self::Revoked { occurred_at, .. }
			| Self::Promoted { occurred_at, .. }
			| Self::Demoted { occurred_at, .. } => *occurred_at,
		}
	}

	pub fn actor(&self) -> &Actor {
		match self {
			Self::Registered { actor, .. }
			| Self::MetadataUpdated { actor, .. }
			| Self::SecretRotated { actor, .. }
			| Self::Suspended { actor, .. }
			| Self::Reactivated { actor, .. }
			| Self::Revoked { actor, .. }
			| Self::Promoted { actor, .. }
			| Self::Demoted { actor, .. } => actor,
		}
	}
}

#[cfg(test)]
mod tests {
	use super::*;
	use crate::client_registry::domain::client::test_support::{client_id, ts};

	fn one_of_each() -> Vec<ClientEvent> {
		let base = |actor| (client_id(), ts(10), actor);
		let (id, at, actor) = base(Actor::Administrator);
		vec![
			ClientEvent::Registered {
				client_id: id.clone(),
				occurred_at: at,
				actor: Actor::Integrator,
				origin: RegistrationOrigin::Token,
			},
			ClientEvent::MetadataUpdated {
				client_id: id.clone(),
				occurred_at: at,
				actor: Actor::Client(id.clone()),
			},
			ClientEvent::SecretRotated {
				client_id: id.clone(),
				occurred_at: at,
				actor: actor.clone(),
			},
			ClientEvent::Suspended {
				client_id: id.clone(),
				occurred_at: at,
				actor: actor.clone(),
			},
			ClientEvent::Reactivated {
				client_id: id.clone(),
				occurred_at: at,
				actor: actor.clone(),
			},
			ClientEvent::Revoked {
				client_id: id.clone(),
				occurred_at: at,
				actor: actor.clone(),
			},
			ClientEvent::Promoted {
				client_id: id.clone(),
				occurred_at: at,
				actor: actor.clone(),
			},
			ClientEvent::Demoted {
				client_id: id,
				occurred_at: at,
				actor,
			},
		]
	}

	// FR-089: cada evento es interpretable por sí solo
	#[test]
	fn every_event_exposes_client_id_instant_and_actor() {
		for event in one_of_each() {
			assert_eq!(event.client_id(), &client_id());
			assert_eq!(event.occurred_at(), ts(10));
			let _ = event.actor();
		}
	}

	// FR-087: un tipo estable por cada hecho del ciclo de vida
	#[test]
	fn each_event_has_a_distinct_stable_name() {
		let names: Vec<&str> = one_of_each().iter().map(ClientEvent::name).collect();
		assert_eq!(
			names,
			[
				"client_registered",
				"client_metadata_updated",
				"client_secret_rotated",
				"client_suspended",
				"client_reactivated",
				"client_revoked",
				"client_promoted",
				"client_demoted",
			]
		);
	}

	#[test]
	fn the_actor_of_each_event_is_the_one_recorded() {
		let events = one_of_each();
		assert_eq!(events[0].actor(), &Actor::Integrator);
		assert_eq!(events[1].actor(), &Actor::Client(client_id()));
		assert_eq!(events[2].actor(), &Actor::Administrator);
	}
}
