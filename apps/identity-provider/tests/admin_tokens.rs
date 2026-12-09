//! US-015: el administrador emite y revoca initial access tokens
//! (FR-070, FR-071, FR-072, FR-090, BR-004, NFR-009), con los handlers
//! reales de administración y adaptadores en memoria.

mod common;

use common::*;
use identity_provider::client_registry::application::RevokeInitialAccessTokenCommand;
use identity_provider::client_registry::application::ports::SecretHasher;
use identity_provider::shared_kernel::DomainError;

const TOKEN: &str = "iat-7Q2x";
const DAY: i64 = 86_400;

async fn revoke_with(
	fx: &Fixture,
	authorization_header: Option<&str>,
	token_id: &str,
) -> Result<(), DomainError> {
	fx.admin
		.revoke_initial_token
		.handle(RevokeInitialAccessTokenCommand {
			authorization_header,
			token_id,
		})
		.await
}

// ---- Emisión -------------------------------------------------------------

// FR-071, FR-072, BR-004: el token expira 24 h después de emitirse y la
// respuesta lleva su valor y su expiración
#[tokio::test]
async fn fr071_fr072_br004_an_issued_token_carries_its_value_and_expires_in_24_hours() {
	let fx = Fixture::new();
	let issued = fx
		.admin
		.issue_initial_token
		.handle(Some(ADMIN_AUTH))
		.await
		.expect("el administrador emite el token");
	assert!(!issued.value().expose().is_empty());
	assert_eq!(issued.expires_at(), ts(T0 + DAY));

	let stored = fx.token(issued.value().expose()).await;
	assert_eq!(stored.id(), issued.id());
	assert_eq!(stored.issued_at(), ts(T0));
	assert_eq!(stored.expires_at(), ts(T0 + DAY));
	assert!(stored.used_at().is_none() && stored.revoked_at().is_none());
}

// FR-071: cada emisión produce un id y un valor distintos
#[tokio::test]
async fn fr071_every_issue_yields_a_distinct_id_and_value() {
	let fx = Fixture::with_real_generator();
	let first = fx
		.admin
		.issue_initial_token
		.handle(Some(ADMIN_AUTH))
		.await
		.unwrap();
	let second = fx
		.admin
		.issue_initial_token
		.handle(Some(ADMIN_AUTH))
		.await
		.unwrap();
	assert_ne!(first.id(), second.id());
	assert_ne!(first.value().expose(), second.value().expose());
}

// FR-071, BR-004: el valor emitido sirve para registrar un cliente con
// client_credentials, una sola vez
#[tokio::test]
async fn fr071_br004_the_issued_value_registers_a_machine_client_exactly_once() {
	let fx = Fixture::new();
	let issued = fx
		.admin
		.issue_initial_token
		.handle(Some(ADMIN_AUTH))
		.await
		.unwrap();
	let value = issued.value().expose().to_owned();
	let json = ok_json(fx.register_with_token(&value, &m2m_body()).await);
	assert_eq!(json["grant_types"][0], "client_credentials");
	assert!(fx.token(&value).await.used_at().is_some());
	assert_unauthenticated(fx.register_with_token(&value, &m2m_body()).await);
}

// NFR-009: el almacenamiento guarda solo el hash del token y el valor en
// claro no aparece en el almacenamiento, la auditoría ni el `Debug`
#[tokio::test]
async fn nfr009_the_initial_access_token_is_stored_only_as_a_hash() {
	let fx = Fixture::new();
	fx.generator.force_initial_token_values(&[TOKEN]);
	let issued = fx
		.admin
		.issue_initial_token
		.handle(Some(ADMIN_AUTH))
		.await
		.unwrap();
	assert_eq!(issued.value().expose(), TOKEN);

	let stored = fx.token(TOKEN).await;
	assert_eq!(
		stored.token_hash().as_bytes(),
		fx.hasher.hash_token(TOKEN).unwrap().as_bytes()
	);
	assert_ne!(stored.token_hash().as_bytes(), TOKEN.as_bytes());
	let observable = format!(
		"{stored:?} {issued:?} {:?} {:?}",
		fx.audit().await,
		fx.publisher.published()
	);
	assert!(
		!observable.contains(TOKEN),
		"se filtró el valor: {observable}"
	);
}

// FR-070: una solicitud sin autenticar como administrador no emite nada y
// ni siquiera abre una transacción
#[tokio::test]
async fn fr070_an_unauthenticated_issue_runs_nothing() {
	let fx = Fixture::new();
	for (header, forbidden) in [
		(None, false),
		(Some("Bearer otro-token"), false),
		(Some(USER_AUTH), true),
	] {
		let result = fx.admin.issue_initial_token.handle(header).await;
		if forbidden {
			assert_forbidden(result);
		} else {
			assert_unauthenticated(result);
		}
	}
	assert!(fx.auth.calls() >= 3, "la ACL se consulta en cada solicitud");
	assert_eq!(fx.begins(), 0, "no se abrió ninguna transacción");
	assert!(fx.audit().await.is_empty());
	assert!(fx.publisher.published().is_empty());
}

// FR-088, SPEC sección 13: si falla el almacenamiento no se emite el token,
// ni auditoría ni evento
#[tokio::test]
async fn fr088_a_storage_failure_while_issuing_leaves_no_token_audit_or_event() {
	let fx = Fixture::new();
	fx.generator.force_initial_token_values(&["iat-fallido"]);
	fx.store.fail_next_commit();
	assert_unavailable(fx.admin.issue_initial_token.handle(Some(ADMIN_AUTH)).await);
	assert_unauthenticated(fx.register_with_token("iat-fallido", &m2m_body()).await);
	assert!(fx.audit().await.is_empty());
	assert!(fx.publisher.published().is_empty());
}

