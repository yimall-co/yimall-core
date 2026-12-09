//! US-021: auditoría del ciclo de vida (FR-087, FR-088, FR-089, NFR-003,
//! NFR-005, D-13), con los casos de uso reales de registro, gestión RFC 7592
//! y administración.

mod common;

use common::*;
use identity_provider::client_registry::application::queries::AuditEventView;
use identity_provider::client_registry::application::{
	RevokeInitialAccessTokenCommand, VerifyClientSecretCommand,
};
use serde_json::json;

const TOKEN: &str = "iat-auditoria";

/// Qué se espera de un evento de auditoría.
struct Expect<'a> {
	event_type: &'a str,
	at: i64,
	actor_kind: &'a str,
	actor_client_id: Option<&'a str>,
	subject_kind: &'a str,
	subject_id: &'a str,
}

#[track_caller]
fn assert_event(event: &AuditEventView, expected: &Expect<'_>) {
	assert_eq!(event.event_type, expected.event_type);
	assert_eq!(
		event.occurred_at,
		ts(expected.at),
		"{}",
		expected.event_type
	);
	assert_eq!(
		event.actor_kind, expected.actor_kind,
		"{}",
		expected.event_type
	);
	assert_eq!(
		event.actor_client_id.as_deref(),
		expected.actor_client_id,
		"{}",
		expected.event_type
	);
	assert_eq!(
		event.subject_kind, expected.subject_kind,
		"{}",
		expected.event_type
	);
	assert_eq!(
		event.subject_id, expected.subject_id,
		"{}",
		expected.event_type
	);
}

async fn assert_last_event(fx: &Fixture, before: usize, expected: &Expect<'_>) {
	let audit = fx.audit().await;
	assert_eq!(
		audit.len(),
		before + 1,
		"{}: un evento por operación",
		expected.event_type
	);
	assert_event(&audit[before], expected);
}

fn token_expect<'a>(event_type: &'a str, at: i64, actor: &'a str, id: &'a str) -> Expect<'a> {
	Expect {
		event_type,
		at,
		actor_kind: actor,
		actor_client_id: None,
		subject_kind: "initial_access_token",
		subject_id: id,
	}
}

fn client_expect<'a>(event_type: &'a str, at: i64, id: &'a str, actor: &'a str) -> Expect<'a> {
	Expect {
		event_type,
		at,
		actor_kind: actor,
		actor_client_id: (actor == "client").then_some(id),
		subject_kind: "client",
		subject_id: id,
	}
}

// FR-087, FR-089: cada operación del ciclo de vida de un cliente genera su
// evento con tipo, instante, actor y client_id
#[tokio::test]
async fn fr087_fr089_every_client_lifecycle_operation_is_audited() {
	let fx = Fixture::new();
	let (id, mut rat) = fx.registered_client(&web_body()).await;
	assert_last_event(
		&fx,
		0,
		&client_expect("client_registered", T0, &id, "integrator"),
	)
	.await;

	let mut elapsed = 0;
	let mut next = async |fx: &Fixture| {
		elapsed += 10;
		fx.advance(10);
		(fx.audit().await.len(), T0 + elapsed)
	};

	// Actualización por el propio cliente
	let (before, at) = next(&fx).await;
	let body = merge(
		web_body(),
		json!({ "client_id": id, "client_name": "Otro nombre" }),
	);
	let updated = ok_json(fx.put(&id, Some(&rat), &body).await);
	rat = updated["registration_access_token"]
		.as_str()
		.unwrap()
		.to_owned();
	assert_last_event(
		&fx,
		before,
		&client_expect("client_metadata_updated", at, &id, "client"),
	)
	.await;

	// Administración
	let operations = [
		"client_suspended",
		"client_reactivated",
		"client_promoted",
		"client_demoted",
		"client_secret_rotated",
	];
	for event_type in operations {
		let (before, at) = next(&fx).await;
		match event_type {
			"client_suspended" => fx.suspend(&id).await,
			"client_reactivated" => fx.reactivate(&id).await,
			"client_promoted" => fx.promote(&id).await,
			"client_demoted" => fx.demote(&id).await,
			_ => {
				fx.rotate(&id).await;
			}
		}
		assert_last_event(
			&fx,
			before,
			&client_expect(event_type, at, &id, "administrator"),
		)
		.await;
	}
	let (before, at) = next(&fx).await;
	fx.revoke(&id).await;
	assert_last_event(
		&fx,
		before,
		&client_expect("client_revoked", at, &id, "administrator"),
	)
	.await;
	assert_unauthenticated(fx.read(&id, Some(&rat)).await);

	// Eliminación por el propio cliente (otro cliente)
	let (other, other_rat) = fx.registered_client(&web_body()).await;
	let (before, at) = next(&fx).await;
	fx.remove(&other, Some(&other_rat)).await.unwrap();
	assert_last_event(
		&fx,
		before,
		&client_expect("client_deleted", at, &other, "client"),
	)
	.await;
}

