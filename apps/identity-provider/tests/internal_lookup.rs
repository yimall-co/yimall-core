//! US-020: consulta síncrona de clientes desde otros contextos
//! (`authorization`, `consent-and-grants`): FR-085, FR-086, BR-007, BR-019,
//! NFR-002, D-18. No exige autenticación de administrador.

mod common;

use common::*;
use identity_provider::client_registry::application::{
	SecretVerification, VerifyClientSecretCommand,
};
use identity_provider::client_registry::domain::{ClientStatus, RegistrationOrigin, TrustLevel};

/// Cliente propio, activo, con método `client_secret_basic`. Devuelve
/// `(client_id, rat, secret)`.
async fn first_party_client(fx: &Fixture) -> (String, String, String) {
	let json = ok_json(fx.register_open(&web_body()).await);
	let id = json["client_id"].as_str().unwrap().to_owned();
	fx.promote(&id).await;
	(
		id,
		json["registration_access_token"]
			.as_str()
			.unwrap()
			.to_owned(),
		json["client_secret"].as_str().unwrap().to_owned(),
	)
}

async fn lookup_status(fx: &Fixture, id: &str) -> ClientStatus {
	fx.admin.lookup_client.handle(id).await.unwrap().status
}

// FR-085: la consulta devuelve metadatos, estado y nivel de confianza, sin el
// secreto
#[tokio::test]
async fn fr085_lookup_returns_metadata_status_and_trust_level_without_the_secret() {
	let fx = Fixture::new();
	let (id, _, secret) = first_party_client(&fx).await;
	let found = fx.admin.lookup_client.handle(&id).await.unwrap();
	assert_eq!(found.client_id.as_str(), id);
	assert_eq!(found.status, ClientStatus::Active);
	assert_eq!(found.trust_level, TrustLevel::FirstParty);
	assert_eq!(found.origin, RegistrationOrigin::Open);
	assert_eq!(
		found.metadata.client_name.as_deref(),
		Some("Panel de flota")
	);
	assert_eq!(
		found.metadata.token_endpoint_auth_method,
		"client_secret_basic"
	);

	let rendered = format!("{found:?}");
	assert!(!rendered.contains(&secret), "{rendered}");
	assert!(!rendered.contains("client_secret\""), "{rendered}");
}

// FR-085: la consulta refleja el estado actual (suspendido)
#[tokio::test]
async fn fr085_lookup_reflects_a_suspension() {
	let fx = Fixture::new();
	let (id, ..) = first_party_client(&fx).await;
	fx.suspend(&id).await;
	assert_eq!(lookup_status(&fx, &id).await, ClientStatus::Suspended);
	fx.reactivate(&id).await;
	assert_eq!(lookup_status(&fx, &id).await, ClientStatus::Active);
}

// FR-085, BR-019: un cliente revocado figura como revocado desde el instante de
// la revocación; la respuesta anterior (activo) no se reutiliza
#[tokio::test]
async fn fr085_br019_a_revoked_client_shows_as_revoked_from_the_moment_of_revocation() {
	let fx = Fixture::new();
	let (id, ..) = first_party_client(&fx).await;
	fx.advance(1);
	assert_eq!(lookup_status(&fx, &id).await, ClientStatus::Active);
	fx.advance(5);
	fx.revoke(&id).await;
	fx.advance(1);
	assert_eq!(lookup_status(&fx, &id).await, ClientStatus::Revoked);
}

// FR-085, BR-019: un cliente que se eliminó a sí mismo figura como revocado
#[tokio::test]
async fn fr085_br019_a_self_deleted_client_shows_as_revoked() {
	let fx = Fixture::new();
	let (id, rat, _) = first_party_client(&fx).await;
	fx.remove(&id, Some(&rat)).await.unwrap();
	assert_eq!(lookup_status(&fx, &id).await, ClientStatus::Revoked);
}

// FR-085: un nivel de confianza cambiado por el administrador se ve de inmediato
#[tokio::test]
async fn fr085_lookup_reflects_a_trust_level_change_immediately() {
	let fx = Fixture::new();
	let (id, ..) = first_party_client(&fx).await;
	fx.demote(&id).await;
	assert_eq!(
		fx.admin
			.lookup_client
			.handle(&id)
			.await
			.unwrap()
			.trust_level,
		TrustLevel::ThirdParty
	);
}

// FR-085, D-11: un client_id inexistente o mal formado es "no encontrado"
#[tokio::test]
async fn fr085_d11_an_unknown_client_is_not_found() {
	let fx = Fixture::new();
	for id in [OTHER_CLIENT_ID, "corto", ""] {
		assert_not_found(fx.admin.lookup_client.handle(id).await);
	}
}

