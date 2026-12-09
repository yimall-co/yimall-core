//! Agregado `Key`.
//!
//! Protege las invariantes de una clave: coherencia entre algoritmo y JWK
//! (BR-003), `kid` = huella RFC 7638 (FR-005), las transiciones de la
//! sección 11 de la SPEC y la destrucción del material privado al expirar,
//! revocar o descartar (BR-010). Las reglas que cruzan claves (una activa y
//! a lo sumo una siguiente por algoritmo, `kid` único) las hace cumplir el
//! repositorio (NFR-007).
//!
//! Los plazos (90 días, 24 horas, 97 días…) los decide el programador de
//! rotación de la capa de aplicación (T-03); el agregado solo valida el
//! estado de partida, la monotonía del tiempo y emite los eventos.

use super::{KeyEvent, KeyEventKind};
use crate::key_management::domain::{
	Actor, Algorithm, EncryptedPrivateKey, KeyStatus, Kid, PublicJwk,
};
use crate::shared_kernel::{DomainError, Timestamp};

/// Una clave criptográfica del Identity Provider.
///
/// Sin setters públicos: cada cambio es un método con la intención del
/// negocio. `Debug` no revela material privado (el cifrado se redacta).
#[derive(Debug, Clone)]
pub struct Key {
	state: KeySnapshot,
	events: Vec<KeyEvent>,
}

/// Estado persistible de una `Key`, sin eventos pendientes. Lo extrae
/// [`Key::snapshot`] y lo rehidrata [`Key::restore`].
#[derive(Debug, Clone, PartialEq)]
pub struct KeySnapshot {
	pub kid: Kid,
	pub algorithm: Algorithm,
	pub public_jwk: PublicJwk,
	/// `None` cuando el material se destruyó (BR-010).
	pub private_key: Option<EncryptedPrivateKey>,
	pub status: KeyStatus,
	pub generated_at: Timestamp,
	pub published_at: Option<Timestamp>,
	pub activated_at: Option<Timestamp>,
	pub retired_at: Option<Timestamp>,
	pub expired_at: Option<Timestamp>,
	pub revoked_at: Option<Timestamp>,
	pub discarded_at: Option<Timestamp>,
}

/// Datos de una clave recién generada. El `kid` no se elige: sale del JWK.
#[derive(Debug, Clone)]
pub struct NewKey {
	pub algorithm: Algorithm,
	pub public_jwk: PublicJwk,
	/// Material privado ya cifrado con la clave maestra (FR-031).
	pub private_key: EncryptedPrivateKey,
	pub generated_at: Timestamp,
}

impl Key {
	/// Registra una clave que nace **activa**, sin pre-publicación (FR-003,
	/// FR-014, FR-017). Emite generación y activación.
	pub fn register_active(data: NewKey, actor: Actor) -> Result<Self, DomainError> {
		let mut key = Self::generate(data, KeyStatus::Active)?;
		let at = key.state.generated_at;
		key.state.published_at = Some(at);
		key.state.activated_at = Some(at);
		key.record(KeyEventKind::Generated, at, &actor);
		key.record(KeyEventKind::Activated, at, &actor);
		Ok(key)
	}

	/// Registra una clave **siguiente**: se publica en el JWKS al generarla
	/// (FR-006, FR-015, FR-019). Emite generación y publicación.
	pub fn register_next(data: NewKey, actor: Actor) -> Result<Self, DomainError> {
		let mut key = Self::generate(data, KeyStatus::Next)?;
		let at = key.state.generated_at;
		key.state.published_at = Some(at);
		key.record(KeyEventKind::Generated, at, &actor);
		key.record(KeyEventKind::Published, at, &actor);
		Ok(key)
	}

