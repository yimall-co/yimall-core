//! Constructores de objetos de dominio para la suite de contrato. Solo usa
//! la API pública del crate.

use identity_provider::client_registry::domain::{
	Actor, AlgorithmPolicy, AuditEvent, AuditEventType, AuditSubject, Client, ClientId,
	ClientMetadata, ClientMetadataDraft, ClientSecretHash, InitialAccessToken,
	InitialAccessTokenId, RegistrationData, RegistrationOrigin, ScopeCatalog, TokenHash,
	TrustLevel, ValidationContext,
};
use identity_provider::shared_kernel::Timestamp;

pub const CLIENT_A: &str = "Aa1b2c3d4e5f60718293a4b5c6d7e8f9a0";
pub const CLIENT_B: &str = "aa1b2c3d4e5f60718293a4b5c6d7e8f9a0";
pub const CLIENT_C: &str = "c3d4e5f60718293a4b5c6d7e8f9a0b1c2d";

pub fn ts(secs: i64) -> Timestamp {
	Timestamp::from_epoch_secs(secs)
}

pub fn client_id(raw: &str) -> ClientId {
	ClientId::parse(raw).expect("client_id de prueba válido")
}

pub fn token_hash(seed: u8) -> TokenHash {
	TokenHash::from_bytes(vec![seed; 32]).expect("hash de prueba")
}

pub fn secret_hash(seed: u8) -> ClientSecretHash {
	ClientSecretHash::from_bytes(vec![seed; 32]).expect("hash de prueba")
}

pub fn web_draft() -> ClientMetadataDraft {
	ClientMetadataDraft {
		redirect_uris: Some(vec!["https://panel.ejemplo.co/callback".to_owned()]),
		..ClientMetadataDraft::default()
	}
}

pub fn public_native_draft() -> ClientMetadataDraft {
	ClientMetadataDraft {
		redirect_uris: Some(vec!["co.trucker.app:/callback".to_owned()]),
		application_type: Some("native".to_owned()),
		token_endpoint_auth_method: Some("none".to_owned()),
		..ClientMetadataDraft::default()
	}
}

/// Metadatos con todos los campos opcionales, para el viaje de ida y vuelta.
pub fn rich_draft() -> ClientMetadataDraft {
	let jwks = identity_provider::client_registry::domain::Jwks::parse(
		r#"{"keys":[{"kty":"RSA","n":"sXchDaQebHnPiGvyDOAT4saGEUetSyo9","e":"AQAB"}]}"#,
	)
	.expect("jwks de prueba");
	ClientMetadataDraft {
		redirect_uris: Some(vec![
			"https://panel.ejemplo.co/callback".to_owned(),
			"https://panel.ejemplo.co/otro".to_owned(),
		]),
		grant_types: Some(vec![
			"authorization_code".to_owned(),
			"refresh_token".to_owned(),
		]),
		token_endpoint_auth_method: Some("private_key_jwt".to_owned()),
		token_endpoint_auth_signing_alg: Some("ES256".to_owned()),
		scope: Some(vec!["openid".to_owned(), "email".to_owned()]),
		client_name: Some("Panel de flota".to_owned()),
		contacts: Some(vec!["ops@ejemplo.co".to_owned()]),
		software_id: Some("panel-flota".to_owned()),
		software_version: Some("1.4.2".to_owned()),
		logo_uri: Some("https://panel.ejemplo.co/logo.png".to_owned()),
		client_uri: Some("https://panel.ejemplo.co".to_owned()),
		policy_uri: Some("https://panel.ejemplo.co/privacidad".to_owned()),
		tos_uri: Some("https://panel.ejemplo.co/terminos".to_owned()),
		jwks: Some(jwks),
		id_token_signed_response_alg: Some("ES256".to_owned()),
		id_token_encrypted_response_alg: Some("RSA-OAEP".to_owned()),
		id_token_encrypted_response_enc: Some("A256GCM".to_owned()),
		userinfo_signed_response_alg: Some("none".to_owned()),
		request_object_signing_alg: Some("RS256".to_owned()),
		request_uris: Some(vec!["https://panel.ejemplo.co/request.jwt".to_owned()]),
		post_logout_redirect_uris: Some(vec!["https://panel.ejemplo.co/adios".to_owned()]),
		..ClientMetadataDraft::default()
	}
}

pub fn metadata(draft: ClientMetadataDraft, origin: RegistrationOrigin) -> ClientMetadata {
	let catalog = ScopeCatalog::default_mvp();
	let policy = AlgorithmPolicy::default_mvp().with_encryption(["RSA-OAEP"], ["A256GCM"]);
	ClientMetadata::validate(
		draft,
		&ValidationContext {
			origin,
			scope_catalog: &catalog,
			trust_level: TrustLevel::ThirdParty,
			algorithm_policy: &policy,
		},
	)
	.expect("metadatos de prueba válidos")
}

/// Registra un cliente con `secret_hash(seed)` (si su método usa secreto) y
/// `token_hash(seed)` como registration access token.
pub fn client(id: &str, issued_at: i64, draft: ClientMetadataDraft, seed: u8) -> Client {
	let metadata = metadata(draft, RegistrationOrigin::Open);
	let secret_hash = metadata
		.token_endpoint_auth_method()
		.uses_secret()
		.then(|| self::secret_hash(seed));
	Client::register(RegistrationData {
		client_id: client_id(id),
		metadata,
		origin: RegistrationOrigin::Open,
		secret_hash,
		registration_token_hash: token_hash(seed),
		issued_at: ts(issued_at),
	})
	.expect("cliente de prueba")
}

pub fn simple_client(id: &str, issued_at: i64) -> Client {
	client(id, issued_at, web_draft(), 1)
}

pub fn token_id(raw: &str) -> InitialAccessTokenId {
	InitialAccessTokenId::parse(raw).expect("id de prueba válido")
}

pub fn token(id: &str, hash_seed: u8, issued_at: i64) -> InitialAccessToken {
	InitialAccessToken::issue(token_id(id), token_hash(hash_seed), ts(issued_at))
}

pub fn audit_event(
	event_type: AuditEventType,
	at: i64,
	actor: Actor,
	subject: AuditSubject,
) -> AuditEvent {
	AuditEvent::new(event_type, ts(at), actor, subject)
}
