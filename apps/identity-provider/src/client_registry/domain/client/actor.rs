//! Quién ejecuta una operación sobre el cliente (FR-089).

use super::ClientId;

/// Actor de una operación: lo registran los eventos de dominio para la
/// auditoría (FR-089).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Actor {
	Administrator,
	/// El propio cliente registrado (RFC 7592).
	Client(ClientId),
	/// Quien registra un cliente, con o sin initial access token.
	Integrator,
}

impl Actor {
	/// Nombre estable del tipo de actor, para auditoría y persistencia.
	pub fn kind(&self) -> &'static str {
		match self {
			Self::Administrator => "administrator",
			Self::Client(_) => "client",
			Self::Integrator => "integrator",
		}
	}
}

#[cfg(test)]
mod tests {
	use super::*;
	use crate::client_registry::domain::client::test_support::client_id;

	// FR-089: el actor es administrador, cliente o integrador
	#[test]
	fn kind_names_each_actor() {
		assert_eq!(Actor::Administrator.kind(), "administrator");
		assert_eq!(Actor::Client(client_id()).kind(), "client");
		assert_eq!(Actor::Integrator.kind(), "integrator");
	}

	#[test]
	fn a_client_actor_carries_its_id() {
		let actor = Actor::Client(client_id());
		assert_eq!(actor, Actor::Client(client_id()));
		assert_ne!(actor, Actor::Administrator);
	}
}