// FR-086: la verificación indica si el secreto coincide con el vigente
#[tokio::test]
async fn fr086_verification_tells_whether_the_secret_matches_the_current_one() {
	let fx = Fixture::new();
	let (id, _, secret) = first_party_client(&fx).await;
	assert_eq!(
		fx.verify(&id, &secret).await.unwrap(),
		SecretVerification::Matches
	);
	assert_eq!(
		fx.verify(&id, "sec-otro").await.unwrap(),
		SecretVerification::DoesNotMatch
	);
	assert_eq!(
		fx.verify(&id, "").await.unwrap(),
		SecretVerification::DoesNotMatch
	);
	// Un prefijo o una variación del secreto vigente tampoco coincide.
	assert_eq!(
		fx.verify(&id, &secret[..secret.len() - 1]).await.unwrap(),
		SecretVerification::DoesNotMatch
	);
}

// FR-086, BR-007: tras una rotación el secreto anterior deja de coincidir
#[tokio::test]
async fn fr086_br007_after_a_rotation_the_old_secret_no_longer_matches() {
	let fx = Fixture::new();
	let (id, _, old) = first_party_client(&fx).await;
	let new = fx.rotate(&id).await;
	assert_eq!(
		fx.verify(&id, &old).await.unwrap(),
		SecretVerification::DoesNotMatch
	);
	assert_eq!(
		fx.verify(&id, &new).await.unwrap(),
		SecretVerification::Matches
	);
}

// FR-086, FR-004: un cliente sin secreto nunca coincide
#[tokio::test]
async fn fr086_a_client_without_a_secret_never_matches() {
	let fx = Fixture::new();
	let native = ok_json(fx.register_open(&native_body()).await);
	let id = native["client_id"].as_str().unwrap();
	assert_eq!(
		fx.verify(id, "cualquiera").await.unwrap(),
		SecretVerification::DoesNotMatch
	);
	assert_eq!(
		fx.verify(id, "").await.unwrap(),
		SecretVerification::DoesNotMatch
	);
}

// FR-086, D-11: un client_id inexistente o mal formado es "no encontrado"
#[tokio::test]
async fn fr086_d11_verifying_an_unknown_client_is_not_found() {
	let fx = Fixture::new();
	for id in [OTHER_CLIENT_ID, "corto", ""] {
		assert_not_found(fx.verify(id, "secreto").await);
	}
}

// FR-086, BR-019, D-18: el registro no decide el acceso. Un cliente suspendido
// conserva su secreto vigente (el estado lo reporta la consulta y decide
// `authorization`); uno revocado ya no tiene credencial vigente y nunca coincide
#[tokio::test]
async fn fr086_br019_d18_suspended_keeps_its_secret_but_revoked_never_matches() {
	let fx = Fixture::new();
	let (suspended, _, secret_s) = first_party_client(&fx).await;
	let (revoked, _, secret_r) = first_party_client(&fx).await;
	fx.suspend(&suspended).await;
	fx.revoke(&revoked).await;
	assert_eq!(
		fx.verify(&suspended, &secret_s).await.unwrap(),
		SecretVerification::Matches
	);
	assert_eq!(
		lookup_status(&fx, &suspended).await,
		ClientStatus::Suspended
	);
	assert_eq!(
		fx.verify(&revoked, &secret_r).await.unwrap(),
		SecretVerification::DoesNotMatch
	);
	assert_eq!(lookup_status(&fx, &revoked).await, ClientStatus::Revoked);
}

// FR-085, FR-086: la API interna no requiere administrador y no deja efectos
#[tokio::test]
async fn fr085_fr086_internal_queries_need_no_admin_and_leave_no_effects() {
	let fx = Fixture::new();
	let (id, _, secret) = first_party_client(&fx).await;
	let (calls, audit, published) = (
		fx.auth.calls(),
		fx.audit().await.len(),
		fx.publisher.published().len(),
	);
	let _ = fx.admin.lookup_client.handle(&id).await.unwrap();
	let _ = fx.verify(&id, &secret).await.unwrap();
	let _ = fx.verify(&id, "otro").await;
	assert_eq!(
		fx.auth.calls(),
		calls,
		"no consulta a identity-and-accounts"
	);
	assert_eq!(fx.audit().await.len(), audit);
	assert_eq!(fx.publisher.published().len(), published);
}

// FR-085, BR-019: siempre lee el estado vigente; cada consulta va al almacén
// (sin cachés)
#[tokio::test]
async fn br019_every_lookup_reads_the_store() {
	let fx = Fixture::new();
	let (id, ..) = first_party_client(&fx).await;
	let reads = fx.queries.calls();
	for _ in 0..3 {
		let _ = fx.admin.lookup_client.handle(&id).await.unwrap();
	}
	assert_eq!(fx.queries.calls(), reads + 3);
}

// NFR-003: el secreto presentado no aparece en el `Debug` del comando ni del resultado
#[test]
fn nfr003_the_presented_secret_is_redacted_in_debug_output() {
	let command = VerifyClientSecretCommand {
		client_id: FIXED_CLIENT_ID,
		secret: "secreto-presentado-unico",
	};
	assert!(!format!("{command:?}").contains("secreto-presentado-unico"));
	assert!(format!("{command:?}").contains(FIXED_CLIENT_ID));
}