// ---- Revocación ----------------------------------------------------------

// FR-090, BR-004, FR-010: un token revocado sin usar deja de servir
#[tokio::test]
async fn fr090_br004_a_revoked_token_no_longer_registers_clients() {
	let fx = Fixture::new();
	let id = fx.issue_token(TOKEN).await;
	fx.advance(7_200);
	revoke_with(&fx, Some(ADMIN_AUTH), id.as_str())
		.await
		.expect("el administrador revoca");
	assert_eq!(fx.token(TOKEN).await.revoked_at(), Some(ts(T0 + 7_200)));

	fx.advance(3_600);
	assert_unauthenticated(fx.register_with_token(TOKEN, &m2m_body()).await);
	assert_eq!(fx.client_count().await, 0);
}

// FR-090, D-14: usado, expirado o ya revocado es conflicto; el estado no cambia
#[tokio::test]
async fn fr090_d14_a_used_expired_or_revoked_token_cannot_be_revoked() {
	let fx = Fixture::new();

	let used = fx.issue_token("iat-usado").await;
	ok_json(fx.register_with_token("iat-usado", &m2m_body()).await);
	assert_conflict(revoke_with(&fx, Some(ADMIN_AUTH), used.as_str()).await);
	assert!(fx.token("iat-usado").await.revoked_at().is_none());

	let revoked = fx.issue_token("iat-revocado").await;
	revoke_with(&fx, Some(ADMIN_AUTH), revoked.as_str())
		.await
		.unwrap();
	assert_conflict(revoke_with(&fx, Some(ADMIN_AUTH), revoked.as_str()).await);

	let expired = fx.issue_token("iat-expirado").await;
	fx.advance(DAY);
	assert_conflict(revoke_with(&fx, Some(ADMIN_AUTH), expired.as_str()).await);
	assert!(fx.token("iat-expirado").await.revoked_at().is_none());
}

// FR-090, D-11: un token inexistente o un id mal formado es "no encontrado"
#[tokio::test]
async fn fr090_d11_an_unknown_or_malformed_token_id_is_not_found() {
	let fx = Fixture::new();
	assert_not_found(revoke_with(&fx, Some(ADMIN_AUTH), "iat-inexistente").await);
	assert_not_found(revoke_with(&fx, Some(ADMIN_AUTH), "no válido!").await);
	assert_not_found(revoke_with(&fx, Some(ADMIN_AUTH), "").await);
	assert!(fx.audit().await.is_empty());
}

// FR-070, FR-090: sin credenciales de administrador no se revoca y el token
// sigue siendo válido para un registro
#[tokio::test]
async fn fr070_fr090_an_unauthenticated_revoke_runs_nothing() {
	let fx = Fixture::new();
	let id = fx.issue_token(TOKEN).await;
	let begins_before = fx.begins();
	let audit_before = fx.audit().await.len();

	assert_unauthenticated(revoke_with(&fx, None, id.as_str()).await);
	assert_forbidden(revoke_with(&fx, Some(USER_AUTH), id.as_str()).await);

	assert_eq!(
		fx.begins(),
		begins_before,
		"no se abrió ninguna transacción"
	);
	assert_eq!(fx.audit().await.len(), audit_before);
	assert!(fx.token(TOKEN).await.revoked_at().is_none());
	ok_json(fx.register_with_token(TOKEN, &m2m_body()).await);
}

// FR-088, SPEC sección 13: si falla el almacenamiento al revocar, el token
// sigue vigente y no hay auditoría ni evento de revocación
#[tokio::test]
async fn fr088_a_storage_failure_while_revoking_leaves_the_token_valid() {
	let fx = Fixture::new();
	let id = fx.issue_token(TOKEN).await;
	fx.store.fail_next_commit();
	assert_unavailable(revoke_with(&fx, Some(ADMIN_AUTH), id.as_str()).await);
	assert!(fx.token(TOKEN).await.revoked_at().is_none());
	assert_eq!(fx.audit_types().await, ["initial_access_token_issued"]);
	assert_eq!(fx.publisher.published().len(), 1);
	ok_json(fx.register_with_token(TOKEN, &m2m_body()).await);
}

// FR-088, FR-089: la emisión y la revocación se auditan y se publican
#[tokio::test]
async fn fr088_fr089_issuing_and_revoking_are_audited_and_published() {
	let fx = Fixture::new();
	let id = fx.issue_token(TOKEN).await;
	fx.advance(60);
	revoke_with(&fx, Some(ADMIN_AUTH), id.as_str())
		.await
		.unwrap();

	let audit = fx.audit().await;
	assert_eq!(audit.len(), 2);
	assert_eq!(audit[0].event_type, "initial_access_token_issued");
	assert_eq!(audit[0].occurred_at, ts(T0));
	assert_eq!(audit[1].event_type, "initial_access_token_revoked");
	assert_eq!(audit[1].occurred_at, ts(T0 + 60));
	for event in &audit {
		assert_eq!(event.actor_kind, "administrator");
		assert_eq!(event.subject_kind, "initial_access_token");
		assert_eq!(event.subject_id, id.as_str());
	}
	assert_eq!(fx.publisher.published().len(), 2);
}
