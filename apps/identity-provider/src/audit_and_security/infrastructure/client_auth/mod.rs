//! Autenticación y elegibilidad **provisionales** del cliente receptor de
//! streams (decisión 14). Solo cuentan mientras `authorization` está
//! deshabilitado: habilitado, los sustituyen
//! [`super::authorization_acl`] (introspección, FR-037) y
//! [`super::client_registry_acl`] (BR-012).

use std::collections::HashSet;
use std::fmt;

use async_trait::async_trait;
use sha2::{Digest, Sha256};

use crate::audit_and_security::application::ports::{
	ClientAuthError, ClientAuthenticator, ClientEligibility, ClientIdentity, EligibilityError,
};
use crate::audit_and_security::domain::ClientId;
use crate::shared_kernel::{bearer_token, constant_time_eq};

/// Adaptador provisional de [`ClientAuthenticator`]: una tabla fija
/// `token → client_id` tomada de la configuración. Cada token configurado
/// equivale a un access token activo con el scope `ssf.manage`.
///
/// **Desviación documentada de FR-037 y FR-083.** No hay introspección: este
/// adaptador nunca produce `Forbidden` ni `Unavailable` (el puerto los
/// modela); todo fallo es `Unauthenticated`. Compara el SHA-256 del token
/// presentado con los configurados en tiempo constante, recorriéndolos todos.
/// **Sin clientes configurados deniega todo.**
pub struct StaticClientAuthenticator {
	clients: Vec<(Vec<u8>, ClientId)>,
}

impl StaticClientAuthenticator {
	/// Ignora las entradas con token vacío.
	pub fn new(entries: impl IntoIterator<Item = (String, ClientId)>) -> Self {
		let clients = entries
			.into_iter()
			.filter(|(token, _)| !token.is_empty())
			.map(|(token, client_id)| (digest(&token), client_id))
			.collect();
		Self { clients }
	}

	/// Sin ningún cliente: todo se deniega.
	pub fn closed() -> Self {
		Self::new([])
	}
}

fn digest(token: &str) -> Vec<u8> {
	Sha256::digest(token.as_bytes()).as_slice().to_vec()
}

#[async_trait]
impl ClientAuthenticator for StaticClientAuthenticator {
	async fn authenticate(
		&self,
		authorization: Option<&str>,
	) -> Result<ClientIdentity, ClientAuthError> {
		let denied = ClientAuthError::Unauthenticated;
		let presented = digest(authorization.and_then(bearer_token).ok_or(denied)?);
		// Se recorren todos para no revelar por el tiempo cuál coincidió.
		let mut found: Option<&ClientId> = None;
		for (expected, client_id) in &self.clients {
			if constant_time_eq(&presented, expected) {
				found = Some(client_id);
			}
		}
		found
			.map(|client_id| ClientIdentity::new(client_id.clone()))
			.ok_or(denied)
	}
}

/// No imprime tokens ni hashes.
impl fmt::Debug for StaticClientAuthenticator {
	fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
		f.debug_struct("StaticClientAuthenticator")
			.field("clients", &self.clients.len())
			.finish()
	}
}

/// Adaptador provisional de [`ClientEligibility`]: lista fija de clientes
/// elegibles (confidenciales, activos, `propio` o `tercero`) decidida por la
/// configuración, en lugar de consultar a `client-registry` (que no se
/// modifica, decisión 2). **Sin lista, ningún cliente es elegible.** Nunca
/// produce `Unavailable`.
#[derive(Debug, Clone, Default)]
pub struct StaticClientEligibility {
	eligible: HashSet<String>,
}

impl StaticClientEligibility {
	pub fn new<'a>(clients: impl IntoIterator<Item = &'a ClientId>) -> Self {
		Self {
			eligible: clients
				.into_iter()
				.map(|client| client.as_str().to_owned())
				.collect(),
		}
	}
}

#[async_trait]
impl ClientEligibility for StaticClientEligibility {
	async fn check(&self, client_id: &ClientId) -> Result<(), EligibilityError> {
		if self.eligible.contains(client_id.as_str()) {
			Ok(())
		} else {
			Err(EligibilityError::Ineligible)
		}
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	fn client(raw: &str) -> ClientId {
		ClientId::parse(raw).unwrap()
	}

	fn authenticator() -> StaticClientAuthenticator {
		StaticClientAuthenticator::new([
			("token-fletes-0123456789".to_owned(), client("app-fletes")),
			("token-rutas-0123456789".to_owned(), client("app-rutas")),
		])
	}

	// el token identifica al cliente (esquema insensible a mayúsculas)
	#[tokio::test]
	async fn each_token_authenticates_its_own_client() {
		let acl = authenticator();
		for (scheme, token, expected) in [
			("Bearer", "token-fletes-0123456789", "app-fletes"),
			("bearer", "token-rutas-0123456789", "app-rutas"),
		] {
			let identity = acl
				.authenticate(Some(&format!("{scheme} {token}")))
				.await
				.unwrap();
			assert_eq!(identity.client_id().as_str(), expected);
		}
	}

	// FR-037 (desviación): todo lo demás es `Unauthenticated`
	#[tokio::test]
	async fn anything_else_is_unauthenticated() {
		let acl = authenticator();
		for header in [
			None,
			Some(""),
			Some("Bearer "),
			Some("Bearer otro"),
			Some("Basic token-fletes-0123456789"),
			Some("token-fletes-0123456789"),
			Some("Bearer token-fletes-0123456789x"),
		] {
			assert_eq!(
				acl.authenticate(header).await,
				Err(ClientAuthError::Unauthenticated),
				"{header:?}"
			);
		}
	}

	#[tokio::test]
	async fn without_clients_or_with_an_empty_token_everything_is_denied() {
		for acl in [
			StaticClientAuthenticator::closed(),
			StaticClientAuthenticator::new([(String::new(), client("app-fletes"))]),
		] {
			for header in [None, Some("Bearer "), Some("Bearer x")] {
				assert_eq!(
					acl.authenticate(header).await,
					Err(ClientAuthError::Unauthenticated)
				);
			}
		}
	}

	// NFR-005: el `Debug` no revela los tokens
	#[test]
	fn debug_does_not_reveal_the_tokens() {
		let rendered = format!("{:?}", authenticator());
		assert!(!rendered.contains("token-"), "{rendered}");
	}

	// BR-012: solo los configurados son elegibles
	#[tokio::test]
	async fn only_configured_clients_are_eligible() {
		let fletes = client("app-fletes");
		let eligibility = StaticClientEligibility::new([&fletes]);
		assert_eq!(eligibility.check(&fletes).await, Ok(()));
		assert_eq!(
			eligibility.check(&client("app-rutas")).await,
			Err(EligibilityError::Ineligible)
		);
		assert_eq!(
			StaticClientEligibility::default().check(&fletes).await,
			Err(EligibilityError::Ineligible)
		);
	}
}
