//! DTOs de lectura: copias planas del estado, sin secretos.

use crate::client_registry::domain::{
	AuditEvent, Client, ClientId, ClientMetadata, ClientStatus, EncryptionAlgorithms,
	OptionalSigningAlg, RegistrationOrigin, TrustLevel,
};
use crate::shared_kernel::Timestamp;

/// Fila de la lista de clientes (FR-073).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClientSummary {
	pub client_id: ClientId,
	pub client_name: Option<String>,
	pub status: ClientStatus,
	pub trust_level: TrustLevel,
	pub origin: RegistrationOrigin,
	pub registered_at: Timestamp,
}

impl ClientSummary {
	pub fn from_client(client: &Client) -> Self {
		Self {
			client_id: client.id().clone(),
			client_name: client.metadata().client_name().map(str::to_owned),
			status: client.status(),
			trust_level: client.trust_level(),
			origin: client.origin(),
			registered_at: client.issued_at(),
		}
	}
}

/// Detalle de un cliente (FR-074). Sin `client_secret` ni hashes
/// (NFR-002): el DTO no tiene dónde llevarlos.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClientDetail {
	pub client_id: ClientId,
	pub status: ClientStatus,
	pub trust_level: TrustLevel,
	pub origin: RegistrationOrigin,
	pub registered_at: Timestamp,
	/// Los tokens emitidos hasta este instante están revocados (BR-012 de
	/// `authorization`). Solo para contextos internos.
	pub tokens_invalid_before: Option<Timestamp>,
	pub metadata: ClientMetadataView,
}

impl ClientDetail {
	pub fn from_client(client: &Client) -> Self {
		Self {
			client_id: client.id().clone(),
			status: client.status(),
			trust_level: client.trust_level(),
			origin: client.origin(),
			registered_at: client.issued_at(),
			tokens_invalid_before: client.tokens_invalid_before(),
			metadata: ClientMetadataView::from_metadata(client.metadata()),
		}
	}
}

/// Par `alg` + `enc` de cifrado de un metadato OIDC.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EncryptionView {
	pub alg: String,
	pub enc: String,
}

impl EncryptionView {
	fn from_algorithms(algorithms: &EncryptionAlgorithms) -> Self {
		Self {
			alg: algorithms.alg().to_owned(),
			enc: algorithms.enc().to_owned(),
		}
	}
}

/// Metadatos registrados del cliente con los nombres y valores del
/// protocolo (RFC 7591 y OIDC), como texto plano.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClientMetadataView {
	pub redirect_uris: Vec<String>,
	pub grant_types: Vec<String>,
	pub response_types: Vec<String>,
	pub token_endpoint_auth_method: String,
	pub token_endpoint_auth_signing_alg: Option<String>,
	/// Scopes efectivos separados por espacio (tras el recorte).
	pub scope: String,
	pub application_type: String,
	pub client_name: Option<String>,
	pub contacts: Vec<String>,
	pub software_id: Option<String>,
	pub software_version: Option<String>,
	pub logo_uri: Option<String>,
	pub client_uri: Option<String>,
	pub policy_uri: Option<String>,
	pub tos_uri: Option<String>,
	pub jwks: Option<serde_json::Value>,
	pub jwks_uri: Option<String>,
	pub id_token_signed_response_alg: String,
	pub id_token_encryption: Option<EncryptionView>,
	pub subject_type: String,
	pub sector_identifier_uri: Option<String>,
	pub userinfo_signed_response_alg: Option<String>,
	pub userinfo_encryption: Option<EncryptionView>,
	pub request_object_signing_alg: Option<String>,
	pub request_object_encryption: Option<EncryptionView>,
	pub request_uris: Vec<String>,
	pub post_logout_redirect_uris: Vec<String>,
}

