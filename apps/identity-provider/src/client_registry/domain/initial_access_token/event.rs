//! Eventos de dominio del agregado `InitialAccessToken`.

use super::InitialAccessTokenId;
use crate::client_registry::domain::client::Actor;
use crate::shared_kernel::Timestamp;

/// Hecho ocurrido en la vida de un initial access token (FR-088).
///
/// Lo registra el agregado; la aplicación lo extrae con
/// `InitialAccessToken::pull_events` y lo publica tras confirmar la
/// transacción. **Nunca** incluye el valor del token ni su hash (NFR-003).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InitialAccessTokenEvent {
	Issued {
		token_id: InitialAccessTokenId,
		occurred_at: Timestamp,
		actor: Actor,
	},
	/// Se marcó como usado, aunque el intento de registro fallara (FR-011).
	Used {
		token_id: InitialAccessTokenId,
		occurred_at: Timestamp,
		actor: Actor,
	},
	Revoked {
		token_id: InitialAccessTokenId,
		occurred_at: Timestamp,
		actor: Actor,
	},
}

impl InitialAccessTokenEvent {
	/// Nombre estable del evento (en pasado), para auditoría y mensajería.
	pub fn name(&self) -> &'static str {
		match self {
			Self::Issued { .. } => "initial_access_token_issued",
			Self::Used { .. } => "initial_access_token_used",
			Self::Revoked { .. } => "initial_access_token_revoked",
		}
	}

	pub fn token_id(&self) -> &InitialAccessTokenId {
		match self {
			Self::Issued { token_id, .. }
			| Self::Used { token_id, .. }
			| Self::Revoked { token_id, .. } => token_id,
		}
	}

	pub fn occurred_at(&self) -> Timestamp {
		match self {
			Self::Issued { occurred_at, .. }
			| Self::Used { occurred_at, .. }
			| Self::Revoked { occurred_at, .. } => *occurred_at,
		}
	}

	pub fn actor(&self) -> &Actor {
		match self {
			Self::Issued { actor, .. } | Self::Used { actor, .. } | Self::Revoked { actor, .. } => {
				actor
			}
		}
	}
}

#[cfg(test)]
mod tests {
	use super::*;
	use crate::client_registry::domain::client::Actor;
	use crate::client_registry::domain::client::test_support::ts;
	use crate::client_registry::domain::initial_access_token::InitialAccessTokenId;

	fn id() -> InitialAccessTokenId {
		InitialAccessTokenId::parse("iat-0042").unwrap()
	}

	fn one_of_each() -> Vec<InitialAccessTokenEvent> {
		vec![
			InitialAccessTokenEvent::Issued {
				token_id: id(),
				occurred_at: ts(10),
				actor: Actor::Administrator,
			},
			InitialAccessTokenEvent::Used {
				token_id: id(),
				occurred_at: ts(10),
				actor: Actor::Integrator,
			},
			InitialAccessTokenEvent::Revoked {
				token_id: id(),
				occurred_at: ts(10),
				actor: Actor::Administrator,
			},
		]
	}

	// FR-088 / FR-089: cada evento es interpretable por sí solo
	#[test]
	fn every_event_exposes_token_id_instant_and_actor() {
		for event in one_of_each() {
			assert_eq!(event.token_id(), &id());
			assert_eq!(event.occurred_at(), ts(10));
			let _ = event.actor();
		}
	}

	// FR-088: un tipo estable por cada hecho del token
	#[test]
	fn each_event_has_a_distinct_stable_name() {
		let names: Vec<&str> = one_of_each()
			.iter()
			.map(InitialAccessTokenEvent::name)
			.collect();
		assert_eq!(
			names,
			[
				"initial_access_token_issued",
				"initial_access_token_used",
				"initial_access_token_revoked",
			]
		);
	}
}
