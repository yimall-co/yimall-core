//! Lectura de la solicitud: cabecera `Authorization`, IP del socket y
//! traducción de los errores del dominio.

use std::net::{IpAddr, SocketAddr};

use axum::http::{HeaderMap, header};

use super::error::{ApiError, Surface};
use crate::shared_kernel::{DomainError, bearer_token};

/// Token Bearer de un endpoint de registro (RFC 7591/7592).
///
/// Sin cabecera → `None`. Una cabecera presente pero que no es un Bearer
/// bien formado se entrega como token vacío, que nunca es válido: así un
/// `Authorization` mal formado es 401 y no degrada en silencio a un
/// registro abierto.
pub(super) fn registration_bearer(headers: &HeaderMap) -> Option<String> {
	headers.get(header::AUTHORIZATION).map(|value| {
		value
			.to_str()
			.ok()
			.and_then(bearer_token)
			.unwrap_or("")
			.to_owned()
	})
}

/// Valor crudo de `Authorization` para la API de administración (FR-070);
/// un valor que no es texto visible se entrega vacío (se deniega).
pub(super) fn raw_authorization(headers: &HeaderMap) -> Option<String> {
	headers
		.get(header::AUTHORIZATION)
		.map(|value| value.to_str().unwrap_or("").to_owned())
}

/// IP del cliente: la del socket (D-21). Una IPv4 mapeada en IPv6 cuenta
/// como la IPv4, para no duplicar el límite por IP en un socket de doble pila.
pub(super) fn client_ip(addr: SocketAddr) -> IpAddr {
	addr.ip().to_canonical()
}

/// Traduce un error del dominio a la respuesta de la superficie dada.
pub(super) fn api_error(surface: Surface) -> impl FnOnce(DomainError) -> ApiError {
	move |error| ApiError::domain(error, surface)
}
