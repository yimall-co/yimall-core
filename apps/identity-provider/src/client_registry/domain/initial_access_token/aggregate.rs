//! Agregado `InitialAccessToken`.
//!
//! Protege las invariantes del token (BR-004): un solo uso, expiración a
//! las 24 h de emitido y revocación solo mientras no se haya usado. Solo
//! conoce el hash del valor (NFR-009).

use super::{InitialAccessTokenEvent, InitialAccessTokenId};
use crate::client_registry::domain::client::{Actor, TokenHash};
use crate::shared_kernel::{DomainError, Timestamp};

/// Vigencia del token desde su emisión: 24 horas (FR-072, BR-004).
pub const INITIAL_ACCESS_TOKEN_TTL_SECS: i64 = 86_400;

/// Autorización de un solo uso para registrar un cliente con
/// `client_credentials` (BR-003).
///
/// Sin setters: cada cambio es un método con la intención del negocio.
#[derive(Debug, Clone)]
pub struct InitialAccessToken {
	id: InitialAccessTokenId,
	token_hash: TokenHash,
	issued_at: Timestamp,
	expires_at: Timestamp,
	used_at: Option<Timestamp>,
	revoked_at: Option<Timestamp>,
	events: Vec<InitialAccessTokenEvent>,
}

/// Estado persistible de un `InitialAccessToken`, sin eventos pendientes
/// (D-36). Lo extrae `InitialAccessToken::snapshot` y lo rehidrata
/// `InitialAccessToken::restore`.
#[derive(Debug, Clone, PartialEq)]
pub struct InitialAccessTokenSnapshot {
	pub id: InitialAccessTokenId,
	pub token_hash: TokenHash,
	pub issued_at: Timestamp,
	pub expires_at: Timestamp,
	pub used_at: Option<Timestamp>,
	pub revoked_at: Option<Timestamp>,
}

impl InitialAccessToken {
	/// Emite un token que expira 24 h después de `issued_at` (FR-071,
	/// FR-072, BR-004). Solo lo emite el administrador (FR-070 se comprueba
	/// en la aplicación).
	pub fn issue(id: InitialAccessTokenId, token_hash: TokenHash, issued_at: Timestamp) -> Self {
		let events = vec![InitialAccessTokenEvent::Issued {
			token_id: id.clone(),
			occurred_at: issued_at,
			actor: Actor::Administrator,
		}];
		Self {
			id,
			token_hash,
			issued_at,
			expires_at: issued_at.plus_secs(INITIAL_ACCESS_TOKEN_TTL_SECS),
			used_at: None,
			revoked_at: None,
			events,
		}
	}

	pub fn id(&self) -> &InitialAccessTokenId {
		&self.id
	}

	/// Hash del valor, para que un adaptador lo persista o lo busque.
	pub fn token_hash(&self) -> &TokenHash {
		&self.token_hash
	}

	pub fn issued_at(&self) -> Timestamp {
		self.issued_at
	}

	pub fn expires_at(&self) -> Timestamp {
		self.expires_at
	}

	pub fn used_at(&self) -> Option<Timestamp> {
		self.used_at
	}

	pub fn revoked_at(&self) -> Option<Timestamp> {
		self.revoked_at
	}

	/// Consume el token en un intento de registro: lo marca usado (FR-009,
	/// FR-011). Un token usado, revocado o expirado → `Unauthenticated`
	/// (FR-010).
	///
	/// D-10 (OQ-025): es válido solo si `now < expires_at`; en el instante
	/// exacto de las 24 h ya no lo es.
	pub fn consume(&mut self, now: Timestamp) -> Result<(), DomainError> {
		if self.used_at.is_some() {
			return Err(DomainError::unauthenticated(
				"FR-010: el initial access token ya fue usado",
			));
		}
		if self.revoked_at.is_some() {
			return Err(DomainError::unauthenticated(
				"FR-010: el initial access token fue revocado",
			));
		}
		if !now.is_before(self.expires_at) {
			return Err(DomainError::unauthenticated(
				"FR-010: el initial access token expiró",
			));
		}
		self.used_at = Some(now);
		self.events.push(InitialAccessTokenEvent::Used {
			token_id: self.id.clone(),
			occurred_at: now,
			actor: Actor::Integrator,
		});
		Ok(())
	}

	/// Revoca un token sin usar y vigente (FR-090, BR-004). Si ya está
	/// usado, revocado o expirado → `Conflict` (D-14, OQ-032).
	pub fn revoke(&mut self, now: Timestamp, actor: Actor) -> Result<(), DomainError> {
		if self.used_at.is_some() {
			return Err(DomainError::conflict(
				"D-14: no se puede revocar un initial access token ya usado",
			));
		}
		if self.revoked_at.is_some() {
			return Err(DomainError::conflict(
				"D-14: el initial access token ya está revocado",
			));
		}
		if !now.is_before(self.expires_at) {
			return Err(DomainError::conflict(
				"D-14: no se puede revocar un initial access token expirado",
			));
		}
		self.revoked_at = Some(now);
		self.events.push(InitialAccessTokenEvent::Revoked {
			token_id: self.id.clone(),
			occurred_at: now,
			actor,
		});
		Ok(())
	}

