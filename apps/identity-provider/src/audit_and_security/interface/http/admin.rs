//! Handlers de la API de administración (US-002). Pasan el valor crudo de
//! `Authorization` al caso de uso, que autentica antes de cualquier efecto
//! (FR-008).

use axum::Json;
use axum::extract::{Path, Query, State};
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::{IntoResponse, Response};

use super::error::ApiError;
use super::state::AuditHttpState;
use super::views;
use crate::audit_and_security::application::{
	RawAlertFilters, RawAuditFilters, RawEventFilters, RawIpBlockFilters,
};

/// Valor crudo de `Authorization`; un valor que no es texto cuenta como
/// credencial inválida (cadena vacía).
fn raw_authorization(headers: &HeaderMap) -> Option<String> {
	headers
		.get(header::AUTHORIZATION)
		.map(|value| value.to_str().unwrap_or("").to_owned())
}

/// Los parámetros de la consulta, sin validar. `Vec` de pares no falla al
/// extraerse, de modo que la autenticación (401) precede siempre a la
/// validación de filtros (400). Un parámetro repetido cuenta con su primer
/// valor; los desconocidos se ignoran.
fn raw_filters(pairs: Vec<(String, String)>) -> RawEventFilters {
	let mut filters = RawEventFilters::default();
	for (name, value) in pairs {
		let slot = match name.as_str() {
			"context" => &mut filters.context,
			"sub" => &mut filters.sub,
			"client_id" => &mut filters.client_id,
			"event_type" => &mut filters.event_type,
			"from" => &mut filters.from,
			"to" => &mut filters.to,
			"page" => &mut filters.page,
			_ => continue,
		};
		slot.get_or_insert(value);
	}
	filters
}

/// `GET /admin/security-events` → 200 `{"events": [...], "page": …}`.
pub(super) async fn list_security_events(
	State(state): State<AuditHttpState>,
	headers: HeaderMap,
	query: Result<Query<Vec<(String, String)>>, axum::extract::rejection::QueryRejection>,
) -> Result<Response, ApiError> {
	let authorization = raw_authorization(&headers);
	// Una cadena de consulta ilegible equivale a un filtro inválido.
	let filters = match query {
		Ok(Query(pairs)) => raw_filters(pairs),
		Err(_) => RawEventFilters {
			page: Some(String::new()),
			..RawEventFilters::default()
		},
	};
	let queried = state
		.query_events
		.handle(authorization.as_deref(), &filters)
		.await?;
	Ok(Json(views::page(&queried)).into_response())
}

/// Filtros de alertas sin validar; mismas reglas que [`raw_filters`]
/// (primer valor de un parámetro repetido; los desconocidos se ignoran).
fn raw_alert_filters(pairs: Vec<(String, String)>) -> RawAlertFilters {
	let mut filters = RawAlertFilters::default();
	for (name, value) in pairs {
		let slot = match name.as_str() {
			"type" => &mut filters.detection_type,
			"sub" => &mut filters.sub,
			"ip" => &mut filters.ip,
			"client_id" => &mut filters.client_id,
			"from" => &mut filters.from,
			"to" => &mut filters.to,
			"page" => &mut filters.page,
			_ => continue,
		};
		slot.get_or_insert(value);
	}
	filters
}

/// `GET /admin/alerts` → 200 `{"alerts": [...], "page": …}`.
pub(super) async fn list_alerts(
	State(state): State<AuditHttpState>,
	headers: HeaderMap,
	query: Result<Query<Vec<(String, String)>>, axum::extract::rejection::QueryRejection>,
) -> Result<Response, ApiError> {
	let authorization = raw_authorization(&headers);
	let filters = match query {
		Ok(Query(pairs)) => raw_alert_filters(pairs),
		Err(_) => RawAlertFilters {
			page: Some(String::new()),
			..RawAlertFilters::default()
		},
	};
	let queried = state
		.query_alerts
		.handle(authorization.as_deref(), &filters)
		.await?;
	Ok(Json(views::alerts_page(&queried)).into_response())
}

