//! Suite de contrato de los puertos de almacenamiento de `audit-and-security`.
//!
//! Las funciones de `audit_storage_contract/contract.rs` solo conocen
//! `&dyn UnitOfWork` y `&dyn CentralEventQueries`. Aquí se ejecutan:
//!
//! - **siempre** contra el adaptador en memoria (módulo `memory`);
//! - **solo si `TEST_DATABASE_URL` está definida** contra PostgreSQL (módulo
//!   `postgres`), cada prueba en un esquema temporal propio. Sin la variable,
//!   cada prueba se omite con un mensaje por stderr (visible con
//!   `cargo test -- --nocapture`) y pasa en vacío.
//! - las pruebas exclusivas de PostgreSQL (esquema, migraciones, índices,
//!   restricciones y trigger) están en el módulo `postgres_only`.
//!
//! Ejemplo: `TEST_DATABASE_URL=postgres://usuario:clave@localhost/idp_test
//! cargo test --test audit_storage_contract`.

mod audit_storage_contract {
	pub mod alerts_contract;
	pub mod backends;
	pub mod blocks_contract;
	pub mod contract;
	pub mod postgres_only;
	pub mod support;
}

use audit_storage_contract::backends::{MemoryBackend, PgBackend};
use audit_storage_contract::{alerts_contract, blocks_contract, contract};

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
	an_event_round_trips_with_every_field,
	optional_fields_round_trip_as_absent,
	a_duplicate_source_event_is_stored_once_and_not_modified,
	a_duplicate_within_one_transaction_is_ignored,
	dropping_a_transaction_discards_event_and_idempotency_record,
	the_idempotency_mark_is_per_subscriber_and_event_and_persists,
	search_orders_newest_first_then_latest_inserted,
	each_filter_selects_only_matching_events,
	combined_filters_require_all_and_the_range_is_inclusive,
	pages_hold_one_hundred_events_and_report_more,
	exactly_one_page_has_no_more,
	retention_removes_events_stored_90_days_ago_and_keeps_89,
	a_dropped_purge_removes_nothing,
	two_concurrent_inserts_of_one_source_event_leave_one,
	queries_do_not_wait_for_open_writers,
);

/// Igual, para los puertos de alertas y detección (`Stores`).
macro_rules! alert_contract_tests {
	($($name:ident),+ $(,)?) => {
		mod alerts_memory {
			use super::*;
			$(
				#[tokio::test(flavor = "multi_thread")]
				async fn $name() {
					let backend = MemoryBackend::new();
					alerts_contract::$name(&backend.stores()).await;
				}
			)+
		}
		mod alerts_postgres {
			use super::*;
			$(
				#[tokio::test(flavor = "multi_thread")]
				async fn $name() {
					let Some(backend) = PgBackend::connect_or_skip(stringify!($name)).await else {
						return;
					};
					alerts_contract::$name(&backend.stores()).await;
				}
			)+
		}
	};
}

alert_contract_tests!(
	alerts_round_trip_with_every_field_of_each_shape,
	the_latest_alert_is_per_type_and_subject,
	a_dropped_transaction_discards_its_alerts,
	alerts_are_ordered_newest_first_then_latest_created,
	each_alert_filter_selects_only_matching_alerts,
	alert_filters_combine_and_the_range_is_inclusive,
	alert_pages_hold_one_hundred_and_report_more,
	window_counts_use_known_account_and_ip_inside_the_window,
	window_counts_see_the_events_of_their_own_transaction,
	window_counts_ignore_other_origins_and_unselected_types,
	detection_through_the_subscriber_creates_deduplicates_and_is_idempotent,
	concurrent_evaluations_of_one_subject_create_a_single_alert,
);

/// Igual, para los bloqueos de IP y las entregas al webhook (T-03).
macro_rules! block_contract_tests {
	($($name:ident),+ $(,)?) => {
		mod blocks_memory {
			use super::*;
			$(
				#[tokio::test(flavor = "multi_thread")]
				async fn $name() {
					let backend = MemoryBackend::new();
					blocks_contract::$name(&backend.stores()).await;
				}
			)+
		}
		mod blocks_postgres {
			use super::*;
			$(
				#[tokio::test(flavor = "multi_thread")]
				async fn $name() {
					let Some(backend) = PgBackend::connect_or_skip(stringify!($name)).await else {
						return;
					};
					blocks_contract::$name(&backend.stores()).await;
				}
			)+
		}
	};
}

block_contract_tests!(
	a_detection_blocks_the_ip_for_one_hour_and_nothing_else_does,
	a_new_alert_restarts_the_active_block,
	an_elapsed_block_is_closed_as_expired_and_a_new_one_starts,
	a_dropped_transaction_discards_the_alert_and_its_block,
	active_for_sees_only_the_current_block,
	block_listing_filters_orders_and_pages,
	unblocking_ends_the_block_and_a_second_unblock_is_not_found,
	concurrent_unblocks_end_the_block_once,
	no_webhook_configured_creates_no_delivery,
	a_configured_webhook_leaves_one_pending_delivery_with_the_alert,
	claiming_leases_each_delivery_to_one_runner,
	failures_back_off_from_one_second_to_five_minutes_without_limit,
	a_confirmed_delivery_is_never_sent_again,
);