	/// Copia el estado persistible del agregado (sin eventos pendientes).
	pub fn snapshot(&self) -> InitialAccessTokenSnapshot {
		InitialAccessTokenSnapshot {
			id: self.id.clone(),
			token_hash: self.token_hash.clone(),
			issued_at: self.issued_at,
			expires_at: self.expires_at,
			used_at: self.used_at,
			revoked_at: self.revoked_at,
		}
	}

	/// Reconstruye un token ya guardado (D-36), sin eventos pendientes.
	///
	/// Constructor de confianza: no mira el reloj (un token expirado se
	/// restaura y `consume` lo rechazará) ni recalcula la vigencia. Solo
	/// comprueba la coherencia estructural: vence después de emitirse y no
	/// está a la vez usado y revocado (D-14: no se revoca un token usado).
	pub fn restore(snapshot: InitialAccessTokenSnapshot) -> Result<Self, DomainError> {
		let InitialAccessTokenSnapshot {
			id,
			token_hash,
			issued_at,
			expires_at,
			used_at,
			revoked_at,
		} = snapshot;
		if !issued_at.is_before(expires_at) {
			return Err(DomainError::invalid_client_metadata(
				"estado guardado incoherente: el token vence antes de emitirse",
			));
		}
		if used_at.is_some() && revoked_at.is_some() {
			return Err(DomainError::invalid_client_metadata(
				"estado guardado incoherente: el token está usado y revocado",
			));
		}
		Ok(Self {
			id,
			token_hash,
			issued_at,
			expires_at,
			used_at,
			revoked_at,
			events: Vec::new(),
		})
	}

	/// Entrega los eventos pendientes (en orden) y los descarta del agregado.
	/// La aplicación los publica solo tras confirmar la transacción.
	pub fn pull_events(&mut self) -> Vec<InitialAccessTokenEvent> {
		std::mem::take(&mut self.events)
	}
}

#[cfg(test)]
mod tests {
	use super::*;
	use crate::client_registry::domain::client::Actor;
	use crate::client_registry::domain::client::test_support::{token_hash, ts};
	use crate::client_registry::domain::initial_access_token::{
		InitialAccessTokenEvent, InitialAccessTokenId,
	};
	use crate::shared_kernel::DomainError;

	const ISSUED: i64 = 1_000_000;
	const DAY: i64 = 86_400;

	fn issued() -> InitialAccessToken {
		InitialAccessToken::issue(
			InitialAccessTokenId::parse("iat-0042").unwrap(),
			token_hash(7),
			ts(ISSUED),
		)
	}

	fn assert_unauthenticated(result: Result<(), DomainError>) {
		assert!(
			matches!(result, Err(DomainError::Unauthenticated { .. })),
			"{result:?}"
		);
	}

	// FR-071 / FR-072 / BR-004: expira 24 h después de la emisión
	#[test]
	fn fr072_issue_sets_expiry_24_hours_after_issuance() {
		let token = issued();
		assert_eq!(token.issued_at(), ts(ISSUED));
		assert_eq!(token.expires_at(), ts(ISSUED + DAY));
		assert_eq!(INITIAL_ACCESS_TOKEN_TTL_SECS, DAY);
		assert!(token.used_at().is_none());
		assert!(token.revoked_at().is_none());
		assert_eq!(token.id().as_str(), "iat-0042");
		assert_eq!(token.token_hash(), &token_hash(7));
	}

	// FR-088: emitir deja un evento `Issued` del administrador
	#[test]
	fn fr088_issue_records_an_issued_event_by_the_administrator() {
		let mut token = issued();
		let events = token.pull_events();
		assert_eq!(
			events,
			vec![InitialAccessTokenEvent::Issued {
				token_id: token.id().clone(),
				occurred_at: ts(ISSUED),
				actor: Actor::Administrator,
			}]
		);
		assert!(token.pull_events().is_empty());
	}

	// FR-009 / FR-088: consumir lo marca usado y deja un evento `Used`
	#[test]
	fn fr009_consume_marks_the_token_used_and_records_an_event() {
		let mut token = issued();
		token.pull_events();
		token.consume(ts(ISSUED + 3600)).unwrap();
		assert_eq!(token.used_at(), Some(ts(ISSUED + 3600)));
		assert_eq!(
			token.pull_events(),
			vec![InitialAccessTokenEvent::Used {
				token_id: token.id().clone(),
				occurred_at: ts(ISSUED + 3600),
				actor: Actor::Integrator,
			}]
		);
	}

	// FR-008 / D-10: un segundo antes de expirar sigue siendo válido
	#[test]
	fn d10_a_token_one_second_before_expiry_is_still_valid() {
		let mut token = issued();
		assert!(token.consume(ts(ISSUED + DAY - 1)).is_ok());
	}

