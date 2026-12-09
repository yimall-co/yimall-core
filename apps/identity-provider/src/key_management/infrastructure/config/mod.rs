//! Configuración de `key-management`, leída del entorno.
//!
//! La clave maestra ausente o inválida **no** es un error de arranque: el
//! servicio arranca en modo degradado (FR-033, decisión 3). Por eso leer la
//! configuración nunca falla; el estado de la clave maestra se conserva para
//! que el arranque lo explique.

use std::fmt;
use std::sync::Arc;

use thiserror::Error;
use url::Url;

use super::crypto::{AesGcmPrivateKeyCipher, MasterKey};
use crate::key_management::application::{Custody, DegradedReason};

/// Variable con la clave maestra: 32 bytes en base64.
pub const MASTER_KEY_VAR: &str = "IDP_KEY_MASTER_KEY";

/// Variable con el `issuer` público: URL `https` base del Identity Provider.
/// De ella sale el `jwks_uri` (`<IDP_ISSUER>/jwks.json`).
pub const ISSUER_VAR: &str = "IDP_ISSUER";

/// Error de configuración de `key-management`. Nunca incluye secretos.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum KeyConfigError {
	#[error("falta la variable de entorno obligatoria IDP_ISSUER")]
	IssuerMissing,
	#[error("la variable IDP_ISSUER no es válida: {0}")]
	IssuerInvalid(&'static str),
}

/// Estado del `issuer` configurado. A diferencia de la clave maestra, un
/// `issuer` ausente o inválido **sí** impide arrancar: sin él no hay
/// `jwks_uri` ni documento de descubrimiento; lo decide quien arranca con
/// [`KeyManagementConfig::issuer`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum IssuerSetting {
	Missing,
	Invalid(&'static str),
	Valid(String),
}

/// Estado de la clave maestra configurada.
pub enum MasterKeySetting {
	Missing,
	Invalid,
	Valid(MasterKey),
}

/// Configuración de `key-management`. `Debug` oculta la clave maestra.
pub struct KeyManagementConfig {
	pub master_key: MasterKeySetting,
	pub issuer: IssuerSetting,
}

impl KeyManagementConfig {
	/// Lee la configuración de las variables de entorno del proceso.
	pub fn from_env() -> Self {
		Self::from_lookup(|name| std::env::var(name).ok())
	}

	/// Igual que `from_env` con una fuente de variables inyectada (pruebas).
	/// Una variable vacía cuenta como ausente.
	pub fn from_lookup(lookup: impl Fn(&str) -> Option<String>) -> Self {
		let master_key = match lookup(MASTER_KEY_VAR).filter(|value| !value.trim().is_empty()) {
			None => MasterKeySetting::Missing,
			Some(raw) => match MasterKey::from_base64(&raw) {
				Ok(key) => MasterKeySetting::Valid(key),
				Err(_) => MasterKeySetting::Invalid,
			},
		};
		let issuer = match lookup(ISSUER_VAR).filter(|value| !value.is_empty()) {
			None => IssuerSetting::Missing,
			Some(raw) => match validate_issuer(&raw) {
				Ok(()) => IssuerSetting::Valid(raw),
				Err(reason) => IssuerSetting::Invalid(reason),
			},
		};
		Self { master_key, issuer }
	}

	/// El `issuer` válido, o el error que impide arrancar.
	pub fn issuer(&self) -> Result<&str, KeyConfigError> {
		match &self.issuer {
			IssuerSetting::Valid(issuer) => Ok(issuer),
			IssuerSetting::Missing => Err(KeyConfigError::IssuerMissing),
			IssuerSetting::Invalid(reason) => Err(KeyConfigError::IssuerInvalid(reason)),
		}
	}

	/// La custodia que se deriva de la configuración (FR-031, FR-033).
	pub fn custody(&self) -> Custody {
		match &self.master_key {
			MasterKeySetting::Valid(key) => {
				Custody::Available(Arc::new(AesGcmPrivateKeyCipher::new(key)))
			}
			MasterKeySetting::Missing => Custody::Unavailable(DegradedReason::MasterKeyMissing),
			MasterKeySetting::Invalid => Custody::Unavailable(DegradedReason::MasterKeyInvalid),
		}
	}
}