impl ClientMetadataView {
	pub fn from_metadata(metadata: &ClientMetadata) -> Self {
		let optional_alg = |alg: Option<OptionalSigningAlg>| alg.map(|alg| alg.as_str().to_owned());
		Self {
			redirect_uris: metadata
				.redirect_uris()
				.iter()
				.map(|uri| uri.as_str().to_owned())
				.collect(),
			grant_types: metadata
				.grant_types()
				.iter()
				.map(|grant| grant.as_str().to_owned())
				.collect(),
			response_types: metadata
				.response_types()
				.iter()
				.map(|response| response.as_str().to_owned())
				.collect(),
			token_endpoint_auth_method: metadata.token_endpoint_auth_method().as_str().to_owned(),
			token_endpoint_auth_signing_alg: metadata
				.token_endpoint_auth_signing_alg()
				.map(|alg| alg.as_str().to_owned()),
			scope: metadata.scope().to_space_delimited(),
			application_type: metadata.application_type().as_str().to_owned(),
			client_name: metadata.client_name().map(str::to_owned),
			contacts: metadata.contacts().to_vec(),
			software_id: metadata.software_id().map(str::to_owned),
			software_version: metadata.software_version().map(str::to_owned),
			logo_uri: metadata.logo_uri().map(|url| url.as_str().to_owned()),
			client_uri: metadata.client_uri().map(|url| url.as_str().to_owned()),
			policy_uri: metadata.policy_uri().map(|url| url.as_str().to_owned()),
			tos_uri: metadata.tos_uri().map(|url| url.as_str().to_owned()),
			jwks: metadata.jwks().map(|jwks| jwks.as_value().clone()),
			jwks_uri: metadata.jwks_uri().map(|url| url.as_str().to_owned()),
			id_token_signed_response_alg: metadata
				.id_token_signed_response_alg()
				.as_str()
				.to_owned(),
			id_token_encryption: metadata
				.id_token_encryption()
				.map(EncryptionView::from_algorithms),
			subject_type: metadata.subject_type().as_str().to_owned(),
			sector_identifier_uri: metadata
				.sector_identifier_uri()
				.map(|url| url.as_str().to_owned()),
			userinfo_signed_response_alg: optional_alg(metadata.userinfo_signed_response_alg()),
			userinfo_encryption: metadata
				.userinfo_encryption()
				.map(EncryptionView::from_algorithms),
			request_object_signing_alg: optional_alg(metadata.request_object_signing_alg()),
			request_object_encryption: metadata
				.request_object_encryption()
				.map(EncryptionView::from_algorithms),
			request_uris: metadata
				.request_uris()
				.iter()
				.map(|url| url.as_str().to_owned())
				.collect(),
			post_logout_redirect_uris: metadata
				.post_logout_redirect_uris()
				.iter()
				.map(|uri| uri.as_str().to_owned())
				.collect(),
		}
	}
}

/// Evento de auditoría para la API de administración (FR-089, FR-091).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AuditEventView {
	pub event_type: String,
	pub occurred_at: Timestamp,
	/// `administrator`, `client` o `integrator`.
	pub actor_kind: String,
	/// `client_id` del actor cuando es el propio cliente.
	pub actor_client_id: Option<String>,
	/// `client` o `initial_access_token`.
	pub subject_kind: String,
	/// El `client_id` o el id del initial access token afectado.
	pub subject_id: String,
}

impl From<&AuditEvent> for AuditEventView {
	fn from(event: &AuditEvent) -> Self {
		Self {
			event_type: event.event_type().as_str().to_owned(),
			occurred_at: event.occurred_at(),
			actor_kind: event.actor_kind().to_owned(),
			actor_client_id: event.actor_client_id().map(|id| id.as_str().to_owned()),
			subject_kind: event.subject().kind().to_owned(),
			subject_id: event.subject().id().to_owned(),
		}
	}
}

#[cfg(test)]
mod tests {
	use super::*;
	use crate::client_registry::domain::client::test_support::{public_client, secret_client, ts};
	use crate::client_registry::domain::{
		Actor, AuditEvent, AuditEventType, AuditSubject, ClientStatus, InitialAccessTokenId,
		RegistrationOrigin, TrustLevel,
	};

