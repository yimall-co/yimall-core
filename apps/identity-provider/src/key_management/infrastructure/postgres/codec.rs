//! Conversión entre el dominio y las entidades SeaORM.
//!
//! El esquema de persistencia vive solo aquí, en `entity/` y en
//! `migration/` (la infraestructura): el dominio entrega y recibe tipos de
//! dominio (`KeySnapshot`, `AuditEvent`). Los instantes se guardan como
//! `timestamptz` y se leen como segundos desde la época.

use sea_orm::ActiveValue::{NotSet, Set};
use sea_orm::prelude::DateTimeUtc;

use super::entity::{audit_event, key};
use super::error::corrupt_data;
use crate::key_management::domain::{
	Actor, AdministratorId, Algorithm, AuditEvent, AuditEventType, EncryptedPrivateKey, Key,
	KeySnapshot, KeyStatus, Kid, NONCE_LEN, PublicJwk,
};
use crate::shared_kernel::{DomainError, Timestamp};

/// Segundos desde la época -> instante de la columna `timestamptz`.
pub(super) fn to_datetime(at: Timestamp) -> Result<DateTimeUtc, DomainError> {
	DateTimeUtc::from_timestamp(at.epoch_secs(), 0)
		.ok_or_else(|| DomainError::unavailable("instante fuera del rango del almacenamiento"))
}

/// Instante de la columna `timestamptz` -> [`Timestamp`].
pub(super) fn to_timestamp(at: DateTimeUtc) -> Timestamp {
	Timestamp::from_epoch_secs(at.timestamp())
}

fn optional_datetime(at: Option<Timestamp>) -> Result<Option<DateTimeUtc>, DomainError> {
	at.map(to_datetime).transpose()
}

// ---- Claves ----------------------------------------------------------------

/// Clave -> fila. El material privado va **ya cifrado** (el agregado solo lo
/// conoce así).
pub(super) fn key_to_active(key: &Key) -> Result<key::ActiveModel, DomainError> {
	let s = key.snapshot();
	let (version, nonce, ciphertext) = match &s.private_key {
		Some(material) => (
			Some(i16::from(material.format_version())),
			Some(material.nonce().to_vec()),
			Some(material.ciphertext().to_vec()),
		),
		None => (None, None, None),
	};
	Ok(key::ActiveModel {
		kid: Set(s.kid.as_str().to_owned()),
		alg: Set(s.algorithm.as_str().to_owned()),
		key_use: Set(s.algorithm.key_use().as_str().to_owned()),
		kty: Set(s.algorithm.key_type().as_str().to_owned()),
		crv: Set(s.algorithm.curve().map(str::to_owned)),
		public_jwk: Set(s.public_jwk.to_json()),
		status: Set(s.status.as_str().to_owned()),
		generated_at: Set(to_datetime(s.generated_at)?),
		published_at: Set(optional_datetime(s.published_at)?),
		activated_at: Set(optional_datetime(s.activated_at)?),
		retired_at: Set(optional_datetime(s.retired_at)?),
		expired_at: Set(optional_datetime(s.expired_at)?),
		revoked_at: Set(optional_datetime(s.revoked_at)?),
		discarded_at: Set(optional_datetime(s.discarded_at)?),
		private_format_version: Set(version),
		private_nonce: Set(nonce),
		private_ciphertext: Set(ciphertext),
	})
}

/// Fila -> clave. Un dato que no se puede interpretar es un fallo de
/// almacenamiento (`Unavailable`), no un error del llamante.
pub(super) fn key_from_model(model: key::Model) -> Result<Key, DomainError> {
	let private_key = match (
		model.private_format_version,
		model.private_nonce,
		model.private_ciphertext,
	) {
		(Some(version), Some(nonce), Some(ciphertext)) => {
			let version = u8::try_from(version).map_err(|_| corrupt_data())?;
			let nonce: [u8; NONCE_LEN] = nonce.try_into().map_err(|_| corrupt_data())?;
			Some(EncryptedPrivateKey::new(version, nonce, ciphertext).map_err(|_| corrupt_data())?)
		}
		(None, None, None) => None,
		_ => return Err(corrupt_data()),
	};
	let date = |at: Option<DateTimeUtc>| at.map(to_timestamp);
	Key::restore(KeySnapshot {
		kid: Kid::parse(&model.kid).map_err(|_| corrupt_data())?,
		algorithm: Algorithm::parse(&model.alg).map_err(|_| corrupt_data())?,
		public_jwk: PublicJwk::from_json(&model.public_jwk).map_err(|_| corrupt_data())?,
		private_key,
		status: KeyStatus::parse(&model.status).map_err(|_| corrupt_data())?,
		generated_at: to_timestamp(model.generated_at),
		published_at: date(model.published_at),
		activated_at: date(model.activated_at),
		retired_at: date(model.retired_at),
		expired_at: date(model.expired_at),
		revoked_at: date(model.revoked_at),
		discarded_at: date(model.discarded_at),
	})
	.map_err(|_| corrupt_data())
}

// ---- Auditoría -------------------------------------------------------------

