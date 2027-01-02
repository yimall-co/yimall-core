//! La IP del cliente (FR-088 a FR-090, BR-029), resuelta en un solo punto
//! para todos los contextos: la capa envuelve la aplicación entera y deja en
//! `ConnectInfo` la dirección que usan los límites, los bloqueos y la
//! auditoría. Ningún contexto lee la cabecera.

use std::net::{IpAddr, SocketAddr};
use std::sync::Arc;

use axum::extract::{ConnectInfo, Request, State};
use axum::http::HeaderMap;
use axum::middleware::Next;
use axum::response::Response;

use crate::audit_and_security::domain::TrustedProxies;

/// Cabecera acordada. El proxy la **sobrescribe** con la IP que ve.
pub const CLIENT_IP_HEADER: &str = "x-forwarded-for";

/// Middleware (`axum::middleware::from_fn_with_state`) de toda la aplicación.
///
/// Una conexión de un proxy de confianza sin una IP válida queda **sin**
/// `ConnectInfo`: usar la del proxy haría compartir límites y bloqueos a todos
/// los usuarios (FR-090).
pub async fn resolve_client_ip(
	State(proxies): State<Arc<TrustedProxies>>,
	mut request: Request,
	next: Next,
) -> Response {
	let peer = request
		.extensions()
		.get::<ConnectInfo<SocketAddr>>()
		.map(|ConnectInfo(addr)| *addr);
	if let Some(peer) = peer
		&& proxies.trusts(peer.ip())
	{
		match forwarded_ip(request.headers()) {
			// El puerto del cliente no se conoce.
			Some(ip) => {
				request
					.extensions_mut()
					.insert(ConnectInfo(SocketAddr::new(ip, 0)));
			}
			None => {
				request.extensions_mut().remove::<ConnectInfo<SocketAddr>>();
				eprintln!(
					"audit-and-security: un proxy de confianza no indicó una IP de cliente válida"
				);
			}
		}
	}
	next.run(request).await
}

/// Exactamente una IP en una sola cabecera: una lista indica que el proxy no
/// la sobrescribió, y parte de ella la pudo escribir el cliente.
fn forwarded_ip(headers: &HeaderMap) -> Option<IpAddr> {
	let mut values = headers.get_all(CLIENT_IP_HEADER).iter();
	let value = values.next()?;
	if values.next().is_some() {
		return None;
	}
	let ip: IpAddr = value.to_str().ok()?.trim().parse().ok()?;
	Some(ip.to_canonical())
}
