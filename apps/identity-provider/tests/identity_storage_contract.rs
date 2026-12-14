//! Suite de contrato de los puertos de almacenamiento de
//! `identity-and-accounts` (`UnitOfWork`, cuentas, verificaciones y
//! contadores de ventana).
//!
//! Las funciones de `identity_storage_contract/contract.rs` solo conocen
//! `&dyn UnitOfWork`. Aquí se ejecutan:
//!
//! - **siempre** contra el adaptador en memoria (módulo `memory`);
//! - **solo si `TEST_DATABASE_URL` está definida** contra PostgreSQL (módulo
//!   `postgres`), cada prueba en un esquema temporal propio. Sin la variable
//!   (o vacía), cada prueba se omite con un mensaje por stderr (visible con
//!   `cargo test -- --nocapture`) y pasa en vacío.
//! - las pruebas exclusivas de PostgreSQL (esquema, migraciones, historial,
//!   nada en `public`) están en el módulo `postgres_only`.
//!
//! Ejemplo: `TEST_DATABASE_URL=postgres://usuario:clave@localhost/idp_test
//! cargo test --test identity_storage_contract`.

mod identity_storage_contract {
	pub mod backends;
	pub mod contract;
	pub mod harness;
	pub mod postgres_only;
}

use identity_storage_contract::backends::{MemoryBackend, PgBackend};
use identity_storage_contract::contract;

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
					contract::$name(backend.uow()).await;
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
					contract::$name(backend.uow()).await;
				}
			)+
		}
	};
}

contract_tests!(
	an_account_survives_a_round_trip_with_every_field,
	saving_an_account_again_updates_it_in_place,
	the_admin_role_round_trips_and_survives_deactivation,
	the_alias_key_ignores_case_and_deleted_accounts_free_it,
	two_accounts_cannot_share_an_email,
	a_verification_replaces_the_previous_one_of_its_account,
	verification_state_round_trips,
	the_send_window_counts_purges_and_releases,
	the_attempt_window_counts_per_ip_and_purges_the_expired,
	dropped_writes_are_discarded,
	the_email_lock_serializes_concurrent_creators,
	a_transaction_commits,
	a_dropped_transaction_is_discarded_and_releases_its_resources,
	many_sequential_transactions_do_not_leak_resources,
	concurrent_transactions_all_finish,
	an_account_is_found_by_its_sub,
	second_factors_round_trip_and_are_unique_per_account_and_kind,
	backup_codes_round_trip_and_saving_replaces_the_whole_set,
	factors_and_codes_need_an_existing_account,
	dropped_factor_writes_are_discarded,
	the_account_lock_serializes_concurrent_factor_writers,
);