// FR-088, FR-089: cada hecho de un initial access token se audita con el id del
// token como sujeto
#[tokio::test]
async fn fr088_fr089_every_initial_access_token_fact_is_audited() {
	let fx = Fixture::new();

	// Emisión
	let id = fx.issue_token(TOKEN).await;
	assert_last_event(
		&fx,
		0,
		&token_expect(
			"initial_access_token_issued",
			T0,
			"administrator",
			id.as_str(),
		),
	)
	.await;

	// Uso en un registro correcto: cliente creado y token usado
	fx.advance(10);
	ok_json(fx.register_with_token(TOKEN, &m2m_body()).await);
	let audit = fx.audit().await;
	assert_eq!(audit.len(), 3);
	assert_eq!(audit[1].event_type, "client_registered");
	assert_event(
		&audit[2],
		&token_expect(
			"initial_access_token_used",
			T0 + 10,
			"integrator",
			id.as_str(),
		),
	);

	// Uso en un registro que falla la validación: el token también se audita
	let failing = fx.issue_token("iat-fallido").await;
	fx.advance(10);
	assert_invalid_redirect_uri(
		fx.register_with_token("iat-fallido", &json!({ "redirect_uris": [] }))
			.await,
	);
	let audit = fx.audit().await;
	assert_event(
		audit.last().unwrap(),
		&token_expect(
			"initial_access_token_used",
			T0 + 20,
			"integrator",
			failing.as_str(),
		),
	);

	// Revocación de un token sin usar
	let revocable = fx.issue_token("iat-revocable").await;
	fx.advance(10);
	let before = fx.audit().await.len();
	fx.revoke_token("iat-revocable").await;
	assert_last_event(
		&fx,
		before,
		&token_expect(
			"initial_access_token_revoked",
			T0 + 30,
			"administrator",
			revocable.as_str(),
		),
	)
	.await;
}

// FR-087, SPEC sección 13: si falla el almacenamiento de un registro, una
// actualización o una eliminación no se guarda ni se publica ningún evento
#[tokio::test]
async fn fr087_a_storage_failure_emits_no_audit_event_nor_published_event() {
	let fx = Fixture::new();
	fx.store.fail_next_commit();
	assert_unavailable(fx.register_open(&web_body()).await);
	assert!(fx.audit().await.is_empty() && fx.publisher.published().is_empty());
	assert_eq!(fx.client_count().await, 0);

	let (id, rat) = fx.registered_client(&web_body()).await;
	let (audit, published) = (fx.audit().await.len(), fx.publisher.published().len());
	let body = merge(
		web_body(),
		json!({ "client_id": id, "client_name": "Nuevo" }),
	);
	fx.store.fail_next_commit();
	assert_unavailable(fx.put(&id, Some(&rat), &body).await);
	fx.store.fail_next_commit();
	assert_unavailable(fx.remove(&id, Some(&rat)).await);
	assert_eq!(fx.audit().await.len(), audit);
	assert_eq!(fx.publisher.published().len(), published);
	assert!(
		fx.read(&id, Some(&rat)).await.is_ok(),
		"el token sigue vigente"
	);
}