/// Como `IDP_REGISTRATION_ENDPOINT`: URL absoluta `https` con host, sin
/// consulta ni fragmento (OpenID Connect Discovery 1.0, sección 3: el
/// `issuer` es una URL `https` sin consulta ni fragmento).
fn validate_issuer(raw: &str) -> Result<(), &'static str> {
	let url = Url::parse(raw).map_err(|_| "debe ser una URL absoluta")?;
	if url.scheme() != "https" || url.host_str().is_none() {
		return Err("debe ser una URL https con host");
	}
	if url.query().is_some() || url.fragment().is_some() {
		return Err("no debe llevar consulta ni fragmento");
	}
	Ok(())
}

impl fmt::Debug for KeyManagementConfig {
	fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
		let state = match self.master_key {
			MasterKeySetting::Missing => "missing",
			MasterKeySetting::Invalid => "invalid",
			MasterKeySetting::Valid(_) => "<redacted>",
		};
		f.debug_struct("KeyManagementConfig")
			.field("master_key", &state)
			.field("issuer", &self.issuer)
			.finish()
	}
}

#[cfg(test)]
mod tests {
	use base64::Engine;
	use base64::engine::general_purpose::STANDARD;

	use super::*;

	fn config(value: Option<&str>) -> KeyManagementConfig {
		let value = value.map(str::to_owned);
		KeyManagementConfig::from_lookup(move |name| {
			(name == MASTER_KEY_VAR).then(|| value.clone()).flatten()
		})
	}

	// FR-031: una clave maestra válida habilita la custodia
	#[test]
	fn a_valid_master_key_enables_custody() {
		let cfg = config(Some(&STANDARD.encode([5_u8; 32])));
		assert!(matches!(cfg.custody(), Custody::Available(_)));
	}

	// FR-033: ausente, vacía o inválida => modo degradado, sin error
	#[test]
	fn a_missing_or_empty_master_key_degrades() {
		for value in [None, Some(""), Some("   ")] {
			assert!(matches!(
				config(value).custody(),
				Custody::Unavailable(DegradedReason::MasterKeyMissing)
			));
		}
	}

	#[test]
	fn an_invalid_master_key_degrades() {
		for value in [
			"no es base64 ***".to_owned(),
			STANDARD.encode([1_u8; 16]),
			STANDARD.encode([1_u8; 33]),
		] {
			assert!(matches!(
				config(Some(&value)).custody(),
				Custody::Unavailable(DegradedReason::MasterKeyInvalid)
			));
		}
	}

	fn with_issuer(value: Option<&str>) -> KeyManagementConfig {
		let value = value.map(str::to_owned);
		KeyManagementConfig::from_lookup(move |name| {
			(name == ISSUER_VAR).then(|| value.clone()).flatten()
		})
	}

	// FR-028: IDP_ISSUER https válido; sin él (o inválido) no se puede arrancar
	#[test]
	fn a_valid_https_issuer_is_accepted() {
		for raw in [
			"https://idp.yimall.co",
			"https://idp.yimall.co/",
			"https://idp.yimall.co/tenant",
		] {
			assert_eq!(with_issuer(Some(raw)).issuer(), Ok(raw), "{raw}");
		}
	}

	#[test]
	fn a_missing_or_empty_issuer_is_an_error() {
		for value in [None, Some("")] {
			assert_eq!(
				with_issuer(value).issuer(),
				Err(KeyConfigError::IssuerMissing)
			);
		}
	}

	#[test]
	fn an_invalid_issuer_is_an_error() {
		for raw in [
			"http://idp.yimall.co",
			"idp.yimall.co",
			"https://",
			"https://idp.yimall.co?x=1",
			"https://idp.yimall.co/#f",
			"ftp://idp.yimall.co",
		] {
			assert!(
				matches!(
					with_issuer(Some(raw)).issuer(),
					Err(KeyConfigError::IssuerInvalid(_))
				),
				"{raw}"
			);
		}
	}

	// NFR-001: Debug no muestra la clave
	#[test]
	fn debug_never_shows_the_master_key() {
		let raw = STANDARD.encode([5_u8; 32]);
		let rendered = format!("{:?}", config(Some(&raw)));
		assert!(rendered.contains("<redacted>"));
		assert!(!rendered.contains(&raw));
	}
}
