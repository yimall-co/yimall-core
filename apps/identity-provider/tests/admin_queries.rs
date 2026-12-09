//! US-016: el administrador consulta clientes y eventos de auditoría
//! (FR-070, FR-073, FR-074, FR-089, FR-091, BR-010, BR-018, NFR-002), con los
//! handlers reales de administración.

mod common;

use common::*;
use identity_provider::client_registry::domain::{ClientStatus, RegistrationOrigin, TrustLevel};

const TOKEN: &str = "iat-consulta";

/// Un cliente abierto activo (propio) y uno con token suspendido (tercero),
/// registrados en instantes distintos, como los antecedentes de US-016.
async fn two_clients(fx: &Fixture) -> (String, String) {
	let (panel, _) = fx.registered_client(&web_body()).await;
	fx.promote(&panel).await;
	fx.advance(3_600);
	fx.issue_token(TOKEN).await;
	let bot = ok_json(fx.register_with_token(TOKEN, &m2m_body()).await);
	let bot = bot["client_id"].as_str().unwrap().to_owned();
	fx.suspend(&bot).await;
	(panel, bot)
}

// FR-073: la lista muestra el resumen de cada cliente
#[tokio::test]
async fn fr073_the_list_shows_the_summary_of_every_client() {
	let fx = Fixture::new();
	let (panel, bot) = two_clients(&fx).await;
	let list = fx
		.admin
		.list_clients
		.handle(Some(ADMIN_AUTH))
		.await
		.unwrap();
	assert_eq!(list.len(), 2);

	let panel_row = list.iter().find(|c| c.client_id.as_str() == panel).unwrap();
	assert_eq!(panel_row.client_name.as_deref(), Some("Panel de flota"));
	assert_eq!(panel_row.status, ClientStatus::Active);
	assert_eq!(panel_row.trust_level, TrustLevel::FirstParty);
	assert_eq!(panel_row.origin, RegistrationOrigin::Open);
	assert_eq!(panel_row.registered_at, ts(T0));

	let bot_row = list.iter().find(|c| c.client_id.as_str() == bot).unwrap();
	assert_eq!(bot_row.client_name.as_deref(), Some("Bot de WhatsApp"));
	assert_eq!(bot_row.status, ClientStatus::Suspended);
	assert_eq!(bot_row.trust_level, TrustLevel::ThirdParty);
	assert_eq!(bot_row.origin, RegistrationOrigin::Token);
	assert_eq!(bot_row.registered_at, ts(T0 + 3_600));
}

// BR-010: la lista incluye también los clientes revocados
#[tokio::test]
async fn br010_the_list_includes_revoked_clients() {
	let fx = Fixture::new();
	let (panel, _bot) = two_clients(&fx).await;
	fx.revoke(&panel).await;
	let list = fx
		.admin
		.list_clients
		.handle(Some(ADMIN_AUTH))
		.await
		.unwrap();
	let row = list.iter().find(|c| c.client_id.as_str() == panel).unwrap();
	assert_eq!(row.status, ClientStatus::Revoked);
}

// FR-074: el detalle incluye metadatos, estado, nivel y origen
#[tokio::test]
async fn fr074_the_detail_includes_metadata_status_level_and_origin() {
	let fx = Fixture::new();
	let (panel, bot) = two_clients(&fx).await;

	let detail = fx.admin.detail(&bot).await;
	assert_eq!(detail.status, ClientStatus::Suspended);
	assert_eq!(detail.trust_level, TrustLevel::ThirdParty);
	assert_eq!(detail.origin, RegistrationOrigin::Token);
	assert_eq!(
		detail.metadata.client_name.as_deref(),
		Some("Bot de WhatsApp")
	);
	assert_eq!(detail.metadata.grant_types, ["client_credentials"]);

	let detail = fx.admin.detail(&panel).await;
	assert_eq!(detail.status, ClientStatus::Active);
	assert_eq!(detail.trust_level, TrustLevel::FirstParty);
	assert_eq!(detail.origin, RegistrationOrigin::Open);
	assert_eq!(
		detail.metadata.redirect_uris,
		["https://panel.ejemplo.co/callback"]
	);
}

// FR-074, NFR-002: el detalle nunca incluye el client_secret
#[tokio::test]
async fn fr074_nfr002_the_detail_never_includes_the_client_secret() {
	let fx = Fixture::new();
	let json = ok_json(fx.register_open(&web_body()).await);
	let (id, secret) = (
		json["client_id"].as_str().unwrap().to_owned(),
		json["client_secret"].as_str().unwrap().to_owned(),
	);
	let detail = format!("{:?}", fx.admin.detail(&id).await);
	assert!(!detail.contains(&secret), "{detail}");
	assert!(!detail.contains("client_secret\""), "{detail}");
	let list = format!(
		"{:?}",
		fx.admin
			.list_clients
			.handle(Some(ADMIN_AUTH))
			.await
			.unwrap()
	);
	assert!(!list.contains(&secret), "{list}");
}