	fn generate(data: NewKey, status: KeyStatus) -> Result<Self, DomainError> {
		if !data.public_jwk.is_valid_for(data.algorithm) {
			return Err(DomainError::invalid_key(
				"el JWK no corresponde al algoritmo (BR-003)",
			));
		}
		Ok(Self {
			state: KeySnapshot {
				kid: Kid::from_public_jwk(&data.public_jwk),
				algorithm: data.algorithm,
				public_jwk: data.public_jwk,
				private_key: Some(data.private_key),
				status,
				generated_at: data.generated_at,
				published_at: None,
				activated_at: None,
				retired_at: None,
				expired_at: None,
				revoked_at: None,
				discarded_at: None,
			},
			events: Vec::new(),
		})
	}

	/// Rehidrata una clave ya guardada. Valida invariantes **estructurales**
	/// (huella, JWK y algoritmo, material y fechas según el estado) sin
	/// aplicar políticas vigentes, para no invalidar registros históricos. No
	/// emite eventos.
	pub fn restore(snapshot: KeySnapshot) -> Result<Self, DomainError> {
		let corrupt = |detail: &str| DomainError::invalid_key(detail.to_owned());
		let s = &snapshot;
		if s.kid != Kid::from_public_jwk(&s.public_jwk) {
			return Err(corrupt("el kid no es la huella del JWK"));
		}
		if !s.public_jwk.is_valid_for(s.algorithm) {
			return Err(corrupt("el JWK no corresponde al algoritmo"));
		}
		if s.private_key.is_some() != s.status.holds_private_material() {
			return Err(corrupt("el material privado no corresponde al estado"));
		}
		if s.status.is_published() && s.published_at.is_none() {
			return Err(corrupt("falta la fecha de publicación"));
		}
		let state_date = match s.status {
			KeyStatus::Next => Some(s.published_at),
			KeyStatus::Active => Some(s.activated_at),
			KeyStatus::Retired => Some(s.retired_at),
			KeyStatus::Expired => Some(s.expired_at),
			KeyStatus::Revoked => Some(s.revoked_at),
			KeyStatus::Discarded => Some(s.discarded_at),
		};
		if state_date.is_some_and(|date| date.is_none()) {
			return Err(corrupt("falta la fecha del estado"));
		}
		if matches!(s.status, KeyStatus::Retired | KeyStatus::Expired) && s.activated_at.is_none() {
			return Err(corrupt("una clave retirada o expirada fue activa"));
		}
		Ok(Self {
			state: snapshot,
			events: Vec::new(),
		})
	}

	pub fn kid(&self) -> &Kid {
		&self.state.kid
	}

	pub fn algorithm(&self) -> Algorithm {
		self.state.algorithm
	}

	pub fn public_jwk(&self) -> &PublicJwk {
		&self.state.public_jwk
	}

	pub fn status(&self) -> KeyStatus {
		self.state.status
	}

	/// Material privado cifrado; `None` si ya se destruyó. Solo para que un
	/// adaptador lo persista o lo descifre dentro del contexto.
	pub fn private_key(&self) -> Option<&EncryptedPrivateKey> {
		self.state.private_key.as_ref()
	}

	pub fn has_private_material(&self) -> bool {
		self.state.private_key.is_some()
	}

	pub fn generated_at(&self) -> Timestamp {
		self.state.generated_at
	}

	pub fn published_at(&self) -> Option<Timestamp> {
		self.state.published_at
	}

	pub fn activated_at(&self) -> Option<Timestamp> {
		self.state.activated_at
	}

	pub fn retired_at(&self) -> Option<Timestamp> {
		self.state.retired_at
	}

	pub fn expired_at(&self) -> Option<Timestamp> {
		self.state.expired_at
	}

	pub fn revoked_at(&self) -> Option<Timestamp> {
		self.state.revoked_at
	}

	pub fn discarded_at(&self) -> Option<Timestamp> {
		self.state.discarded_at
	}

	/// Estado persistible, sin eventos pendientes.
	pub fn snapshot(&self) -> KeySnapshot {
		self.state.clone()
	}

	/// Extrae (y vacía) los eventos pendientes. La aplicación los guarda en
	/// la auditoría dentro de la misma transacción (FR-037).
	pub fn pull_events(&mut self) -> Vec<KeyEvent> {
		std::mem::take(&mut self.events)
	}

