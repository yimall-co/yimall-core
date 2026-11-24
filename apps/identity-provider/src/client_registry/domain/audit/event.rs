//! Evento de auditoría inmutable.

use super::{AuditEventType, AuditSubject};
use crate::client_registry::domain::client::{Actor, ClientEvent, ClientId};
use crate::client_registry::domain::initial_access_token::InitialAccessTokenEvent;
use crate::shared_kernel::Timestamp;

/// Registro inmutable de un hecho del ciclo de vida (FR-087…FR-089).
///
/// Lleva solo tipo, instante, actor y sujeto afectado: ningún secreto, hash
/// ni token (NFR-003). Sin setters: una vez creado no cambia.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AuditEvent {
	event_type: AuditEventType,
	occurred_at: Timestamp,
	actor: Actor,
	subject: AuditSubject,
}

impl AuditEvent {
	pub fn new(
		event_type: AuditEventType,
		occurred_at: Timestamp,
		actor: Actor,
		subject: AuditSubject,
	) -> Self {
		Self {
			event_type,
			occurred_at,
			actor,
			subject,
		}
	}

	pub fn event_type(&self) -> AuditEventType {
		self.event_type
	}

	pub fn occurred_at(&self) -> Timestamp {
		self.occurred_at
	}

	pub fn actor(&self) -> &Actor {
		&self.actor
	}

	/// Tipo de actor: `administrator`, `client` o `integrator` (FR-089).
	pub fn actor_kind(&self) -> &'static str {
		self.actor.kind()
	}

	/// `client_id` del actor cuando es el propio cliente.
	pub fn actor_client_id(&self) -> Option<&ClientId> {
		match &self.actor {
			Actor::Client(id) => Some(id),
			Actor::Administrator | Actor::Integrator => None,
		}
	}

	pub fn subject(&self) -> &AuditSubject {
		&self.subject
	}
}

/// FR-087. Una revocación hecha por el propio cliente (RFC 7592) se audita
/// como eliminación; la hecha por el administrador, como revocación.
impl From<&ClientEvent> for AuditEvent {
	fn from(event: &ClientEvent) -> Self {
		let event_type = match event {
			ClientEvent::Registered { .. } => AuditEventType::ClientRegistered,
			ClientEvent::MetadataUpdated { .. } => AuditEventType::ClientMetadataUpdated,
			ClientEvent::SecretRotated { .. } => AuditEventType::ClientSecretRotated,
			ClientEvent::Suspended { .. } => AuditEventType::ClientSuspended,
			ClientEvent::Reactivated { .. } => AuditEventType::ClientReactivated,
			ClientEvent::Revoked {
				client_id, actor, ..
			} => match actor {
				Actor::Client(acting) if acting == client_id => AuditEventType::ClientDeleted,
				_ => AuditEventType::ClientRevoked,
			},
			ClientEvent::Promoted { .. } => AuditEventType::ClientPromoted,
			ClientEvent::Demoted { .. } => AuditEventType::ClientDemoted,
		};
		Self::new(
			event_type,
			event.occurred_at(),
			event.actor().clone(),
			AuditSubject::Client(event.client_id().clone()),
		)
	}
}

/// FR-088.
impl From<&InitialAccessTokenEvent> for AuditEvent {
	fn from(event: &InitialAccessTokenEvent) -> Self {
		let event_type = match event {
			InitialAccessTokenEvent::Issued { .. } => AuditEventType::InitialAccessTokenIssued,
			InitialAccessTokenEvent::Used { .. } => AuditEventType::InitialAccessTokenUsed,
			InitialAccessTokenEvent::Revoked { .. } => AuditEventType::InitialAccessTokenRevoked,
		};
		Self::new(
			event_type,
			event.occurred_at(),
			event.actor().clone(),
			AuditSubject::InitialAccessToken(event.token_id().clone()),
		)
	}
}