// FR-087, D-13: las operaciones rechazadas no dejan evento de auditoría
#[tokio::test]
async fn d13_rejected_admin_operations_leave_no_audit_event() {
	let fx = Fixture::new();
	let (id, _) = fx.registered_client(&web_body()).await;
	let before = fx.audit().await.len();

	assert_unauthenticated(
		fx.admin
			.suspend_client
			.handle(AdminUseCases::command(None, &id))
			.await,
	);
	assert_forbidden(
		fx.admin
			.promote_client
			.handle(AdminUseCases::command(Some(USER_AUTH), &id))
			.await,
	);
	assert_not_found(
		fx.admin
			.revoke_client
			.handle(AdminUseCases::command(Some(ADMIN_AUTH), OTHER_CLIENT_ID))
			.await,
	);
	assert_conflict(
		fx.admin
			.reactivate_client
			.handle(AdminUseCases::command(Some(ADMIN_AUTH), &id))
			.await,
	);
	assert_conflict(
		fx.admin
			.demote_client
			.handle(AdminUseCases::command(Some(ADMIN_AUTH), &id))
			.await,
	);
	assert_unauthenticated(fx.admin.issue_initial_token.handle(None).await);
	assert_not_found(
		fx.admin
			.revoke_initial_token
			.handle(RevokeInitialAccessTokenCommand {
				authorization_header: Some(ADMIN_AUTH),
				token_id: "iat-no-existe",
			})
			.await,
	);

	assert_eq!(fx.audit().await.len(), before);
	assert_eq!(fx.publisher.published().len(), before);
}

// FR-087, FR-088: los eventos publicados tras confirmar coinciden, en orden,
// con los de auditoría
#[tokio::test]
async fn fr087_fr088_published_events_match_the_audit_trail() {
	let fx = Fixture::new();
	fx.issue_token(TOKEN).await;
	let json = ok_json(fx.register_with_token(TOKEN, &m2m_body()).await);
	let id = json["client_id"].as_str().unwrap().to_owned();
	fx.advance(5);
	fx.suspend(&id).await;
	fx.reactivate(&id).await;
	fx.advance(5);
	fx.promote(&id).await;
	fx.rotate(&id).await;
	fx.revoke(&id).await;

	let published: Vec<AuditEventView> = fx
		.publisher
		.published()
		.iter()
		.map(|event| AuditEventView::from(&event.audit_event()))
		.collect();
	assert_eq!(published, fx.audit().await);
	assert_eq!(published.len(), 8);
}

// NFR-005: la auditoría solo crece; ni los fallos ni las operaciones
// posteriores borran o alteran eventos ya guardados
#[tokio::test]
async fn nfr005_the_audit_trail_is_append_only_and_never_loses_events() {
	let fx = Fixture::new();
	let (id, rat) = fx.registered_client(&web_body()).await;
	let mut previous = fx.audit().await;
	let check = async |fx: &Fixture, previous: &mut Vec<AuditEventView>| {
		let now = fx.audit().await;
		assert!(now.len() >= previous.len());
		assert_eq!(
			&now[..previous.len()],
			&previous[..],
			"se alteró un evento ya guardado"
		);
		*previous = now;
	};

	fx.advance(1);
	fx.suspend(&id).await;
	check(&fx, &mut previous).await;
	fx.store.fail_next_commit();
	let _ = fx
		.admin
		.reactivate_client
		.handle(AdminUseCases::command(Some(ADMIN_AUTH), &id))
		.await;
	check(&fx, &mut previous).await;
	fx.advance(1);
	fx.reactivate(&id).await;
	check(&fx, &mut previous).await;
	fx.advance(1);
	fx.remove(&id, Some(&rat)).await.unwrap();
	check(&fx, &mut previous).await;
	fx.advance(86_400 * 365 * 5);
	fx.registered_client(&web_body()).await;
	check(&fx, &mut previous).await;
	assert_eq!(
		previous.len(),
		5,
		"registro, suspensión, reactivación, eliminación, registro"
	);
}

