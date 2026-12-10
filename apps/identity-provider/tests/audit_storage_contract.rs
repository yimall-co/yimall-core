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
	pub mod audit_contract;
	pub mod backends;
	pub mod blocks_contract;
	pub mod contract;
	pub mod postgres_only;
	pub mod sets_contract;
	pub mod streams_contract;
	pub mod support;
}

use audit_storage_contract::backends::{MemoryBackend, PgBackend};
use audit_storage_contract::{
	alerts_contract, audit_contract, blocks_contract, contract, sets_contract, streams_contract,
};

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

/// Igual, para los streams SSF y su ciclo de vida (T-04).
macro_rules! stream_contract_tests {
	($($name:ident),+ $(,)?) => {
		mod streams_memory {
			use super::*;
			$(
				#[tokio::test(flavor = "multi_thread")]
				async fn $name() {
					let backend = MemoryBackend::new();
					streams_contract::$name(&backend.stores()).await;
				}
			)+
		}
		mod streams_postgres {
			use super::*;
			$(
				#[tokio::test(flavor = "multi_thread")]
				async fn $name() {
					let Some(backend) = PgBackend::connect_or_skip(stringify!($name)).await else {
						return;
					};
					streams_contract::$name(&backend.stores()).await;
				}
			)+
		}
	};
}

stream_contract_tests!(
	streams_round_trip_with_every_field,
	a_second_stream_for_one_client_is_not_inserted,
	saved_changes_persist_configuration_and_status,
	a_dropped_transaction_discards_stream_changes,
	deleting_removes_the_stream_and_reports_whether_it_existed,
	saving_an_unknown_stream_fails,
	concurrent_creates_leave_a_single_stream,
	locking_waits_for_the_open_transaction_and_sees_its_result,
	the_lifecycle_subscriber_applies_notices_on_stored_streams,
);

/// Igual, para los SETs pendientes, los `client_id` por cuenta y la lectura
/// por correlación (T-05).
macro_rules! set_contract_tests {
	($($name:ident),+ $(,)?) => {
		mod sets_memory {
			use super::*;
			$(
				#[tokio::test(flavor = "multi_thread")]
				async fn $name() {
					let backend = MemoryBackend::new();
					sets_contract::$name(&backend.stores()).await;
				}
			)+
		}
		mod sets_postgres {
			use super::*;
			$(
				#[tokio::test(flavor = "multi_thread")]
				async fn $name() {
					let Some(backend) = PgBackend::connect_or_skip(stringify!($name)).await else {
						return;
					};
					sets_contract::$name(&backend.stores()).await;
				}
			)+
		}
	};
}

set_contract_tests!(
	a_pending_set_round_trips_with_every_field,
	a_duplicate_jti_is_rejected,
	a_dropped_transaction_discards_its_sets,
	saved_outcomes_persist_signature_retries_and_resolution,
	claiming_leases_each_unsigned_set_to_one_runner,
	deliverable_sets_are_signed_pending_and_oldest_first,
	removing_a_stream_clients_sets_deletes_them_and_counts_the_pending,
	account_clients_accumulate_without_duplicates_and_are_forgotten,
	a_dropped_transaction_discards_account_clients,
	correlation_finds_events_by_origin_type_and_id_including_the_own_transaction,
	a_signal_goes_from_the_subscriber_to_a_signed_pending_set,
	concurrent_claims_never_share_a_set,
	push_delivery_state_persists,
	claiming_push_leases_signed_sets_of_enabled_push_streams,
	concurrent_push_claims_never_share_a_set,
	poll_expiry_lists_signed_pending_sets_of_poll_streams,
);

/// Igual, para la auditoría propia (T-07).
macro_rules! audit_contract_tests {
	($($name:ident),+ $(,)?) => {
		mod audit_memory {
			use super::*;
			$(
				#[tokio::test(flavor = "multi_thread")]
				async fn $name() {
					let backend = MemoryBackend::new();
					audit_contract::$name(&backend.stores()).await;
				}
			)+
		}
		mod audit_postgres {
			use super::*;
			$(
				#[tokio::test(flavor = "multi_thread")]
				async fn $name() {
					let Some(backend) = PgBackend::connect_or_skip(stringify!($name)).await else {
						return;
					};
					audit_contract::$name(&backend.stores()).await;
				}
			)+
		}
	};
}

audit_contract_tests!(
	audit_events_round_trip_with_every_shape,
	every_audit_kind_can_be_stored_and_read_back,
	audit_events_are_ordered_newest_first_then_latest_registered,
	each_audit_filter_selects_only_matching_events,
	audit_filters_combine_and_the_range_is_inclusive,
	audit_pages_hold_one_hundred_and_report_more,
	a_transactional_event_commits_or_drops_with_its_fact,
	a_detection_audits_the_alert_and_the_block_in_its_transaction,
	a_new_alert_over_an_elapsed_block_audits_the_expiry_and_the_new_block,
	unblocking_audits_the_administrator_and_a_second_unblock_does_not,
	the_expiry_pass_closes_elapsed_blocks_and_audits_each_once,
	the_expiry_pass_respects_its_batch_limit,
	concurrent_unblock_and_expiry_leave_a_single_end_event,
);