#[cfg(test)]
mod tests {
	use super::*;
	use crate::client_registry::domain::client::test_support::{client_id, secret_client, ts};
	use crate::client_registry::domain::client::{
		ClientEvent, ClientSecretHash, RegistrationOrigin, ScopeCatalog,
	};
	use crate::client_registry::domain::initial_access_token::{
		InitialAccessToken, InitialAccessTokenEvent, InitialAccessTokenId,
	};

	fn iat_id() -> InitialAccessTokenId {
		InitialAccessTokenId::parse("iat-0042").unwrap()
	}

	// FR-089: tipo, instante, actor y sujeto
	#[test]
	fn fr089_an_event_exposes_type_instant_actor_and_subject() {
		let event = AuditEvent::new(
			AuditEventType::ClientSuspended,
			ts(10),
			Actor::Administrator,
			AuditSubject::Client(client_id()),
		);
		assert_eq!(event.event_type(), AuditEventType::ClientSuspended);
		assert_eq!(event.occurred_at(), ts(10));
		assert_eq!(event.actor_kind(), "administrator");
		assert_eq!(event.actor_client_id(), None);
		assert_eq!(event.subject(), &AuditSubject::Client(client_id()));
	}

	// FR-089: el actor cliente aporta su client_id
	#[test]
	fn fr089_a_client_actor_exposes_its_client_id() {
		let event = AuditEvent::new(
			AuditEventType::ClientMetadataUpdated,
			ts(10),
			Actor::Client(client_id()),
			AuditSubject::Client(client_id()),
		);
		assert_eq!(event.actor_kind(), "client");
		assert_eq!(event.actor_client_id(), Some(&client_id()));
	}

	fn from_client(event: ClientEvent) -> AuditEvent {
		AuditEvent::from(&event)
	}

	// FR-087: cada hecho del ciclo de vida produce su tipo de auditoría
	#[test]
	fn fr087_each_client_event_maps_to_its_audit_type() {
		let id = client_id();
		let cases = [
			(
				ClientEvent::Registered {
					client_id: id.clone(),
					occurred_at: ts(10),
					actor: Actor::Integrator,
					origin: RegistrationOrigin::Token,
				},
				AuditEventType::ClientRegistered,
			),
			(
				ClientEvent::MetadataUpdated {
					client_id: id.clone(),
					occurred_at: ts(10),
					actor: Actor::Client(id.clone()),
				},
				AuditEventType::ClientMetadataUpdated,
			),
			(
				ClientEvent::SecretRotated {
					client_id: id.clone(),
					occurred_at: ts(10),
					actor: Actor::Administrator,
				},
				AuditEventType::ClientSecretRotated,
			),
			(
				ClientEvent::Suspended {
					client_id: id.clone(),
					occurred_at: ts(10),
					actor: Actor::Administrator,
				},
				AuditEventType::ClientSuspended,
			),
			(
				ClientEvent::Reactivated {
					client_id: id.clone(),
					occurred_at: ts(10),
					actor: Actor::Administrator,
				},
				AuditEventType::ClientReactivated,
			),
			(
				ClientEvent::Revoked {
					client_id: id.clone(),
					occurred_at: ts(10),
					actor: Actor::Administrator,
				},
				AuditEventType::ClientRevoked,
			),
			(
				ClientEvent::Promoted {
					client_id: id.clone(),
					occurred_at: ts(10),
					actor: Actor::Administrator,
				},
				AuditEventType::ClientPromoted,
			),
			(
				ClientEvent::Demoted {
					client_id: id.clone(),
					occurred_at: ts(10),
					actor: Actor::Administrator,
				},
				AuditEventType::ClientDemoted,
			),
		];
		for (event, expected) in cases {
			let actor = event.actor().clone();
			let audit = from_client(event);
			assert_eq!(audit.event_type(), expected);
			assert_eq!(audit.occurred_at(), ts(10));
			assert_eq!(audit.subject(), &AuditSubject::Client(id.clone()));
			assert_eq!(audit.actor_kind(), actor.kind());
		}
	}

