//! Utilidades compartidas por las pruebas del dominio (solo `cfg(test)`).

use super::{
	AlgorithmPolicy, Client, ClientId, ClientMetadata, ClientMetadataDraft, ClientSecretHash, Jwks,
	RegistrationData, RegistrationOrigin, Scope, ScopeCatalog, ScopeSet, TokenHash, TrustLevel,
	ValidationContext,
};
use crate::shared_kernel::{DomainError, Timestamp};

pub(crate) const CLIENT_ID: &str = "c8f1a2b7d4e9f03a6c5b1d8e2f7a9c4b0d";

pub(crate) fn client_id() -> ClientId {
	ClientId::parse(CLIENT_ID).unwrap()
}

pub(crate) fn strings(items: &[&str]) -> Vec<String> {
	items.iter().map(|item| (*item).to_owned()).collect()
}

pub(crate) fn rsa_jwks() -> Jwks {
	Jwks::parse(r#"{"keys":[{"kty":"RSA","n":"sXchDaQebHnPiGvyDOAT4saGEUetSyo9","e":"AQAB"}]}"#)
		.unwrap()
}

/// Metadatos mínimos válidos de un cliente `web` con método por defecto.
pub(crate) fn valid_draft() -> ClientMetadataDraft {
	ClientMetadataDraft {
		redirect_uris: Some(strings(&["https://panel.ejemplo.co/callback"])),
		..ClientMetadataDraft::default()
	}
}

/// Metadatos válidos de una app móvil pública (`native`, método `none`).
pub(crate) fn native_public_draft() -> ClientMetadataDraft {
	ClientMetadataDraft {
		redirect_uris: Some(strings(&["co.trucker.app:/callback"])),
		application_type: Some("native".to_owned()),
		token_endpoint_auth_method: Some("none".to_owned()),
		..ClientMetadataDraft::default()
	}
}

/// Catálogo con un scope `X` que no es base (marcador de BR-021).
pub(crate) fn catalog_with_x() -> ScopeCatalog {
	let parse = |raw: &str| ScopeSet::new(raw.split(' ').map(|s| Scope::parse(s).unwrap()));
	ScopeCatalog::new(
		parse("openid profile email X"),
		parse("openid profile email"),
	)
	.unwrap()
}

/// Dependencias de validación con las que se arma un `ValidationContext`.
pub(crate) struct Env {
	pub catalog: ScopeCatalog,
	pub policy: AlgorithmPolicy,
}

impl Env {
	pub fn mvp() -> Self {
		Self {
			catalog: ScopeCatalog::default_mvp(),
			policy: AlgorithmPolicy::default_mvp(),
		}
	}

	pub fn with_catalog(mut self, catalog: ScopeCatalog) -> Self {
		self.catalog = catalog;
		self
	}

	pub fn with_policy(mut self, policy: AlgorithmPolicy) -> Self {
		self.policy = policy;
		self
	}

	pub fn context(
		&self,
		origin: RegistrationOrigin,
		trust_level: TrustLevel,
	) -> ValidationContext<'_> {
		ValidationContext {
			origin,
			scope_catalog: &self.catalog,
			trust_level,
			algorithm_policy: &self.policy,
		}
	}

	pub fn validate(
		&self,
		draft: ClientMetadataDraft,
		origin: RegistrationOrigin,
	) -> Result<ClientMetadata, DomainError> {
		ClientMetadata::validate(draft, &self.context(origin, TrustLevel::ThirdParty))
	}
}

/// Valida con la configuración del MVP, origen abierto y nivel tercero.
pub(crate) fn validate(draft: ClientMetadataDraft) -> Result<ClientMetadata, DomainError> {
	Env::mvp().validate(draft, RegistrationOrigin::Open)
}

pub(crate) fn token_hash(seed: u8) -> TokenHash {
	TokenHash::from_bytes(vec![seed; 32]).unwrap()
}

pub(crate) fn secret_hash(seed: u8) -> ClientSecretHash {
	ClientSecretHash::from_bytes(vec![seed; 32]).unwrap()
}

pub(crate) fn ts(secs: i64) -> Timestamp {
	Timestamp::from_epoch_secs(secs)
}

/// Registra un cliente con token de registro `token_hash(1)` y, si el método
/// usa secreto, `secret_hash(1)`; emitido en `ts(1000)`.
pub(crate) fn register_with(draft: ClientMetadataDraft, origin: RegistrationOrigin) -> Client {
	let metadata = Env::mvp().validate(draft, origin).unwrap();
	let secret_hash = metadata
		.token_endpoint_auth_method()
		.uses_secret()
		.then(|| self::secret_hash(1));
	Client::register(RegistrationData {
		client_id: client_id(),
		metadata,
		origin,
		secret_hash,
		registration_token_hash: token_hash(1),
		issued_at: ts(1000),
	})
	.unwrap()
}

/// Cliente confidencial (`client_secret_basic`) de registro abierto.
pub(crate) fn secret_client() -> Client {
	register_with(valid_draft(), RegistrationOrigin::Open)
}

/// App móvil pública (método `none`) de registro abierto.
pub(crate) fn public_client() -> Client {
	register_with(native_public_draft(), RegistrationOrigin::Open)
}
