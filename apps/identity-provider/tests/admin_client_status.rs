//! US-017: el administrador suspende, reactiva y revoca clientes (FR-070,
//! FR-075…FR-079, FR-066, FR-068, FR-069, BR-009, BR-010), con los handlers
//! reales de administración.

mod common;

use std::sync::Barrier;
use std::thread;

use common::*;
use identity_provider::client_registry::application::AdminError;
use identity_provider::client_registry::application::queries::ClientSummary;
use identity_provider::client_registry::domain::ClientStatus;
use identity_provider::shared_kernel::DomainError;
use serde_json::json;

#[derive(Debug, Clone, Copy)]
enum Op {
	Suspend,
	Reactivate,
	Revoke,
}

async fn apply(
	fx: &Fixture,
	op: Op,
	auth: Option<&str>,
	id: &str,
) -> Result<ClientSummary, AdminError> {
	let command = AdminUseCases::command(auth, id);
	match op {
		Op::Suspend => fx.admin.suspend_client.handle(command).await,
		Op::Reactivate => fx.admin.reactivate_client.handle(command).await,
		Op::Revoke => fx.admin.revoke_client.handle(command).await,
	}
}

/// Cliente de origen abierto, activo, con su registration access token.
async fn active_client(fx: &Fixture) -> (String, String) {
	fx.registered_client(&web_body()).await
}

/// Lleva un cliente nuevo al estado inicial pedido, solo con handlers.
async fn client_in(fx: &Fixture, status: ClientStatus) -> (String, String) {
	let (id, rat) = active_client(fx).await;
	match status {
		ClientStatus::Active => {}
		ClientStatus::Suspended => fx.suspend(&id).await,
		ClientStatus::Revoked => fx.revoke(&id).await,
	}
	(id, rat)
}

async fn status_of(fx: &Fixture, id: &str) -> ClientStatus {
	fx.client(id).await.expect("el cliente existe").status()
}

// FR-075, BR-009: suspender un cliente activo lo deja suspendido
#[tokio::test]
async fn fr075_br009_suspending_an_active_client_leaves_it_suspended() {
	let fx = Fixture::new();
	let (id, _) = active_client(&fx).await;
	let summary = apply(&fx, Op::Suspend, Some(ADMIN_AUTH), &id)
		.await
		.unwrap();
	assert_eq!(summary.status, ClientStatus::Suspended);
	assert_eq!(status_of(&fx, &id).await, ClientStatus::Suspended);
}

// FR-076, BR-009: reactivar un cliente suspendido lo deja activo
#[tokio::test]
async fn fr076_br009_reactivating_a_suspended_client_leaves_it_active() {
	let fx = Fixture::new();
	let (id, _) = client_in(&fx, ClientStatus::Suspended).await;
	let summary = apply(&fx, Op::Reactivate, Some(ADMIN_AUTH), &id)
		.await
		.unwrap();
	assert_eq!(summary.status, ClientStatus::Active);
	assert_eq!(status_of(&fx, &id).await, ClientStatus::Active);
}

// FR-077, FR-066, BR-009: revocar un cliente activo o suspendido lo deja
// revocado e invalida su registration access token
#[tokio::test]
async fn fr077_fr066_br009_revoking_leaves_the_client_revoked_and_kills_its_token() {
	for initial in [ClientStatus::Active, ClientStatus::Suspended] {
		let fx = Fixture::new();
		let (id, rat) = client_in(&fx, initial).await;
		let summary = apply(&fx, Op::Revoke, Some(ADMIN_AUTH), &id).await.unwrap();
		assert_eq!(summary.status, ClientStatus::Revoked);
		assert_eq!(status_of(&fx, &id).await, ClientStatus::Revoked);
		assert!(
			fx.client(&id)
				.await
				.unwrap()
				.registration_token_hash()
				.is_none(),
			"FR-066: no queda token vigente"
		);
		assert_unauthenticated(fx.read(&id, Some(&rat)).await);
	}
}