	// FR-087 / US-021: la eliminación por el propio cliente se distingue de
	// la revocación por el administrador
	#[test]
	fn fr087_a_revocation_by_the_client_itself_is_audited_as_a_deletion() {
		let id = client_id();
		let deleted = from_client(ClientEvent::Revoked {
			client_id: id.clone(),
			occurred_at: ts(10),
			actor: Actor::Client(id.clone()),
		});
		assert_eq!(deleted.event_type(), AuditEventType::ClientDeleted);
		assert_eq!(deleted.actor_client_id(), Some(&id));

		let revoked = from_client(ClientEvent::Revoked {
			client_id: id,
			occurred_at: ts(10),
			actor: Actor::Administrator,
		});
		assert_eq!(revoked.event_type(), AuditEventType::ClientRevoked);
	}

	// FR-088: emisión, uso y revocación del initial access token
	#[test]
	fn fr088_each_token_event_maps_to_its_audit_type() {
		let cases = [
			(
				InitialAccessTokenEvent::Issued {
					token_id: iat_id(),
					occurred_at: ts(10),
					actor: Actor::Administrator,
				},
				AuditEventType::InitialAccessTokenIssued,
				"administrator",
			),
			(
				InitialAccessTokenEvent::Used {
					token_id: iat_id(),
					occurred_at: ts(10),
					actor: Actor::Integrator,
				},
				AuditEventType::InitialAccessTokenUsed,
				"integrator",
			),
			(
				InitialAccessTokenEvent::Revoked {
					token_id: iat_id(),
					occurred_at: ts(10),
					actor: Actor::Administrator,
				},
				AuditEventType::InitialAccessTokenRevoked,
				"administrator",
			),
		];
		for (event, expected, actor_kind) in cases {
			let audit = AuditEvent::from(&event);
			assert_eq!(audit.event_type(), expected);
			assert_eq!(audit.occurred_at(), ts(10));
			assert_eq!(audit.actor_kind(), actor_kind);
			assert_eq!(audit.subject(), &AuditSubject::InitialAccessToken(iat_id()));
		}
	}

	// NFR-003: ningún secreto, hash ni token llega al evento de auditoría ni
	// a su `Debug`
	#[test]
	fn nfr003_audit_events_built_from_real_aggregates_carry_no_secrets() {
		let secret_marker = vec![222, 173, 190, 239, 11, 22, 33, 44];
		let mut client = secret_client();
		client
			.rotate_secret(
				ClientSecretHash::from_bytes(secret_marker.clone()).unwrap(),
				ts(2000),
				Actor::Administrator,
			)
			.unwrap();
		client.suspend(ts(2001), Actor::Administrator).unwrap();
		client.reactivate(ts(2002), Actor::Administrator).unwrap();
		client
			.promote(&ScopeCatalog::default_mvp(), ts(2003), Actor::Administrator)
			.unwrap();

		let mut token = InitialAccessToken::issue(
			iat_id(),
			crate::client_registry::domain::client::TokenHash::from_bytes(secret_marker).unwrap(),
			ts(3000),
		);
		token.consume(ts(3001)).unwrap();

		let mut rendered = String::new();
		for event in client.pull_events() {
			rendered.push_str(&format!("{:?}", AuditEvent::from(&event)));
		}
		for event in token.pull_events() {
			rendered.push_str(&format!("{:?}", AuditEvent::from(&event)));
		}
		for forbidden in [
			"222", "173", "190", "239", "hash", "Hash", "secret_", "[11, 22",
		] {
			assert!(!rendered.contains(forbidden), "{forbidden} en {rendered}");
		}
		assert!(rendered.contains("ClientSecretRotated"), "{rendered}");
	}

	#[test]
	fn an_audit_event_is_a_comparable_immutable_value() {
		let a = AuditEvent::new(
			AuditEventType::ClientPromoted,
			ts(1),
			Actor::Administrator,
			AuditSubject::Client(client_id()),
		);
		assert_eq!(a.clone(), a);
	}
}