// NFR-003: tras una sesión completa de registro, gestión y administración
// ningún secreto ni token aparece en la auditoría, los eventos publicados, las
// consultas, el `Debug` de comandos y respuestas ni los mensajes de error
#[tokio::test]
async fn nfr003_no_secret_or_token_appears_anywhere_after_a_full_admin_session() {
	let fx = Fixture::new();
	let mut plain: Vec<String> = vec!["admin-test-token".into(), "user-test-token".into()];

	// Tokens y registro
	fx.generator
		.force_initial_token_values(&["iat-sesion-unico"]);
	let issued = fx
		.admin
		.issue_initial_token
		.handle(Some(ADMIN_AUTH))
		.await
		.unwrap();
	let mut debug = format!("{issued:?}");
	plain.push(issued.value().expose().to_owned());
	let m2m = ok_json(
		fx.register_with_token("iat-sesion-unico", &m2m_body())
			.await,
	);
	let web = ok_json(fx.register_open(&web_body()).await);
	for json in [&m2m, &web] {
		plain.push(json["client_secret"].as_str().unwrap().to_owned());
		plain.push(
			json["registration_access_token"]
				.as_str()
				.unwrap()
				.to_owned(),
		);
	}
	let web_id = web["client_id"].as_str().unwrap().to_owned();
	let m2m_id = m2m["client_id"].as_str().unwrap().to_owned();
	let web_rat = web["registration_access_token"]
		.as_str()
		.unwrap()
		.to_owned();

	// Administración: rotaciones, nivel, estado, revocación de otro token
	for id in [&web_id, &m2m_id] {
		let rotated = fx
			.admin
			.rotate_secret
			.handle(AdminUseCases::command(Some(ADMIN_AUTH), id))
			.await
			.unwrap();
		debug.push_str(&format!("{rotated:?}"));
		plain.push(rotated.client_secret().expose().to_owned());
	}
	fx.promote(&web_id).await;
	fx.demote(&web_id).await;
	fx.suspend(&m2m_id).await;
	fx.reactivate(&m2m_id).await;
	fx.generator
		.force_initial_token_values(&["iat-revocado-unico"]);
	fx.admin
		.issue_initial_token
		.handle(Some(ADMIN_AUTH))
		.await
		.unwrap();
	plain.push("iat-revocado-unico".into());
	fx.revoke_token("iat-revocado-unico").await;

	// Comandos con credenciales: su `Debug` no las muestra
	let command = AdminUseCases::command(Some("Bearer credencial-admin-unica"), &web_id);
	let verify = VerifyClientSecretCommand {
		client_id: &web_id,
		secret: "secreto-verificado-unico",
	};
	debug.push_str(&format!("{command:?} {verify:?}"));
	plain.push("credencial-admin-unica".into());
	plain.push("secreto-verificado-unico".into());

	// Errores que podrían reflejar lo recibido
	let mut errors = vec![
		fx.admin
			.suspend_client
			.handle(command)
			.await
			.unwrap_err()
			.to_string(),
		fx.admin
			.suspend_client
			.handle(AdminUseCases::command(Some(USER_AUTH), &web_id))
			.await
			.unwrap_err()
			.to_string(),
		fx.admin
			.suspend_client
			.handle(AdminUseCases::command(None, &web_id))
			.await
			.unwrap_err()
			.to_string(),
		fx.admin
			.verify(&web_id, "secreto-verificado-unico")
			.await
			.map(|r| format!("{r:?}"))
			.unwrap(),
		fx.read(&web_id, Some("rat-presentado-unico"))
			.await
			.unwrap_err()
			.to_string(),
		fx.register_with_token("iat-presentado-unico", &m2m_body())
			.await
			.unwrap_err()
			.to_string(),
	];
	plain.extend(["rat-presentado-unico".into(), "iat-presentado-unico".into()]);
	fx.remove(&web_id, Some(&web_rat)).await.unwrap();
	errors.push(
		fx.remove(&web_id, Some(&web_rat))
			.await
			.unwrap_err()
			.to_string(),
	);

	// Todo lo observable
	let mut observable = String::new();
	observable.push_str(&debug);
	observable.push_str(&format!("{:?}", fx.audit().await));
	observable.push_str(&format!("{:?}", fx.publisher.published()));
	observable.push_str(&format!(
		"{:?}",
		fx.admin
			.list_clients
			.handle(Some(ADMIN_AUTH))
			.await
			.unwrap()
	));
	observable.push_str(&format!(
		"{:?}",
		fx.admin
			.list_audit_events
			.handle(Some(ADMIN_AUTH))
			.await
			.unwrap()
	));
	for id in [&web_id, &m2m_id] {
		observable.push_str(&format!("{:?}", fx.admin.detail(id).await));
		observable.push_str(&format!(
			"{:?}",
			fx.admin.lookup_client.handle(id).await.unwrap()
		));
		observable.push_str(&format!("{:?}", fx.client(id).await.unwrap()));
	}
	observable.push_str(&format!("{:?}", fx.token("iat-sesion-unico").await));
	observable.push_str(&errors.join("\n"));

	for value in &plain {
		assert!(!observable.contains(value.as_str()), "se filtró {value:?}");
	}
}