// FR-074, D-11: un cliente inexistente o un client_id mal formado es "no encontrado"
#[tokio::test]
async fn fr074_d11_an_unknown_client_is_not_found() {
	let fx = Fixture::new();
	for id in [OTHER_CLIENT_ID, "corto", ""] {
		assert_not_found(
			fx.admin
				.get_client_detail
				.handle(AdminUseCases::command(Some(ADMIN_AUTH), id))
				.await,
		);
	}
}

// FR-091, FR-089: los eventos de auditoría salen ordenados por instante, cada
// uno con tipo, instante, actor y sujeto
#[tokio::test]
async fn fr091_fr089_audit_events_come_with_type_instant_actor_and_subject() {
	let fx = Fixture::new();
	let (panel, bot) = two_clients(&fx).await;
	let events = fx
		.admin
		.list_audit_events
		.handle(Some(ADMIN_AUTH))
		.await
		.unwrap();
	let id = fx.token(TOKEN).await.id().as_str().to_owned();

	let seen: Vec<(&str, i64, &str, &str, &str)> = events
		.iter()
		.map(|e| {
			(
				e.event_type.as_str(),
				e.occurred_at.epoch_secs(),
				e.actor_kind.as_str(),
				e.subject_kind.as_str(),
				e.subject_id.as_str(),
			)
		})
		.collect();
	assert_eq!(
		seen,
		[
			(
				"client_registered",
				T0,
				"integrator",
				"client",
				panel.as_str()
			),
			(
				"client_promoted",
				T0,
				"administrator",
				"client",
				panel.as_str()
			),
			(
				"initial_access_token_issued",
				T0 + 3_600,
				"administrator",
				"initial_access_token",
				id.as_str()
			),
			(
				"client_registered",
				T0 + 3_600,
				"integrator",
				"client",
				bot.as_str()
			),
			(
				"initial_access_token_used",
				T0 + 3_600,
				"integrator",
				"initial_access_token",
				id.as_str()
			),
			(
				"client_suspended",
				T0 + 3_600,
				"administrator",
				"client",
				bot.as_str()
			),
		]
	);
	assert!(
		events
			.windows(2)
			.all(|w| w[0].occurred_at <= w[1].occurred_at)
	);
}

// BR-018: ninguna operación de administración cambia los metadatos de un
// cliente (no existe un caso de uso para ello)
#[tokio::test]
async fn br018_no_admin_operation_changes_the_client_metadata() {
	let fx = Fixture::new();
	let (id, _) = fx.registered_client(&web_body()).await;
	let before = fx.admin.detail(&id).await.metadata;

	fx.suspend(&id).await;
	fx.reactivate(&id).await;
	fx.promote(&id).await;
	fx.demote(&id).await;
	fx.rotate(&id).await;
	let _ = fx
		.admin
		.list_clients
		.handle(Some(ADMIN_AUTH))
		.await
		.unwrap();

	assert_eq!(fx.admin.detail(&id).await.metadata, before);
}

// FR-070: una consulta sin autenticar como administrador se rechaza sin
// ejecutarse: no lee el almacén ni devuelve datos
#[tokio::test]
async fn fr070_an_unauthenticated_query_is_rejected_without_reading() {
	let fx = Fixture::new();
	let (panel, _) = two_clients(&fx).await;
	let reads = fx.queries.calls();
	for (header, forbidden) in [(None, false), (Some(USER_AUTH), true)] {
		let results = [
			fx.admin.list_clients.handle(header).await.map(|_| ()),
			fx.admin
				.get_client_detail
				.handle(AdminUseCases::command(header, &panel))
				.await
				.map(|_| ()),
			fx.admin.list_audit_events.handle(header).await.map(|_| ()),
		];
		for result in results {
			if forbidden {
				assert_forbidden(result);
			} else {
				assert_unauthenticated(result);
			}
		}
	}
	assert_eq!(fx.queries.calls(), reads, "no se leyó el almacén");
}

// FR-070: la autenticación se decide antes de buscar el cliente: uno
// inexistente sin credenciales es 401, no 404
#[tokio::test]
async fn fr070_authentication_precedes_the_existence_check_on_queries() {
	let fx = Fixture::new();
	assert_unauthenticated(
		fx.admin
			.get_client_detail
			.handle(AdminUseCases::command(None, OTHER_CLIENT_ID))
			.await,
	);
}

// FR-073, FR-074, FR-091: las consultas no escriben ni auditan
#[tokio::test]
async fn queries_are_read_only() {
	let fx = Fixture::new();
	let (panel, _) = two_clients(&fx).await;
	let (audit, published, begins) = (
		fx.audit().await.len(),
		fx.publisher.published().len(),
		fx.begins(),
	);
	let _ = fx
		.admin
		.list_clients
		.handle(Some(ADMIN_AUTH))
		.await
		.unwrap();
	let _ = fx.admin.detail(&panel).await;
	let _ = fx
		.admin
		.list_audit_events
		.handle(Some(ADMIN_AUTH))
		.await
		.unwrap();
	assert_eq!(fx.audit().await.len(), audit);
	assert_eq!(fx.publisher.published().len(), published);
	assert_eq!(fx.begins(), begins);
}