// FR-078, FR-079, BR-009: tabla completa de transiciones. Las que no existen
// y todas las de un cliente revocado se rechazan (409) sin cambiar el estado,
// sin auditoría y sin eventos.
#[tokio::test]
async fn fr078_fr079_br009_the_full_transition_table() {
	use ClientStatus::{Active, Revoked, Suspended};
	let table = [
		(Active, Op::Suspend, Some(Suspended)),
		(Active, Op::Reactivate, None),
		(Active, Op::Revoke, Some(Revoked)),
		(Suspended, Op::Suspend, None),
		(Suspended, Op::Reactivate, Some(Active)),
		(Suspended, Op::Revoke, Some(Revoked)),
		(Revoked, Op::Suspend, None),
		(Revoked, Op::Reactivate, None),
		(Revoked, Op::Revoke, None),
	];
	for (initial, op, expected) in table {
		let fx = Fixture::new();
		let (id, _) = client_in(&fx, initial).await;
		let (audit_before, published_before) =
			(fx.audit().await.len(), fx.publisher.published().len());
		let result = apply(&fx, op, Some(ADMIN_AUTH), &id).await;
		match expected {
			Some(next) => {
				assert_eq!(
					result
						.unwrap_or_else(|e| panic!("{initial:?} {op:?}: {e:?}"))
						.status,
					next,
					"{initial:?} {op:?}"
				);
				assert_eq!(status_of(&fx, &id).await, next);
				assert_eq!(
					fx.audit().await.len(),
					audit_before + 1,
					"{initial:?} {op:?}"
				);
			}
			None => {
				assert!(
					matches!(result, Err(AdminError::InvalidStateTransition)),
					"{initial:?} {op:?}: {result:?}"
				);
				assert_eq!(status_of(&fx, &id).await, initial, "{initial:?} {op:?}");
				assert_eq!(fx.audit().await.len(), audit_before, "{initial:?} {op:?}");
				assert_eq!(
					fx.publisher.published().len(),
					published_before,
					"{initial:?} {op:?}"
				);
			}
		}
	}
}

// FR-078, BR-009: la auto-eliminación también deja revocado, así que el
// administrador ya no puede cambiar su estado
#[tokio::test]
async fn fr078_a_client_that_deleted_itself_admits_no_state_change() {
	let fx = Fixture::new();
	let (id, rat) = active_client(&fx).await;
	fx.remove(&id, Some(&rat)).await.unwrap();
	for op in [Op::Suspend, Op::Reactivate, Op::Revoke] {
		assert_conflict(apply(&fx, op, Some(ADMIN_AUTH), &id).await);
	}
	assert_eq!(status_of(&fx, &id).await, ClientStatus::Revoked);
}

// FR-069, BR-011: un cliente suspendido recibe 403 en la RFC 7592 y al
// reactivarlo recupera el acceso con el mismo token
#[tokio::test]
async fn fr069_br011_suspension_blocks_rfc7592_until_the_client_is_reactivated() {
	let fx = Fixture::new();
	let (id, rat) = active_client(&fx).await;
	fx.suspend(&id).await;
	assert_forbidden(fx.read(&id, Some(&rat)).await);
	fx.reactivate(&id).await;
	assert_eq!(
		fx.read(&id, Some(&rat)).await.unwrap().to_json()["client_id"],
		id.as_str()
	);
}

// FR-068, BR-009: un cliente revocado por el administrador recibe 401 en
// lectura, actualización y eliminación
#[tokio::test]
async fn fr068_a_client_revoked_by_the_admin_is_unauthenticated_on_rfc7592() {
	let fx = Fixture::new();
	let (id, rat) = active_client(&fx).await;
	fx.revoke(&id).await;
	assert_unauthenticated(fx.read(&id, Some(&rat)).await);
	assert_unauthenticated(
		fx.put(
			&id,
			Some(&rat),
			&merge(web_body(), json!({ "client_id": id })),
		)
		.await,
	);
	assert_unauthenticated(fx.remove(&id, Some(&rat)).await);
}