	/// Siguiente → activa (FR-007, FR-014).
	pub fn activate(&mut self, now: Timestamp, actor: Actor) -> Result<(), DomainError> {
		self.begin(now, &[KeyStatus::Next], "activar")?;
		self.state.status = KeyStatus::Active;
		self.state.activated_at = Some(now);
		self.record(KeyEventKind::Activated, now, &actor);
		Ok(())
	}

	/// Activa → retirada (FR-007, FR-012). Conserva el material privado: la
	/// clave retirada de cifrado sigue descifrando (FR-010).
	pub fn retire(&mut self, now: Timestamp, actor: Actor) -> Result<(), DomainError> {
		self.begin(now, &[KeyStatus::Active], "retirar")?;
		self.state.status = KeyStatus::Retired;
		self.state.retired_at = Some(now);
		self.record(KeyEventKind::Retired, now, &actor);
		Ok(())
	}

	/// Retirada → expirada; destruye el material privado (FR-009, FR-010).
	pub fn expire(&mut self, now: Timestamp, actor: Actor) -> Result<(), DomainError> {
		self.begin(now, &[KeyStatus::Retired], "expirar")?;
		self.state.status = KeyStatus::Expired;
		self.state.expired_at = Some(now);
		self.state.private_key = None;
		self.record(KeyEventKind::Expired, now, &actor);
		Ok(())
	}

	/// Siguiente, activa o retirada → revocada; destruye el material privado
	/// (FR-017, FR-018, FR-019, BR-008). Una clave expirada, revocada o
	/// descartada no se revoca (FR-020): `Conflict`.
	pub fn revoke(&mut self, now: Timestamp, actor: Actor) -> Result<(), DomainError> {
		self.begin(
			now,
			&[KeyStatus::Next, KeyStatus::Active, KeyStatus::Retired],
			"revocar",
		)?;
		self.state.status = KeyStatus::Revoked;
		self.state.revoked_at = Some(now);
		self.state.private_key = None;
		self.record(KeyEventKind::Revoked, now, &actor);
		Ok(())
	}

	/// Siguiente → descartada, al revocar la activa de su algoritmo (BR-008);
	/// destruye el material privado.
	pub fn discard(&mut self, now: Timestamp, actor: Actor) -> Result<(), DomainError> {
		self.begin(now, &[KeyStatus::Next], "descartar")?;
		self.state.status = KeyStatus::Discarded;
		self.state.discarded_at = Some(now);
		self.state.private_key = None;
		self.record(KeyEventKind::Discarded, now, &actor);
		Ok(())
	}

	/// Comprueba el estado de partida y que el tiempo no retroceda.
	fn begin(&self, now: Timestamp, from: &[KeyStatus], action: &str) -> Result<(), DomainError> {
		if !from.contains(&self.state.status) {
			return Err(DomainError::conflict(format!(
				"no se puede {action} una clave en estado {}",
				self.state.status.as_str()
			)));
		}
		if now.is_before(self.latest_instant()) {
			return Err(DomainError::conflict(format!(
				"no se puede {action} una clave en un instante anterior a su último cambio"
			)));
		}
		Ok(())
	}

	fn latest_instant(&self) -> Timestamp {
		let s = &self.state;
		[
			s.published_at,
			s.activated_at,
			s.retired_at,
			s.expired_at,
			s.revoked_at,
			s.discarded_at,
		]
		.into_iter()
		.flatten()
		.fold(s.generated_at, |latest, at| {
			if at.is_after(latest) { at } else { latest }
		})
	}

	fn record(&mut self, kind: KeyEventKind, at: Timestamp, actor: &Actor) {
		self.events.push(KeyEvent {
			kind,
			kid: self.state.kid.clone(),
			algorithm: self.state.algorithm,
			occurred_at: at,
			actor: actor.clone(),
		});
	}
}