	// FR-073: resumen con client_id, client_name, estado, nivel, origen y fecha
	#[test]
	fn fr073_the_summary_carries_the_listing_fields() {
		let mut client = secret_client();
		client.suspend(ts(2000), Actor::Administrator).unwrap();
		let summary = ClientSummary::from_client(&client);
		assert_eq!(summary.client_id, client.id().clone());
		assert_eq!(summary.client_name, None);
		assert_eq!(summary.status, ClientStatus::Suspended);
		assert_eq!(summary.trust_level, TrustLevel::ThirdParty);
		assert_eq!(summary.origin, RegistrationOrigin::Open);
		assert_eq!(summary.registered_at, ts(1000));
	}

	// FR-074: detalle con metadatos, estado, nivel y origen
	#[test]
	fn fr074_the_detail_carries_metadata_status_level_and_origin() {
		let client = secret_client();
		let detail = ClientDetail::from_client(&client);
		assert_eq!(detail.client_id, client.id().clone());
		assert_eq!(detail.status, ClientStatus::Active);
		assert_eq!(detail.trust_level, TrustLevel::ThirdParty);
		assert_eq!(detail.origin, RegistrationOrigin::Open);
		assert_eq!(detail.registered_at, ts(1000));
		let metadata = &detail.metadata;
		assert_eq!(
			metadata.redirect_uris,
			["https://panel.ejemplo.co/callback"]
		);
		assert_eq!(metadata.grant_types, ["authorization_code"]);
		assert_eq!(metadata.response_types, ["code"]);
		assert_eq!(metadata.token_endpoint_auth_method, "client_secret_basic");
		assert_eq!(metadata.application_type, "web");
		assert_eq!(metadata.id_token_signed_response_alg, "RS256");
		assert_eq!(metadata.subject_type, "public");
		for scope in ["openid", "profile", "email"] {
			assert!(metadata.scope.split(' ').any(|s| s == scope), "{scope}");
		}
		assert!(metadata.jwks.is_none() && metadata.jwks_uri.is_none());
	}

	#[test]
	fn the_detail_of_a_public_native_client_reflects_its_metadata() {
		let detail = ClientDetail::from_client(&public_client());
		assert_eq!(detail.metadata.token_endpoint_auth_method, "none");
		assert_eq!(detail.metadata.application_type, "native");
		assert_eq!(detail.metadata.redirect_uris, ["co.yimall.app:/callback"]);
	}

	// FR-074 / NFR-002: el detalle no incluye el secreto ni ningún hash
	#[test]
	fn nfr002_the_detail_never_includes_the_secret_or_any_hash() {
		let rendered = format!("{:?}", ClientDetail::from_client(&secret_client()));
		for forbidden in [
			"client_secret\"",
			"secret_hash",
			"token_hash",
			"redacted",
			"Hash",
		] {
			assert!(!rendered.contains(forbidden), "{forbidden} en {rendered}");
		}
	}

	// FR-089 / FR-091: tipo, instante, actor y sujeto del evento
	#[test]
	fn fr091_an_audit_view_carries_type_instant_actor_and_subject() {
		let client = secret_client();
		let event = AuditEvent::new(
			AuditEventType::ClientMetadataUpdated,
			ts(10),
			Actor::Client(client.id().clone()),
			AuditSubject::Client(client.id().clone()),
		);
		let view = AuditEventView::from(&event);
		assert_eq!(view.event_type, "client_metadata_updated");
		assert_eq!(view.occurred_at, ts(10));
		assert_eq!(view.actor_kind, "client");
		assert_eq!(view.actor_client_id.as_deref(), Some(client.id().as_str()));
		assert_eq!(view.subject_kind, "client");
		assert_eq!(view.subject_id, client.id().as_str());
	}

	#[test]
	fn fr091_an_audit_view_of_a_token_event_names_the_token_id() {
		let event = AuditEvent::new(
			AuditEventType::InitialAccessTokenIssued,
			ts(10),
			Actor::Administrator,
			AuditSubject::InitialAccessToken(InitialAccessTokenId::parse("iat-id-0042").unwrap()),
		);
		let view = AuditEventView::from(&event);
		assert_eq!(view.event_type, "initial_access_token_issued");
		assert_eq!(view.actor_kind, "administrator");
		assert_eq!(view.actor_client_id, None);
		assert_eq!(view.subject_kind, "initial_access_token");
		assert_eq!(view.subject_id, "iat-id-0042");
	}
}