// BR-010: el cliente revocado se conserva y sigue en la lista
#[tokio::test]
async fn br010_a_revoked_client_is_kept() {
	let fx = Fixture::new();
	let (id, _) = client_in(&fx, ClientStatus::Revoked).await;
	assert_eq!(fx.client_count().await, 1);
	assert_eq!(status_of(&fx, &id).await, ClientStatus::Revoked);
}

// D-11: un cliente inexistente o un client_id mal formado es "no encontrado"
#[tokio::test]
async fn d11_an_unknown_or_malformed_client_id_is_not_found() {
	let fx = Fixture::new();
	for op in [Op::Suspend, Op::Reactivate, Op::Revoke] {
		assert_not_found(apply(&fx, op, Some(ADMIN_AUTH), OTHER_CLIENT_ID).await);
		assert_not_found(apply(&fx, op, Some(ADMIN_AUTH), "corto").await);
		assert_not_found(apply(&fx, op, Some(ADMIN_AUTH), "").await);
	}
	assert!(fx.audit().await.is_empty());
}

// FR-070: sin autenticar como administrador no se ejecuta nada: ni se abre
// una transacción, ni cambia el estado, ni hay auditoría o eventos
#[tokio::test]
async fn fr070_unauthenticated_status_changes_run_nothing() {
	for op in [Op::Suspend, Op::Reactivate, Op::Revoke] {
		let fx = Fixture::new();
		let (id, _) = client_in(&fx, ClientStatus::Suspended).await;
		let (begins, audit, published) = (
			fx.begins(),
			fx.audit().await.len(),
			fx.publisher.published().len(),
		);
		assert_unauthenticated(apply(&fx, op, None, &id).await);
		assert_unauthenticated(apply(&fx, op, Some("Bearer otro"), &id).await);
		assert_forbidden(apply(&fx, op, Some(USER_AUTH), &id).await);
		assert_eq!(fx.begins(), begins, "{op:?}: no abre transacciones");
		assert_eq!(fx.audit().await.len(), audit, "{op:?}");
		assert_eq!(fx.publisher.published().len(), published, "{op:?}");
		assert_eq!(status_of(&fx, &id).await, ClientStatus::Suspended, "{op:?}");
	}
}

// FR-070: el rechazo precede a la comprobación de existencia: un cliente
// inexistente sin credenciales es 401, no 404
#[tokio::test]
async fn fr070_authentication_is_decided_before_looking_for_the_client() {
	let fx = Fixture::new();
	assert_unauthenticated(apply(&fx, Op::Suspend, None, OTHER_CLIENT_ID).await);
	assert_forbidden(apply(&fx, Op::Revoke, Some(USER_AUTH), "corto").await);
}

// FR-075…FR-077, SPEC sección 13: si falla el almacenamiento el estado no
// cambia y no hay auditoría ni eventos
#[tokio::test]
async fn fr075_fr076_fr077_a_storage_failure_changes_nothing() {
	for (initial, op) in [
		(ClientStatus::Active, Op::Suspend),
		(ClientStatus::Suspended, Op::Reactivate),
		(ClientStatus::Active, Op::Revoke),
	] {
		let fx = Fixture::new();
		let (id, rat) = client_in(&fx, initial).await;
		let (audit, published) = (fx.audit().await.len(), fx.publisher.published().len());
		fx.store.fail_next_commit();
		assert_unavailable(apply(&fx, op, Some(ADMIN_AUTH), &id).await);
		assert_eq!(status_of(&fx, &id).await, initial, "{op:?}");
		assert_eq!(fx.audit().await.len(), audit, "{op:?}");
		assert_eq!(fx.publisher.published().len(), published, "{op:?}");
		if initial == ClientStatus::Active {
			assert!(
				fx.read(&id, Some(&rat)).await.is_ok(),
				"{op:?}: el token sigue vigente"
			);
		}
		// El fallo es de un solo uso: la operación se puede repetir.
		assert!(
			apply(&fx, op, Some(ADMIN_AUTH), &id).await.is_ok(),
			"{op:?}"
		);
	}
}