/// Filtros de la auditoría propia sin validar; mismas reglas que
/// [`raw_filters`] (primer valor de un parámetro repetido; los desconocidos
/// se ignoran).
fn raw_audit_filters(pairs: Vec<(String, String)>) -> RawAuditFilters {
	let mut filters = RawAuditFilters::default();
	for (name, value) in pairs {
		let slot = match name.as_str() {
			"type" => &mut filters.kind,
			"client_id" => &mut filters.client_id,
			"ip" => &mut filters.ip,
			"from" => &mut filters.from,
			"to" => &mut filters.to,
			"page" => &mut filters.page,
			_ => continue,
		};
		slot.get_or_insert(value);
	}
	filters
}

/// `GET /admin/audit-events` → 200 `{"events": [...], "page": …}` (FR-085).
/// La consulta queda auditada (FR-086).
pub(super) async fn list_audit_events(
	State(state): State<AuditHttpState>,
	headers: HeaderMap,
	query: Result<Query<Vec<(String, String)>>, axum::extract::rejection::QueryRejection>,
) -> Result<Response, ApiError> {
	let authorization = raw_authorization(&headers);
	let filters = match query {
		Ok(Query(pairs)) => raw_audit_filters(pairs),
		Err(_) => RawAuditFilters {
			page: Some(String::new()),
			..RawAuditFilters::default()
		},
	};
	let queried = state
		.query_audit
		.handle(authorization.as_deref(), &filters)
		.await?;
	Ok(Json(views::audit_page(&queried)).into_response())
}

/// Filtros de bloqueos sin validar; mismas reglas que [`raw_filters`].
fn raw_ip_block_filters(pairs: Vec<(String, String)>) -> RawIpBlockFilters {
	let mut filters = RawIpBlockFilters::default();
	for (name, value) in pairs {
		let slot = match name.as_str() {
			"ip" => &mut filters.ip,
			"status" => &mut filters.status,
			"page" => &mut filters.page,
			_ => continue,
		};
		slot.get_or_insert(value);
	}
	filters
}

/// `GET /admin/ip-blocks` → 200 `{"blocks": [...], "page": …}` (FR-026).
pub(super) async fn list_ip_blocks(
	State(state): State<AuditHttpState>,
	headers: HeaderMap,
	query: Result<Query<Vec<(String, String)>>, axum::extract::rejection::QueryRejection>,
) -> Result<Response, ApiError> {
	let authorization = raw_authorization(&headers);
	let filters = match query {
		Ok(Query(pairs)) => raw_ip_block_filters(pairs),
		Err(_) => RawIpBlockFilters {
			page: Some(String::new()),
			..RawIpBlockFilters::default()
		},
	};
	let queried = state
		.list_ip_blocks
		.handle(authorization.as_deref(), &filters)
		.await?;
	Ok(Json(views::ip_blocks_page(&queried)).into_response())
}

/// `POST /admin/ip-blocks/{ip}/unblock` → 204, o 404 `not_found` (FR-027).
pub(super) async fn unblock_ip(
	State(state): State<AuditHttpState>,
	headers: HeaderMap,
	Path(ip): Path<String>,
) -> Result<Response, ApiError> {
	let authorization = raw_authorization(&headers);
	state
		.unblock_ip
		.handle(authorization.as_deref(), &ip)
		.await?;
	Ok(StatusCode::NO_CONTENT.into_response())
}

/// `GET /admin/streams/{client_id}` → 200 con la configuración y el estado
/// del stream, o 404 `not_found` (FR-047).
pub(super) async fn get_stream(
	State(state): State<AuditHttpState>,
	headers: HeaderMap,
	Path(client_id): Path<String>,
) -> Result<Response, ApiError> {
	let authorization = raw_authorization(&headers);
	let stream = state
		.query_stream
		.handle(authorization.as_deref(), &client_id)
		.await?;
	Ok(Json(views::stream(&stream, state.transmitter.as_deref(), true)).into_response())
}

/// `POST /admin/streams/{client_id}/disable` → 204, o 404 `not_found`
/// (FR-048).
pub(super) async fn disable_stream(
	State(state): State<AuditHttpState>,
	headers: HeaderMap,
	Path(client_id): Path<String>,
) -> Result<Response, ApiError> {
	let authorization = raw_authorization(&headers);
	state
		.disable_stream
		.handle(authorization.as_deref(), &client_id)
		.await?;
	Ok(StatusCode::NO_CONTENT.into_response())
}
