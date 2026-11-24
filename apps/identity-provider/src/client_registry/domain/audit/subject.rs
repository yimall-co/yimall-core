//! Sujeto afectado por un evento de auditoría.

use crate::client_registry::domain::client::ClientId;
use crate::client_registry::domain::initial_access_token::InitialAccessTokenId;

/// A quién afecta el evento: un cliente o un initial access token (FR-089).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum AuditSubject {
	Client(ClientId),
	InitialAccessToken(InitialAccessTokenId),
}

impl AuditSubject {
	/// Nombre estable del tipo de sujeto.
	pub fn kind(&self) -> &'static str {
		match self {
			Self::Client(_) => "client",
			Self::InitialAccessToken(_) => "initial_access_token",
		}
	}

	/// El `client_id` o el id del initial access token.
	pub fn id(&self) -> &str {
		match self {
			Self::Client(id) => id.as_str(),
			Self::InitialAccessToken(id) => id.as_str(),
		}
	}
}

#[cfg(test)]
mod tests {
	use super::*;
	use crate::client_registry::domain::client::test_support::client_id;

	// FR-089: el sujeto es el client_id o el id del initial access token
	#[test]
	fn a_subject_names_its_kind_and_identifier() {
		let client = AuditSubject::Client(client_id());
		assert_eq!(client.kind(), "client");
		assert_eq!(client.id(), client_id().as_str());

		let token =
			AuditSubject::InitialAccessToken(InitialAccessTokenId::parse("iat-0042").unwrap());
		assert_eq!(token.kind(), "initial_access_token");
		assert_eq!(token.id(), "iat-0042");
	}
}