// FR-077, FR-068, SPEC sección 13: si la revocación del administrador ocurre
// antes de que se procese la actualización, esta recibe 401 y los metadatos
// no cambian
#[tokio::test]
async fn fr077_fr068_a_revocation_before_the_update_wins() {
	let fx = Fixture::new();
	let (id, rat) = active_client(&fx).await;
	let body = merge(
		web_body(),
		json!({
			"client_id": id,
			"client_name": "Nombre nuevo",
			"token_endpoint_auth_method": "private_key_jwt",
			"jwks_uri": "https://panel.ejemplo.co/jwks.json",
		}),
	);
	// Mientras el PUT espera la red, el administrador revoca.
	let (admin, client_id) = (fx.admin.clone(), id.clone());
	fx.jwks.set_on_fetch(move || {
		let (admin, client_id) = (admin.clone(), client_id.clone());
		async move { admin.revoke(&client_id).await }
	});
	assert_unauthenticated(fx.put(&id, Some(&rat), &body).await);
	let stored = fx.client(&id).await.unwrap();
	assert_eq!(stored.status(), ClientStatus::Revoked);
	assert_eq!(stored.metadata().client_name(), Some("Panel de flota"));
}

// FR-077, SPEC sección 13: si la actualización va primero, se aplica y
// después la revocación también (y deja inservible el token rotado)
#[tokio::test]
async fn fr077_an_update_before_the_revocation_is_applied_then_revoked() {
	let fx = Fixture::new();
	let (id, rat) = active_client(&fx).await;
	let body = merge(
		web_body(),
		json!({ "client_id": id, "client_name": "Nombre nuevo" }),
	);
	let new_rat = ok_json(fx.put(&id, Some(&rat), &body).await)["registration_access_token"]
		.as_str()
		.unwrap()
		.to_owned();
	fx.revoke(&id).await;
	let stored = fx.client(&id).await.unwrap();
	assert_eq!(stored.metadata().client_name(), Some("Nombre nuevo"));
	assert_eq!(stored.status(), ClientStatus::Revoked);
	assert_unauthenticated(fx.read(&id, Some(&new_rat)).await);
}

// FR-077, FR-068, SPEC sección 13: con hilos reales gana la primera
// operación: o la actualización se aplicó antes de revocar, o recibe 401 y
// nada cambió; el cliente termina siempre revocado
#[tokio::test(flavor = "multi_thread")]
async fn fr077_fr068_concurrent_revoke_and_update_have_one_consistent_winner() {
	for _ in 0..25 {
		let fx = Fixture::new();
		let (id, rat) = active_client(&fx).await;
		let body = merge(
			web_body(),
			json!({ "client_id": id, "client_name": "Nombre nuevo" }),
		);
		let barrier = Barrier::new(2);
		let handle = tokio::runtime::Handle::current();
		let (update, revoked) = thread::scope(|scope| {
			let updating = scope.spawn(|| {
				handle.block_on(async {
					barrier.wait();
					fx.put(&id, Some(&rat), &body).await
				})
			});
			let revoking = scope.spawn(|| {
				handle.block_on(async {
					barrier.wait();
					apply(&fx, Op::Revoke, Some(ADMIN_AUTH), &id).await
				})
			});
			(updating.join().unwrap(), revoking.join().unwrap())
		});
		assert!(
			revoked.is_ok(),
			"la revocación siempre procede: {revoked:?}"
		);
		let stored = fx.client(&id).await.unwrap();
		assert_eq!(stored.status(), ClientStatus::Revoked);
		match update {
			Ok(_) => assert_eq!(stored.metadata().client_name(), Some("Nombre nuevo")),
			Err(error) => {
				assert!(
					matches!(error, DomainError::Unauthenticated { .. }),
					"{error:?}"
				);
				assert_eq!(stored.metadata().client_name(), Some("Panel de flota"));
			}
		}
	}
}
