//! Pruebas de la rehidratación (D-36): `ClientMetadata::from_primitives` y
//! `Client::restore` reconstruyen el estado guardado sin reaplicar políticas.

use super::test_support::{
	Env, client_id, native_public_draft, public_client, register_with, rsa_jwks, secret_client,
	secret_hash, strings, token_hash, ts, valid_draft,
};
use super::{
	AlgorithmPolicy, Client, ClientMetadata, ClientMetadataDraft, ClientMetadataPrimitives,
	ClientSnapshot, ClientStatus, RegistrationOrigin, TrustLevel,
};
use crate::client_registry::domain::Actor;
use crate::shared_kernel::DomainError;

/// Borrador con todos los campos opcionales informados. Necesita una
/// política que admita el cifrado `RSA-OAEP` / `A256GCM`.
fn full_draft() -> ClientMetadataDraft {
	ClientMetadataDraft {
		redirect_uris: Some(strings(&[
			"https://panel.ejemplo.co/callback",
			"https://panel.ejemplo.co/otro",
		])),
		grant_types: Some(strings(&["authorization_code", "refresh_token"])),
		response_types: Some(strings(&["code"])),
		token_endpoint_auth_method: Some("private_key_jwt".to_owned()),
		token_endpoint_auth_signing_alg: Some("ES256".to_owned()),
		scope: Some(strings(&["openid", "email"])),
		application_type: Some("web".to_owned()),
		client_name: Some("Panel de flota".to_owned()),
		contacts: Some(strings(&["ops@ejemplo.co", "dev@ejemplo.co"])),
		software_id: Some("panel-flota".to_owned()),
		software_version: Some("1.4.2".to_owned()),
		logo_uri: Some("https://panel.ejemplo.co/logo.png".to_owned()),
		client_uri: Some("https://panel.ejemplo.co".to_owned()),
		policy_uri: Some("https://panel.ejemplo.co/privacidad".to_owned()),
		tos_uri: Some("https://panel.ejemplo.co/terminos".to_owned()),
		jwks: Some(rsa_jwks()),
		jwks_uri: None,
		id_token_signed_response_alg: Some("ES256".to_owned()),
		subject_type: Some("public".to_owned()),
		sector_identifier_uri: Some("https://panel.ejemplo.co/sector.json".to_owned()),
		id_token_encrypted_response_alg: Some("RSA-OAEP".to_owned()),
		id_token_encrypted_response_enc: Some("A256GCM".to_owned()),
		userinfo_signed_response_alg: Some("none".to_owned()),
		userinfo_encrypted_response_alg: Some("RSA-OAEP".to_owned()),
		userinfo_encrypted_response_enc: None,
		request_object_signing_alg: Some("RS256".to_owned()),
		request_object_encryption_alg: Some("RSA-OAEP".to_owned()),
		request_object_encryption_enc: Some("A256GCM".to_owned()),
		request_uris: Some(strings(&["http://panel.ejemplo.co/request.jwt"])),
		post_logout_redirect_uris: Some(strings(&["https://panel.ejemplo.co/adios"])),
	}
}

fn encryption_env() -> Env {
	Env::mvp().with_policy(
		AlgorithmPolicy::default_mvp().with_encryption(["RSA-OAEP"], ["A256GCM", "A128CBC-HS256"]),
	)
}

fn assert_round_trip(metadata: &ClientMetadata) {
	let primitives = metadata.to_primitives();
	let restored = ClientMetadata::from_primitives(primitives.clone()).expect("restaurar");
	assert_eq!(&restored, metadata);
	assert_eq!(restored.to_primitives(), primitives);
}

// D-36: ida y vuelta de los metadatos (crear -> primitivas -> restaurar)
#[test]
fn metadata_round_trips_with_every_optional_field() {
	let metadata = encryption_env()
		.validate(full_draft(), RegistrationOrigin::Token)
		.expect("el borrador completo es válido");
	assert_round_trip(&metadata);
}