pub(super) fn audit_to_active(event: &AuditEvent) -> Result<audit_event::ActiveModel, DomainError> {
	Ok(audit_event::ActiveModel {
		id: NotSet,
		event_type: Set(event.event_type().as_str().to_owned()),
		kid: Set(event.kid().as_str().to_owned()),
		alg: Set(event.algorithm().as_str().to_owned()),
		occurred_at: Set(to_datetime(event.occurred_at())?),
		actor_kind: Set(event.actor().kind().to_owned()),
		actor_administrator_id: Set(event
			.actor()
			.administrator_id()
			.map(|id| id.as_str().to_owned())),
	})
}

pub(super) fn audit_from_model(row: audit_event::Model) -> Result<AuditEvent, DomainError> {
	let actor = match (row.actor_kind.as_str(), row.actor_administrator_id) {
		("rotation_scheduler", None) => Actor::RotationScheduler,
		("administrator", Some(id)) => {
			Actor::Administrator(AdministratorId::parse(&id).map_err(|_| corrupt_data())?)
		}
		_ => return Err(corrupt_data()),
	};
	Ok(AuditEvent::new(
		AuditEventType::parse(&row.event_type).map_err(|_| corrupt_data())?,
		Kid::parse(&row.kid).map_err(|_| corrupt_data())?,
		Algorithm::parse(&row.alg).map_err(|_| corrupt_data())?,
		to_timestamp(row.occurred_at),
		actor,
	))
}

#[cfg(test)]
mod tests {
	use super::*;
	use crate::key_management::domain::{Actor, NewKey};

	fn sample_key() -> Key {
		let jwk = PublicJwk::okp_ed25519(&[4; 32]).unwrap();
		Key::register_active(
			NewKey {
				algorithm: Algorithm::EdDsa,
				public_jwk: jwk,
				private_key: EncryptedPrivateKey::new(1, [2; NONCE_LEN], vec![3; 40]).unwrap(),
				generated_at: Timestamp::from_epoch_secs(1_800_000_000),
			},
			Actor::RotationScheduler,
		)
		.unwrap()
	}

	fn model_of(key: &Key) -> key::Model {
		let a = key_to_active(key).unwrap();
		key::Model {
			kid: a.kid.unwrap(),
			alg: a.alg.unwrap(),
			key_use: a.key_use.unwrap(),
			kty: a.kty.unwrap(),
			crv: a.crv.unwrap(),
			public_jwk: a.public_jwk.unwrap(),
			status: a.status.unwrap(),
			generated_at: a.generated_at.unwrap(),
			published_at: a.published_at.unwrap(),
			activated_at: a.activated_at.unwrap(),
			retired_at: a.retired_at.unwrap(),
			expired_at: a.expired_at.unwrap(),
			revoked_at: a.revoked_at.unwrap(),
			discarded_at: a.discarded_at.unwrap(),
			private_format_version: a.private_format_version.unwrap(),
			private_nonce: a.private_nonce.unwrap(),
			private_ciphertext: a.private_ciphertext.unwrap(),
		}
	}

	#[test]
	fn a_key_survives_the_row_round_trip() {
		let key = sample_key();
		assert_eq!(
			key_from_model(model_of(&key)).unwrap().snapshot(),
			key.snapshot()
		);
	}

	#[test]
	fn the_row_carries_only_the_encrypted_material() {
		let model = model_of(&sample_key());
		assert_eq!(model.private_ciphertext.as_deref(), Some(&[3_u8; 40][..]));
		assert_eq!(model.private_nonce.as_deref(), Some(&[2_u8; 12][..]));
		assert!(model.public_jwk.get("d").is_none());
		// Debug del modelo no imprime el material
		assert!(!format!("{model:?}").contains("[3, 3"));
	}

	#[test]
	fn a_malformed_row_is_reported_as_unavailable() {
		let good = model_of(&sample_key());
		let mut incomplete = good.clone();
		incomplete.private_nonce = None;
		let mut bad_nonce = good.clone();
		bad_nonce.private_nonce = Some(vec![1; 5]);
		let mut bad_kid = good.clone();
		bad_kid.kid = "corto".to_owned();
		let mut bad_status = good.clone();
		bad_status.status = "otro".to_owned();
		let mut private_jwk = good.clone();
		private_jwk.public_jwk["d"] = serde_json::json!("AQAB");
		for broken in [incomplete, bad_nonce, bad_kid, bad_status, private_jwk] {
			assert!(matches!(
				key_from_model(broken),
				Err(DomainError::Unavailable { .. })
			));
		}
	}

	#[test]
	fn an_audit_event_survives_the_row_round_trip() {
		let key = sample_key();
		let event = AuditEvent::new(
			AuditEventType::Revocation,
			key.kid().clone(),
			Algorithm::EdDsa,
			Timestamp::from_epoch_secs(5),
			Actor::Administrator(AdministratorId::parse("admin-1").unwrap()),
		);
		let a = audit_to_active(&event).unwrap();
		let row = audit_event::Model {
			id: 1,
			event_type: a.event_type.unwrap(),
			kid: a.kid.unwrap(),
			alg: a.alg.unwrap(),
			occurred_at: a.occurred_at.unwrap(),
			actor_kind: a.actor_kind.unwrap(),
			actor_administrator_id: a.actor_administrator_id.unwrap(),
		};
		assert_eq!(audit_from_model(row).unwrap(), event);
	}
}
