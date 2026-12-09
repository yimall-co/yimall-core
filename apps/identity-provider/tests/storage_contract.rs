//! Suite de contrato de los puertos de almacenamiento (T6).
//!
//! Las funciones de `storage_contract/contract.rs` solo conocen
//! `&dyn UnitOfWork` y `&dyn ClientQueries`. Aquí se ejecutan:
//!
//! - **siempre** contra el adaptador en memoria (módulo `memory`);
//! - **solo si `TEST_DATABASE_URL` está definida** contra PostgreSQL (módulo
//!   `postgres`), cada prueba en un esquema temporal propio. Sin la variable,
//!   cada prueba se omite con un mensaje por stderr (visible con
//!   `cargo test -- --nocapture`) y pasa en vacío.
//! - las pruebas exclusivas de PostgreSQL (trigger de auditoría, migraciones,
//!   restricciones, errores) están en el módulo `postgres_only`.
//!
//! Ejemplo: `TEST_DATABASE_URL=postgres://usuario:clave@localhost/idp_test
//! cargo test --test storage_contract`.

mod storage_contract {
	pub mod backends;
	pub mod contract;
	pub mod postgres_only;
	pub mod support;
}

use storage_contract::backends::{MemoryBackend, PgBackend};
use storage_contract::contract;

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
	client_round_trips,
	client_state_changes_are_saved,
	initial_access_token_round_trips,
	initial_access_token_consumption_is_saved,
	duplicate_client_insert_is_a_conflict,
	duplicate_client_insert_within_one_transaction_is_a_conflict,
	duplicate_initial_access_token_insert_is_a_conflict,
	save_of_unknown_aggregates_is_not_found,
	dropping_a_transaction_rolls_everything_back,
	commit_is_atomic_across_all_four_ports,
	an_initial_access_token_is_consumed_only_once_under_two_threads,
	concurrent_mutations_of_one_client_serialize,
	the_rate_limit_holds_under_concurrency,
	queries_do_not_wait_for_open_writers,
	registration_attempts_are_counted_per_ip_and_since_an_instant,
	the_sixth_registration_in_an_hour_is_rate_limited,
	audit_events_are_listed_by_instant_then_insertion,
	client_queries_list_and_detail,
	queries_are_safe_to_share_between_threads,
);