#[test]
fn metadata_round_trips_with_defaults_and_with_a_public_native_client() {
	assert_round_trip(secret_client().metadata());
	assert_round_trip(public_client().metadata());
}

#[test]
fn metadata_round_trips_with_a_jwks_uri_instead_of_inline_keys() {
	let draft = ClientMetadataDraft {
		token_endpoint_auth_method: Some("private_key_jwt".to_owned()),
		jwks_uri: Some("https://panel.ejemplo.co/jwks.json".to_owned()),
		..valid_draft()
	};
	let metadata = Env::mvp()
		.validate(draft, RegistrationOrigin::Open)
		.unwrap();
	assert_round_trip(&metadata);
}

#[test]
fn primitives_never_carry_pending_policy_data() {
	let metadata = encryption_env()
		.validate(full_draft(), RegistrationOrigin::Token)
		.unwrap();
	let primitives = metadata.to_primitives();
	assert_eq!(primitives.scope, strings(&["openid", "email"]));
	assert_eq!(
		primitives.grant_types,
		strings(&["authorization_code", "refresh_token"])
	);
	assert_eq!(primitives.token_endpoint_auth_method, "private_key_jwt");
	assert_eq!(
		primitives
			.id_token_encryption
			.as_ref()
			.map(|e| e.enc.as_str()),
		Some("A256GCM")
	);
	assert_eq!(
		primitives.userinfo_signed_response_alg.as_deref(),
		Some("none")
	);
}

// D-36: restaurar no reaplica políticas (catálogo, AlgorithmPolicy, origen,
// reglas por tipo de aplicación): confía en lo guardado
#[test]
fn from_primitives_does_not_reapply_policies() {
	let mut primitives = secret_client().metadata().to_primitives();
	// scope fuera del catálogo del MVP
	primitives.scope = strings(&["openid", "scope-que-ya-no-esta-en-el-catalogo"]);
	// cifrado que la política actual (vacía) rechazaría
	primitives.id_token_encryption = Some(super::metadata_primitives::EncryptionPrimitives {
		alg: "RSA-OAEP".to_owned(),
		enc: "A256GCM".to_owned(),
	});
	// redirect URI que hoy se rechazaría en un cliente web
	primitives.redirect_uris = strings(&["http://127.0.0.1/callback"]);
	// client_credentials en un cliente que hoy no lo permitiría (origen abierto)
	primitives.grant_types = strings(&["authorization_code", "client_credentials"]);
	let restored =
		ClientMetadata::from_primitives(primitives.clone()).expect("restaurar sin políticas");
	assert_eq!(restored.to_primitives(), primitives);
}

#[test]
fn from_primitives_rejects_structurally_invalid_values() {
	let base = secret_client().metadata().to_primitives();
	let cases: Vec<(&str, ClientMetadataPrimitives)> = vec![
		(
			"grant type desconocido",
			ClientMetadataPrimitives {
				grant_types: strings(&["implicit"]),
				..base.clone()
			},
		),
		(
			"algoritmo desconocido",
			ClientMetadataPrimitives {
				id_token_signed_response_alg: "HS256".to_owned(),
				..base.clone()
			},
		),
		(
			"URL malformada",
			ClientMetadataPrimitives {
				logo_uri: Some("no es una url".to_owned()),
				..base.clone()
			},
		),
		(
			"jwks y jwks_uri a la vez",
			ClientMetadataPrimitives {
				jwks: Some(rsa_jwks().as_value().clone()),
				jwks_uri: Some("https://panel.ejemplo.co/jwks.json".to_owned()),
				..base.clone()
			},
		),
		(
			"jwks sin claves",
			ClientMetadataPrimitives {
				jwks: Some(serde_json::json!({"keys": []})),
				..base.clone()
			},
		),
		(
			"redirect URI con fragmento",
			ClientMetadataPrimitives {
				redirect_uris: strings(&["https://panel.ejemplo.co/cb#frag"]),
				..base.clone()
			},
		),
		(
			"scope vacío",
			ClientMetadataPrimitives {
				scope: strings(&[""]),
				..base.clone()
			},
		),
	];
	for (name, primitives) in cases {
		assert!(
			matches!(
				ClientMetadata::from_primitives(primitives),
				Err(DomainError::InvalidArgument { .. })
			),
			"{name}"
		);
	}
}

