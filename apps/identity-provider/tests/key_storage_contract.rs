//! Suite de contrato de los puertos de almacenamiento de `key-management`.
//!
//! Las funciones de `key_storage_contract/contract.rs` solo conocen
//! `&dyn UnitOfWork` y `&dyn KeyQueries`. Aquí se ejecutan:
//!
//! - **siempre** contra el adaptador en memoria (módulo `memory`);
//! - **solo si `TEST_DATABASE_URL` está definida** contra PostgreSQL (módulo
//!   `postgres`), cada prueba en un esquema temporal propio. Sin la variable,
//!   cada prueba se omite con un mensaje por stderr (visible con
//!   `cargo test -- --nocapture`) y pasa en vacío.
//! - las pruebas exclusivas de PostgreSQL (esquema, migraciones, índices,
//!   triggers, custodia) están en el módulo `postgres_only`.
//!
//! Ejemplo: `TEST_DATABASE_URL=postgres://usuario:clave@localhost/idp_test
//! cargo test --test key_storage_contract`.

mod key_storage_contract {
	pub mod backends;
	pub mod contract;
	pub mod outbox_contract;
	pub mod outbox_postgres;
	pub mod postgres_only;
	pub mod scheduler_postgres;
	pub mod support;
}

use key_storage_contract::backends::{MemoryBackend, PgBackend};
use key_storage_contract::contract;

/// Genera, para cada función de contrato, una prueba contra memoria y otra
/// contra PostgreSQL.
macro_rules! contract_tests {
	($($name:ident),+ $(,)?) => {
		mod memory {
			use super::*;
			$(
				#[tokio::test(flavor = "multi_thread")]
				async fn $name() {
					let backend = MemoryBackend::new();
					contract::$name(backend.uow(), backend.queries()).await;
				}
			)+
		}

		mod postgres {
			use super::*;
			$(
				#[tokio::test(flavor = "multi_thread")]
				async fn $name() {
					let Some(backend) = PgBackend::connect_or_skip(stringify!($name)).await else {
						return;
					};
					contract::$name(backend.uow(), backend.queries()).await;
				}
			)+
		}
	};
}

contract_tests!(
	key_and_audit_round_trip,
	state_changes_are_saved_and_destroy_the_material,
	a_duplicate_kid_is_a_conflict,
	a_duplicate_kid_within_one_transaction_is_a_conflict,
	only_one_active_and_one_next_per_algorithm,
	activating_the_next_key_needs_the_active_one_retired_first,
	find_active_and_find_next_return_the_key_of_that_algorithm,
	save_of_an_unknown_key_is_not_found,
	dropping_a_transaction_rolls_back_key_and_audit,
	two_concurrent_active_inserts_leave_exactly_one,
	concurrent_mutations_of_one_key_serialize,
	queries_do_not_wait_for_open_writers,
	audit_events_are_listed_by_instant_then_insertion,
	keys_are_listed_oldest_first,
	the_stored_material_is_exactly_the_encrypted_blob,
);

/// Las lecturas de material para firmar y descifrar, contra memoria y
/// PostgreSQL.
macro_rules! material_contract_tests {
	($($name:ident),+ $(,)?) => {
		mod material_memory {
			use super::*;
			$(
				#[tokio::test(flavor = "multi_thread")]
				async fn $name() {
					let backend = MemoryBackend::new();
					contract::$name(backend.uow(), backend.material()).await;
				}
			)+
		}

		mod material_postgres {
			use super::*;
			$(
				#[tokio::test(flavor = "multi_thread")]
				async fn $name() {
					let Some(backend) = PgBackend::connect_or_skip(stringify!($name)).await else {
						return;
					};
					contract::$name(backend.uow(), backend.material()).await;
				}
			)+
		}
	};
}

material_contract_tests!(
	active_material_is_the_active_key_of_that_algorithm,
	material_by_kid_returns_published_keys_and_nothing_once_destroyed,
);

/// El contrato del *outbox* (puerto de escritura y almacén del relay),
/// contra memoria y PostgreSQL.
macro_rules! outbox_contract_tests {
	($($name:ident),+ $(,)?) => {
		mod outbox_memory {
			use super::*;
			$(
				#[tokio::test(flavor = "multi_thread")]
				async fn $name() {
					let backend = MemoryBackend::new();
					let outbox = backend.outbox();
					key_storage_contract::outbox_contract::$name(backend.uow(), &outbox).await;
				}
			)+
		}

		mod outbox_postgres_contract {
			use super::*;
			$(
				#[tokio::test(flavor = "multi_thread")]
				async fn $name() {
					let Some(backend) = PgBackend::connect_or_skip(stringify!($name)).await else {
						return;
					};
					key_storage_contract::outbox_contract::$name(backend.uow(), backend.outbox())
						.await;
				}
			)+
		}
	};
}

outbox_contract_tests!(
	an_enqueued_event_is_stored_with_its_fields_and_a_unique_id,
	a_dropped_transaction_leaves_no_event_and_no_key,
	a_commit_stores_key_audit_and_event_together,
	only_the_head_of_each_aggregate_is_claimed,
	a_claimed_head_is_not_given_to_another_batch,
	types_and_exclusions_filter_the_heads_without_unblocking_the_aggregate,
	confirm_set_aside_and_remove_apply_on_commit,
	a_rolled_back_batch_discards_its_writes,
);

#[tokio::test(flavor = "multi_thread")]
async fn outbox_relay_memory() {
	let backend = MemoryBackend::new();
	let store: std::sync::Arc<dyn identity_provider::outbox::OutboxStore> =
		std::sync::Arc::new(backend.outbox());
	key_storage_contract::outbox_contract::the_relay_delivers_in_aggregate_order_and_sets_poisoned_events_aside(
		backend.uow(),
		store,
	)
	.await;
}

#[tokio::test(flavor = "multi_thread")]
async fn outbox_relay_postgres() {
	let Some(backend) = PgBackend::connect_or_skip("outbox_relay_postgres").await else {
		return;
	};
	let store: std::sync::Arc<dyn identity_provider::outbox::OutboxStore> =
		std::sync::Arc::new(backend.another_outbox());
	key_storage_contract::outbox_contract::the_relay_delivers_in_aggregate_order_and_sets_poisoned_events_aside(
		backend.uow(),
		store,
	)
	.await;
}