	// D-10 (OQ-025): en el instante exacto de las 24 h ya no es válido
	#[test]
	fn d10_a_token_at_the_exact_expiry_instant_is_rejected() {
		let mut token = issued();
		assert_unauthenticated(token.consume(ts(ISSUED + DAY)));
		assert!(token.used_at().is_none(), "un rechazo no lo marca usado");
	}

	// FR-010 / FR-072: 24 h y 1 s después de emitido
	#[test]
	fn fr010_a_token_24_hours_and_one_second_after_issuance_is_rejected() {
		let mut token = issued();
		assert_unauthenticated(token.consume(ts(ISSUED + DAY + 1)));
	}

	// FR-010 / BR-004: un solo uso
	#[test]
	fn fr010_a_token_can_only_be_consumed_once() {
		let mut token = issued();
		token.consume(ts(ISSUED + 10)).unwrap();
		assert_unauthenticated(token.consume(ts(ISSUED + 20)));
		assert_eq!(
			token.used_at(),
			Some(ts(ISSUED + 10)),
			"conserva el primer uso"
		);
	}

	// FR-010: un rechazo no deja eventos nuevos
	#[test]
	fn a_rejected_consumption_records_no_event() {
		let mut token = issued();
		token.consume(ts(ISSUED + 10)).unwrap();
		token.pull_events();
		let _ = token.consume(ts(ISSUED + 20));
		assert!(token.pull_events().is_empty());
	}

	// FR-090 / BR-004: revocar un token sin usar lo invalida
	#[test]
	fn fr090_revoke_invalidates_an_unused_token() {
		let mut token = issued();
		token.pull_events();
		token
			.revoke(ts(ISSUED + 7200), Actor::Administrator)
			.unwrap();
		assert_eq!(token.revoked_at(), Some(ts(ISSUED + 7200)));
		assert_eq!(
			token.pull_events(),
			vec![InitialAccessTokenEvent::Revoked {
				token_id: token.id().clone(),
				occurred_at: ts(ISSUED + 7200),
				actor: Actor::Administrator,
			}]
		);
	}

	// FR-090 / FR-010: un token revocado ya no sirve para registrar
	#[test]
	fn fr010_a_revoked_token_cannot_be_consumed() {
		let mut token = issued();
		token
			.revoke(ts(ISSUED + 7200), Actor::Administrator)
			.unwrap();
		assert_unauthenticated(token.consume(ts(ISSUED + 10_000)));
		assert!(token.used_at().is_none());
	}

	// D-14 (OQ-032): revocar un token usado → Conflict
	#[test]
	fn d14_revoking_a_used_token_is_a_conflict() {
		let mut token = issued();
		token.consume(ts(ISSUED + 10)).unwrap();
		let result = token.revoke(ts(ISSUED + 20), Actor::Administrator);
		assert!(
			matches!(result, Err(DomainError::Conflict { .. })),
			"{result:?}"
		);
		assert!(token.revoked_at().is_none());
	}

	// D-14: revocar dos veces → Conflict
	#[test]
	fn d14_revoking_twice_is_a_conflict() {
		let mut token = issued();
		token.revoke(ts(ISSUED + 10), Actor::Administrator).unwrap();
		assert!(matches!(
			token.revoke(ts(ISSUED + 20), Actor::Administrator),
			Err(DomainError::Conflict { .. })
		));
		assert_eq!(token.revoked_at(), Some(ts(ISSUED + 10)));
	}

	// D-14: revocar un token expirado → Conflict (en el instante exacto, D-10)
	#[test]
	fn d14_revoking_an_expired_token_is_a_conflict() {
		for at in [ISSUED + DAY, ISSUED + DAY + 1] {
			let mut token = issued();
			assert!(matches!(
				token.revoke(ts(at), Actor::Administrator),
				Err(DomainError::Conflict { .. })
			));
			assert!(token.revoked_at().is_none());
		}
	}

	// D-14: un rechazo no deja eventos nuevos
	#[test]
	fn a_rejected_revocation_records_no_event() {
		let mut token = issued();
		token.consume(ts(ISSUED + 10)).unwrap();
		token.pull_events();
		let _ = token.revoke(ts(ISSUED + 20), Actor::Administrator);
		assert!(token.pull_events().is_empty());
	}

	// NFR-003 / NFR-009: ni el agregado ni sus eventos imprimen el hash
	#[test]
	fn nfr003_debug_output_of_the_token_and_its_events_never_shows_the_hash() {
		let mut token = InitialAccessToken::issue(
			InitialAccessTokenId::parse("iat-0042").unwrap(),
			crate::client_registry::domain::client::TokenHash::from_bytes(vec![222, 173, 190, 239])
				.unwrap(),
			ts(ISSUED),
		);
		token.consume(ts(ISSUED + 1)).unwrap();
		let rendered = format!("{token:?} {:?}", token.pull_events());
		assert!(!rendered.contains("222"), "{rendered}");
		assert!(!rendered.contains("173"), "{rendered}");
	}
}
