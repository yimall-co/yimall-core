//! Piezas compartidas por los casos de uso del registro.

use std::fmt;
use std::net::IpAddr;

use super::ports::{DomainEvent, EventPublisher, JwksFetcher, SecretHasher, Transaction};
use super::published_events::outbox_message;
use crate::client_registry::domain::{
	Client, ClientId, ClientMetadata, RegistrationRateLimit, TokenHash,
};
use crate::shared_kernel::{DomainError, Timestamp};

/// Marcador para mostrar en `Debug` que un campo lleva una credencial sin
/// imprimirla (NFR-003): los comandos reciben tokens y secretos en claro y
/// no deben dejarlos en un registro de operación.
pub(super) struct Redacted;

impl fmt::Debug for Redacted {
	fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
		f.write_str("<redacted>")
	}
}

/// Error de autenticación genérico: no revela si el cliente existe (FR-067).
pub(super) fn invalid_token() -> DomainError {
	DomainError::unauthenticated("invalid_token")
}

/// Hash del token Bearer presentado; sin token no hay autenticación
/// (FR-067).
pub(super) fn bearer_hash(
	hasher: &dyn SecretHasher,
	bearer_token: Option<&str>,
) -> Result<TokenHash, DomainError> {
	let token = bearer_token.ok_or_else(invalid_token)?;
	hasher.hash_token(token)
}

/// Límite de registros por IP (BR-005, FR-053): cuenta los registros
/// completados en la ventana.
pub(super) async fn check_rate_limit(
	tx: &mut dyn Transaction,
	limit: &RegistrationRateLimit,
	ip: IpAddr,
	now: Timestamp,
) -> Result<(), DomainError> {
	let since = now.plus_secs(-limit.window_secs());
	let completed = tx
		.registration_attempts()
		.completed_since(ip, since)
		.await?;
	limit.check(&completed, now)
}

/// Carga el cliente y comprueba que el token es su registration access token
/// vigente (FR-067, FR-068, FR-069). Un `client_id` mal formado o
/// inexistente es indistinguible de un token inválido.
pub(super) async fn authorize_client(
	tx: &mut dyn Transaction,
	raw_client_id: &str,
	token: &TokenHash,
) -> Result<Client, DomainError> {
	let id = ClientId::parse(raw_client_id).map_err(|_| invalid_token())?;
	let client = tx.clients().get(&id).await?.ok_or_else(invalid_token)?;
	client.authorize_registration(token)?;
	Ok(client)
}

/// Comprueba que el `jwks_uri` de los metadatos es accesible y publica un
/// JWK Set válido (FR-092). Cualquier fallo es `invalid_client_metadata`.
pub(super) async fn verify_jwks_uri(
	fetcher: &dyn JwksFetcher,
	metadata: &ClientMetadata,
) -> Result<(), DomainError> {
	let Some(uri) = metadata.jwks_uri() else {
		return Ok(());
	};
	match fetcher.fetch(uri).await {
		Ok(_) => Ok(()),
		Err(error @ DomainError::InvalidArgument { .. }) => Err(error),
		Err(_) => Err(DomainError::invalid_client_metadata(
			"FR-092: el jwks_uri no es accesible",
		)),
	}
}

/// Anota en la auditoría, dentro de la transacción, un evento por cada hecho
/// (FR-087, FR-088) y encola en el *outbox* los que BR-023 manda publicar
/// (FR-102).
pub(super) async fn record_audit(
	tx: &mut dyn Transaction,
	events: &[DomainEvent],
) -> Result<(), DomainError> {
	for event in events {
		let event = event.audit_event();
		let message = outbox_message(&event);
		tx.audit().append(event).await?;
		if let Some(message) = message {
			tx.outbox().enqueue(message).await?;
		}
	}
	Ok(())
}

/// Publica los eventos después de confirmar la transacción.
pub(super) fn publish_after_commit(publisher: &dyn EventPublisher, events: &[DomainEvent]) {
	if !events.is_empty() {
		publisher.publish(events);
	}
}

/// Carga el cliente que el administrador quiere cambiar o consultar. Un
/// `client_id` mal formado o inexistente es `NotFound` (D-11): a diferencia
/// de la RFC 7592, quien llama ya está autenticado como administrador.
pub(super) async fn load_client(
	tx: &mut dyn Transaction,
	raw_client_id: &str,
) -> Result<Client, DomainError> {
	let id = parse_client_id(raw_client_id)?;
	tx.clients()
		.get(&id)
		.await?
		.ok_or_else(|| DomainError::not_found("el cliente no existe"))
}

/// `client_id` recibido del administrador o de otro contexto; mal formado es
/// `NotFound` (D-11).
pub(super) fn parse_client_id(raw_client_id: &str) -> Result<ClientId, DomainError> {
	ClientId::parse(raw_client_id).map_err(|_| DomainError::not_found("el cliente no existe"))
}