fn assert_client_round_trip(client: &Client) {
	let snapshot = client.snapshot();
	let mut restored = Client::restore(snapshot.clone()).expect("restaurar");
	assert_eq!(restored.snapshot(), snapshot);
	assert_eq!(restored.id(), client.id());
	assert_eq!(restored.metadata(), client.metadata());
	assert_eq!(restored.status(), client.status());
	assert_eq!(restored.trust_level(), client.trust_level());
	assert_eq!(restored.origin(), client.origin());
	assert_eq!(restored.issued_at(), client.issued_at());
	assert_eq!(restored.secret_hash(), client.secret_hash());
	assert_eq!(
		restored.registration_token_hash(),
		client.registration_token_hash()
	);
	assert!(restored.pull_events().is_empty(), "sin eventos pendientes");
}

// D-36: ida y vuelta del agregado, en cada estado alcanzable
#[test]
fn client_round_trips_in_every_reachable_state() {
	let admin = || Actor::Administrator;
	assert_client_round_trip(&secret_client());
	assert_client_round_trip(&public_client());
	assert_client_round_trip(&register_with(
		native_public_draft(),
		RegistrationOrigin::Token,
	));

	let mut suspended = secret_client();
	suspended.suspend(ts(2000), admin()).unwrap();
	assert_client_round_trip(&suspended);

	let mut revoked = secret_client();
	revoked.revoke(ts(2000), admin()).unwrap();
	assert!(revoked.registration_token_hash().is_none());
	assert_client_round_trip(&revoked);

	let mut promoted = secret_client();
	promoted
		.promote(&super::ScopeCatalog::default_mvp(), ts(2000), admin())
		.unwrap();
	assert_eq!(promoted.trust_level(), TrustLevel::FirstParty);
	assert_client_round_trip(&promoted);

	let mut rotated = secret_client();
	rotated
		.rotate_secret(secret_hash(9), ts(2000), admin())
		.unwrap();
	assert_client_round_trip(&rotated);
}

#[test]
fn restore_drops_pending_events_and_returns_a_working_aggregate() {
	let fresh = secret_client();
	let mut restored = Client::restore(fresh.snapshot()).unwrap();
	assert!(restored.pull_events().is_empty());
	// el agregado rehidratado sigue protegiendo sus invariantes
	restored.authorize_registration(&token_hash(1)).unwrap();
	assert!(restored.authorize_registration(&token_hash(2)).is_err());
	restored.suspend(ts(3000), Actor::Administrator).unwrap();
	assert_eq!(restored.status(), ClientStatus::Suspended);
	assert_eq!(restored.pull_events().len(), 1);
}

#[test]
fn restore_rejects_an_incoherent_secret() {
	let snapshot = secret_client().snapshot();
	let without_secret = ClientSnapshot {
		secret_hash: None,
		..snapshot.clone()
	};
	assert!(Client::restore(without_secret).is_err());
	let public = public_client().snapshot();
	let with_secret = ClientSnapshot {
		secret_hash: Some(secret_hash(1)),
		..public
	};
	assert!(Client::restore(with_secret).is_err());
}

#[test]
fn restore_rejects_a_missing_registration_token_unless_revoked() {
	let active = ClientSnapshot {
		registration_token_hash: None,
		..secret_client().snapshot()
	};
	assert!(Client::restore(active).is_err());
	let revoked_with_token = ClientSnapshot {
		status: ClientStatus::Revoked,
		..secret_client().snapshot()
	};
	assert!(Client::restore(revoked_with_token).is_err());
}

#[test]
fn snapshot_exposes_the_stored_state() {
	let client = secret_client();
	let snapshot = client.snapshot();
	assert_eq!(snapshot.id, client_id());
	assert_eq!(snapshot.origin, RegistrationOrigin::Open);
	assert_eq!(snapshot.issued_at, ts(1000));
}
