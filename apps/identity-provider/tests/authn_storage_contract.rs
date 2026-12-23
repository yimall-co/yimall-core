//! Contract suite of the storage ports of `authentication` (`UnitOfWork`,
//! session, known-browser and login-attempt repositories, `SessionQueries`,
//! `LockoutQueries`).
//!
//! The functions of `authn_storage_contract/contract.rs` only know the ports.
//! Here they run:
//!
//! - **always** against the in-memory adapter (module `memory`);
//! - **only if `TEST_DATABASE_URL` is defined** against PostgreSQL (module
//!   `postgres`), each test in its own temporary schema. Without the variable
//!   (or empty) each test is skipped with a message on stderr (visible with
//!   `cargo test -- --nocapture`) and passes vacuously.
//! - the PostgreSQL-only tests (schema, migrations, history, constraints,
//!   nothing in `public`) are in the `postgres_only` module.
//!
//! Example: `TEST_DATABASE_URL=postgres://user:pass@localhost/idp_test
//! cargo test --test authn_storage_contract`.

mod authn_storage_contract {
	pub mod backends;
	pub mod contract;
	pub mod postgres_only;
}

use authn_storage_contract::backends::{MemoryBackend, PgBackend};
use authn_storage_contract::contract;

/// Generates, for each contract function, a test against memory and another
/// against PostgreSQL.
macro_rules! contract_tests {
	($($name:ident),+ $(,)?) => {
		mod memory {
			use super::*;
			$(
				#[tokio::test(flavor = "multi_thread")]
				async fn $name() {
					let backend = MemoryBackend::new();
					contract::$name(backend.stores()).await;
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
					contract::$name(backend.stores()).await;
				}
			)+
		}
	};
}

contract_tests!(
	a_session_survives_a_round_trip_with_every_field,
	a_session_without_ip_or_user_agent_and_a_closed_one_round_trip,
	every_close_cause_round_trips,
	reauthenticating_updates_the_session_in_place_and_rotates_the_cookie,
	a_session_moved_to_another_browser_is_stored_under_it,
	the_cookie_hash_is_unique,
	one_open_session_per_account_and_browser,
	one_open_session_per_slot_of_a_browser,
	a_step_up_is_stored_with_the_new_cookie_and_keeps_auth_time,
	open_sessions_are_listed_by_browser_and_by_account_oldest_first,
	deleting_a_session_removes_its_data_and_reports_whether_it_existed,
	pending_removal_lists_closed_and_expired_sessions_and_never_valid_ones,
	pending_removal_is_oldest_first_bounded_and_ends_with_the_delete,
	known_browsers_round_trip_renew_and_purge,
	dropped_writes_are_discarded,
	a_dropped_transaction_is_discarded_and_releases_its_resources,
	concurrent_transactions_all_finish,
	the_browser_lock_serializes_concurrent_creators,
	the_query_side_sees_only_valid_sessions,
	the_query_side_reports_known_browsers_for_90_days,
	reads_do_not_wait_for_a_writer_holding_the_row,
	failures_are_counted_per_pair_strictly_after_the_window_start,
	pruning_removes_only_the_old_failures_of_the_pair,
	a_block_lasts_until_its_instant_and_is_per_pair,
	a_block_is_never_shortened,
	dropped_lockout_writes_are_discarded,
	purging_removes_old_failures_and_ended_blocks,
	concurrent_failures_of_a_pair_are_all_counted,
	a_pending_login_survives_a_round_trip_with_every_field,
	deleting_a_pending_login_reports_whether_it_existed,
	purging_removes_only_expired_pending_logins,
	a_dropped_pending_login_write_is_discarded,
	a_recovery_survives_a_round_trip_with_every_field,
	saving_a_recovery_again_updates_its_stage,
	deleting_a_recovery_reports_whether_it_existed,
	purging_removes_only_expired_recoveries,
	a_dropped_recovery_write_is_discarded,
	an_email_code_round_trips_and_a_new_one_replaces_it,
	the_attempts_of_a_code_are_saved,
	deleting_an_email_code_reports_whether_it_existed,
	email_sends_are_listed_per_account_after_the_window_start,
	purging_removes_dead_codes_and_old_sends,
	concurrent_sends_to_an_account_are_all_recorded,
);
