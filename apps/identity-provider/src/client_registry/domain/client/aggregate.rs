//! Agregado `Client`: raíz del registro dinámico de clientes.
//!
//! Protege las invariantes del cliente registrado: metadatos válidos (ya
//! garantizados por `ClientMetadata`), ciclo de vida (BR-009), nivel de
//! confianza (BR-001), un único registration access token vigente que rota
//! en cada actualización (BR-008) y la coherencia entre el método de
//! autenticación y la existencia de un `client_secret` (FR-003, FR-004,
//! FR-062, FR-063).
//!
//! El dominio nunca ve secretos ni tokens en claro: recibe hashes ya
//! calculados por un puerto de la capa de aplicación.

use super::scope_catalog::is_only_ssf_manage;
use super::{
	Actor, ClientEvent, ClientId, ClientMetadata, ClientSecretHash, ClientStatus, GrantType,
	RegistrationOrigin, ScopeCatalog, TokenHash, TrustLevel,
};
use crate::shared_kernel::{DomainError, Timestamp};

/// Datos para registrar un cliente nuevo.
#[derive(Debug, Clone)]
pub struct RegistrationData {
	pub client_id: ClientId,
	pub metadata: ClientMetadata,
	pub origin: RegistrationOrigin,
	/// Hash del `client_secret` si el método de autenticación usa secreto;
	/// `None` en otro caso.
	pub secret_hash: Option<ClientSecretHash>,
	pub registration_token_hash: TokenHash,
	pub issued_at: Timestamp,
}

/// Cliente OAuth 2.0 / OIDC registrado.
///
/// Sin setters: cada cambio es un método con la intención del negocio.
#[derive(Debug, Clone)]
pub struct Client {
	id: ClientId,
	metadata: ClientMetadata,
	status: ClientStatus,
	trust_level: TrustLevel,
	origin: RegistrationOrigin,
	issued_at: Timestamp,
	secret_hash: Option<ClientSecretHash>,
	/// Registration access token vigente; `None` tras revocar el cliente.
	registration_token_hash: Option<TokenHash>,
	/// Los tokens emitidos hasta este instante quedan revocados: lo fija la
	/// suspensión y la reactivación no lo borra (BR-012 de `authorization`).
	tokens_invalid_before: Option<Timestamp>,
	events: Vec<ClientEvent>,
}

/// Estado persistible de un `Client`, sin eventos pendientes (D-36).
///
/// Es el contrato con los adaptadores de almacenamiento: `Client::snapshot`
/// lo extrae y `Client::restore` lo rehidrata. Los campos son públicos
/// porque es un valor de transferencia; el agregado no lo comparte por
/// referencia, así que no rompe su inmutabilidad.
#[derive(Debug, Clone, PartialEq)]
pub struct ClientSnapshot {
	pub id: ClientId,
	pub metadata: ClientMetadata,
	pub status: ClientStatus,
	pub trust_level: TrustLevel,
	pub origin: RegistrationOrigin,
	pub issued_at: Timestamp,
	pub secret_hash: Option<ClientSecretHash>,
	pub registration_token_hash: Option<TokenHash>,
	pub tokens_invalid_before: Option<Timestamp>,
}

impl Client {
	/// Crea un cliente activo de nivel tercero (BR-001, FR-001, FR-005).
	///
	/// Falla si el método de autenticación usa secreto y no se pasó su hash
	/// (FR-003), si no lo usa y se pasó uno (FR-004), o si los metadatos
	/// piden `client_credentials` con origen abierto (BR-002).
	pub fn register(data: RegistrationData) -> Result<Self, DomainError> {
		let RegistrationData {
			client_id,
			metadata,
			origin,
			secret_hash,
			registration_token_hash,
			issued_at,
		} = data;
		ensure_origin_allows_grants(&metadata, origin)?;
		let uses_secret = metadata.token_endpoint_auth_method().uses_secret();
		match (uses_secret, secret_hash.is_some()) {
			(true, false) => {
				return Err(DomainError::invalid_client_metadata(
					"FR-003: el método de autenticación usa secreto y falta su hash",
				));
			}
			(false, true) => {
				return Err(DomainError::invalid_client_metadata(
					"FR-004: el método de autenticación no usa secreto y se recibió un hash",
				));
			}
			_ => {}
		}
		let events = vec![ClientEvent::Registered {
			client_id: client_id.clone(),
			occurred_at: issued_at,
			actor: Actor::Integrator,
			origin,
		}];
		Ok(Self {
			id: client_id,
			metadata,
			status: ClientStatus::Active,
			trust_level: TrustLevel::ThirdParty,
			origin,
			issued_at,
			secret_hash,
			registration_token_hash: Some(registration_token_hash),
			tokens_invalid_before: None,
			events,
		})
	}

	// ---- Consultas -----------------------------------------------------

	pub fn id(&self) -> &ClientId {
		&self.id
	}

	pub fn metadata(&self) -> &ClientMetadata {
		&self.metadata
	}

	pub fn status(&self) -> ClientStatus {
		self.status
	}

	pub fn trust_level(&self) -> TrustLevel {
		self.trust_level
	}

	pub fn origin(&self) -> RegistrationOrigin {
		self.origin
	}

	pub fn issued_at(&self) -> Timestamp {
		self.issued_at
	}

	/// Instante desde el que los tokens anteriores están revocados; `None` si
	/// el cliente nunca se suspendió.
	pub fn tokens_invalid_before(&self) -> Option<Timestamp> {
		self.tokens_invalid_before
	}

	pub fn has_secret(&self) -> bool {
		self.secret_hash.is_some()
	}

	/// Hash vigente del secreto, para que un adaptador lo persista.
	pub fn secret_hash(&self) -> Option<&ClientSecretHash> {
		self.secret_hash.as_ref()
	}

	/// Hash del registration access token vigente, para que un adaptador lo
	/// persista. `None` tras revocar el cliente (FR-066).
	pub fn registration_token_hash(&self) -> Option<&TokenHash> {
		self.registration_token_hash.as_ref()
	}

	/// Compara en tiempo constante con el hash del secreto vigente (FR-086).
	/// `false` si el cliente no tiene secreto.
	///
	/// Es una comparación pura: decidir que un cliente revocado ya no
	/// obtiene acceso (BR-019) es de la capa de aplicación.
	pub fn secret_matches(&self, candidate: &ClientSecretHash) -> bool {
		self.secret_hash
			.as_ref()
			.is_some_and(|current| current.matches(candidate))
	}

	// ---- Gestión por el cliente (RFC 7592) -------------------------------

	/// Autoriza el acceso al endpoint de configuración del cliente.
	///
	/// - Cliente revocado → `Unauthenticated` (FR-068).
	/// - Token distinto del vigente, de otro cliente o ausente →
	///   `Unauthenticated` (FR-067).
	/// - Token válido pero cliente suspendido → `Forbidden` (FR-069, BR-011).
	pub fn authorize_registration(&self, token: &TokenHash) -> Result<(), DomainError> {
		if self.status.is_terminal() {
			return Err(DomainError::unauthenticated(
				"FR-068: el cliente está revocado",
			));
		}
		match &self.registration_token_hash {
			Some(current) if current.matches(token) => {}
			_ => {
				return Err(DomainError::unauthenticated(
					"FR-067: registration access token inválido",
				));
			}
		}
		self.ensure_manageable()
	}

	/// Reemplazo completo de los metadatos (FR-057, RFC 7592 sección 2.2).
	///
	/// Rota el registration access token (FR-061, BR-008). El secreto:
	/// - de sin secreto a con secreto exige `new_secret_hash` (FR-062);
	/// - a sin secreto se elimina el hash vigente (FR-063);
	/// - si sigue con secreto se conserva y no se admite `new_secret_hash`.
	///
	/// Solo un cliente activo puede actualizarse (mismo criterio que
	/// `authorize_registration`: revocado `Unauthenticated`, suspendido
	/// `Forbidden`). Si falla, el cliente queda intacto.
	pub fn replace_metadata(
		&mut self,
		new: ClientMetadata,
		new_token_hash: TokenHash,
		new_secret_hash: Option<ClientSecretHash>,
		now: Timestamp,
		actor: Actor,
	) -> Result<(), DomainError> {
		self.ensure_manageable()?;
		ensure_origin_allows_grants(&new, self.origin)?;
		let had_secret_method = self.metadata.token_endpoint_auth_method().uses_secret();
		let has_secret_method = new.token_endpoint_auth_method().uses_secret();
		let next_secret = match (had_secret_method, has_secret_method, new_secret_hash) {
			(false, true, Some(hash)) => Some(hash),
			(false, true, None) => {
				return Err(DomainError::invalid_client_metadata(
					"FR-062: el nuevo método usa secreto y falta su hash",
				));
			}
			(true, true, None) => self.secret_hash.clone(),
			(true, false, None) | (false, false, None) => None,
			(_, _, Some(_)) => {
				return Err(DomainError::invalid_client_metadata(
					"se recibió un hash de secreto que la actualización no necesita",
				));
			}
		};
		self.metadata = new;
		self.secret_hash = next_secret;
		self.registration_token_hash = Some(new_token_hash);
		self.events.push(ClientEvent::MetadataUpdated {
			client_id: self.id.clone(),
			occurred_at: now,
			actor,
		});
		Ok(())
	}

	/// El cliente elimina su registro: queda revocado y su token deja de
	/// valer (FR-065, FR-066, BR-009). El actor del evento es el propio
	/// cliente. Mismas reglas de acceso que `replace_metadata`.
	pub fn delete_by_client(&mut self, now: Timestamp) -> Result<(), DomainError> {
		self.ensure_manageable()?;
		let actor = Actor::Client(self.id.clone());
		self.revoke(now, actor)
	}

	// ---- Estado (administrador) ------------------------------------------

	/// Activo → suspendido (FR-075, BR-009).
	pub fn suspend(&mut self, now: Timestamp, actor: Actor) -> Result<(), DomainError> {
		self.transition_to(ClientStatus::Suspended, "suspender")?;
		// Nunca retrocede, aunque el reloj lo haga.
		self.tokens_invalid_before = self.tokens_invalid_before.max(Some(now));
		self.events.push(ClientEvent::Suspended {
			client_id: self.id.clone(),
			occurred_at: now,
			actor,
		});
		Ok(())
	}

	/// Suspendido → activo (FR-076, BR-009).
	pub fn reactivate(&mut self, now: Timestamp, actor: Actor) -> Result<(), DomainError> {
		self.transition_to(ClientStatus::Active, "reactivar")?;
		self.events.push(ClientEvent::Reactivated {
			client_id: self.id.clone(),
			occurred_at: now,
			actor,
		});
		Ok(())
	}

	/// Activo o suspendido → revocado, definitivo (FR-077, BR-009). Invalida
	/// el registration access token (FR-066).
	pub fn revoke(&mut self, now: Timestamp, actor: Actor) -> Result<(), DomainError> {
		self.transition_to(ClientStatus::Revoked, "revocar")?;
		self.registration_token_hash = None;
		self.events.push(ClientEvent::Revoked {
			client_id: self.id.clone(),
			occurred_at: now,
			actor,
		});
		Ok(())
	}

	// ---- Nivel de confianza (administrador) ------------------------------

	/// Tercero → propio (FR-080, BR-001). Recorta los scopes a los que
	/// permite el nuevo nivel (FR-082): nunca añade ninguno.
	pub fn promote(
		&mut self,
		catalog: &ScopeCatalog,
		now: Timestamp,
		actor: Actor,
	) -> Result<(), DomainError> {
		self.change_trust_level(TrustLevel::FirstParty, catalog)?;
		self.events.push(ClientEvent::Promoted {
			client_id: self.id.clone(),
			occurred_at: now,
			actor,
		});
		Ok(())
	}

	/// Propio → tercero (FR-081, BR-001). Recorta los scopes a los base
	/// (FR-082, BR-021).
	pub fn demote(
		&mut self,
		catalog: &ScopeCatalog,
		now: Timestamp,
		actor: Actor,
	) -> Result<(), DomainError> {
		self.change_trust_level(TrustLevel::ThirdParty, catalog)?;
		self.events.push(ClientEvent::Demoted {
			client_id: self.id.clone(),
			occurred_at: now,
			actor,
		});
		Ok(())
	}

	// ---- Secreto -----------------------------------------------------------

	/// Sustituye el secreto por uno nuevo; el anterior deja de valer de
	/// inmediato (FR-083, FR-084, BR-007).
	///
	/// `Conflict` si el método no usa secreto o el cliente está suspendido o
	/// revocado (D-12).
	pub fn rotate_secret(
		&mut self,
		new_hash: ClientSecretHash,
		now: Timestamp,
		actor: Actor,
	) -> Result<(), DomainError> {
		if !self.status.is_active() {
			return Err(DomainError::conflict(
				"D-12: solo un cliente activo puede rotar su secreto",
			));
		}
		if !self.metadata.token_endpoint_auth_method().uses_secret() {
			return Err(DomainError::conflict(
				"FR-084: el método de autenticación del cliente no usa secreto",
			));
		}
		self.secret_hash = Some(new_hash);
		self.events.push(ClientEvent::SecretRotated {
			client_id: self.id.clone(),
			occurred_at: now,
			actor,
		});
		Ok(())
	}

	// ---- Rehidratación -------------------------------------------------------

	/// Copia el estado persistible del agregado (sin eventos pendientes).
	pub fn snapshot(&self) -> ClientSnapshot {
		ClientSnapshot {
			id: self.id.clone(),
			metadata: self.metadata.clone(),
			status: self.status,
			trust_level: self.trust_level,
			origin: self.origin,
			issued_at: self.issued_at,
			secret_hash: self.secret_hash.clone(),
			registration_token_hash: self.registration_token_hash.clone(),
			tokens_invalid_before: self.tokens_invalid_before,
		}
	}

	/// Reconstruye un cliente ya guardado (D-36), sin eventos pendientes.
	///
	/// Constructor de confianza: **no** reaplica políticas dependientes del
	/// momento (catálogo de scopes, `AlgorithmPolicy`, origen) ni emite
	/// eventos. Solo comprueba la coherencia estructural del estado guardado:
	/// el secreto existe si y solo si el método de autenticación lo usa
	/// (FR-003, FR-004) y el registration access token falta si y solo si el
	/// cliente está revocado (BR-008, FR-068). Un estado incoherente indica
	/// datos corruptos y se rechaza.
	pub fn restore(snapshot: ClientSnapshot) -> Result<Self, DomainError> {
		let ClientSnapshot {
			id,
			metadata,
			status,
			trust_level,
			origin,
			issued_at,
			secret_hash,
			registration_token_hash,
			tokens_invalid_before,
		} = snapshot;
		let uses_secret = metadata.token_endpoint_auth_method().uses_secret();
		if uses_secret != secret_hash.is_some() {
			return Err(DomainError::invalid_client_metadata(
				"estado guardado incoherente: el secreto no corresponde al método de autenticación",
			));
		}
		if status.is_terminal() == registration_token_hash.is_some() {
			return Err(DomainError::invalid_client_metadata(
				"estado guardado incoherente: el registration access token no corresponde al estado",
			));
		}
		Ok(Self {
			id,
			metadata,
			status,
			trust_level,
			origin,
			issued_at,
			secret_hash,
			registration_token_hash,
			tokens_invalid_before,
			events: Vec::new(),
		})
	}

	// ---- Eventos -------------------------------------------------------------

	/// Entrega los eventos pendientes (en orden) y los descarta del agregado.
	/// La aplicación los publica solo tras confirmar la transacción.
	pub fn pull_events(&mut self) -> Vec<ClientEvent> {
		std::mem::take(&mut self.events)
	}

	// ---- Internos --------------------------------------------------------------

	/// Reglas de acceso de la gestión por el cliente cuando ya se sabe que
	/// su token es válido: revocado `Unauthenticated` (FR-068), suspendido
	/// `Forbidden` (FR-069, BR-011).
	fn ensure_manageable(&self) -> Result<(), DomainError> {
		match self.status {
			ClientStatus::Active => Ok(()),
			ClientStatus::Suspended => Err(DomainError::forbidden(
				"BR-011: un cliente suspendido no puede gestionar su registro",
			)),
			ClientStatus::Revoked => Err(DomainError::unauthenticated(
				"FR-068: el cliente está revocado",
			)),
		}
	}

	fn transition_to(&mut self, next: ClientStatus, operation: &str) -> Result<(), DomainError> {
		if !self.status.can_transition_to(next) {
			return Err(DomainError::conflict(format!(
				"BR-009: no se puede {operation} un cliente {}",
				self.status.as_str()
			)));
		}
		self.status = next;
		Ok(())
	}

	fn change_trust_level(
		&mut self,
		target: TrustLevel,
		catalog: &ScopeCatalog,
	) -> Result<(), DomainError> {
		if self.status.is_terminal() {
			return Err(DomainError::conflict(
				"FR-078: un cliente revocado no admite cambios de nivel de confianza",
			));
		}
		if self.trust_level == target {
			return Err(DomainError::conflict(format!(
				"D-12: el cliente ya tiene el nivel {}",
				target.as_str()
			)));
		}
		let method = self.metadata.token_endpoint_auth_method();
		self.metadata = self
			.metadata
			.trimmed_to(&catalog.allowed_for(target, method));
		self.trust_level = target;
		Ok(())
	}
}

/// BR-002: `client_credentials` solo con origen de registro con token.
fn ensure_origin_allows_grants(
	metadata: &ClientMetadata,
	origin: RegistrationOrigin,
) -> Result<(), DomainError> {
	if metadata
		.grant_types()
		.contains(&GrantType::ClientCredentials)
		&& !origin.allows_client_credentials()
		&& !(metadata.token_endpoint_auth_method().is_confidential()
			&& is_only_ssf_manage(metadata.scope()))
	{
		return Err(DomainError::invalid_client_metadata(
			"BR-002: un cliente de registro abierto no puede usar client_credentials",
		));
	}
	Ok(())
}

#[cfg(test)]
mod tests {
	use super::*;
	use crate::client_registry::domain::client::test_support::{
		Env, catalog_with_x, client_id, native_public_draft, public_client, register_with,
		rsa_jwks, secret_client, secret_hash, strings, token_hash, ts, valid_draft,
	};
	use crate::client_registry::domain::client::{ClientMetadataDraft, TokenEndpointAuthMethod};

	fn admin() -> Actor {
		Actor::Administrator
	}

	fn as_client() -> Actor {
		Actor::Client(client_id())
	}

	fn metadata(draft: ClientMetadataDraft) -> ClientMetadata {
		Env::mvp()
			.validate(draft, RegistrationOrigin::Open)
			.unwrap()
	}

	fn basic_metadata_named(name: &str) -> ClientMetadata {
		metadata(ClientMetadataDraft {
			client_name: Some(name.to_owned()),
			..valid_draft()
		})
	}

	fn assert_conflict(result: Result<(), DomainError>) {
		assert!(
			matches!(result, Err(DomainError::Conflict { .. })),
			"{result:?}"
		);
	}

	fn assert_unauthenticated(result: Result<(), DomainError>) {
		assert!(
			matches!(result, Err(DomainError::Unauthenticated { .. })),
			"{result:?}"
		);
	}

	fn assert_forbidden(result: Result<(), DomainError>) {
		assert!(
			matches!(result, Err(DomainError::Forbidden { .. })),
			"{result:?}"
		);
	}

	fn data(draft: ClientMetadataDraft, origin: RegistrationOrigin) -> RegistrationData {
		let metadata = Env::mvp().validate(draft, origin).unwrap();
		RegistrationData {
			client_id: client_id(),
			secret_hash: metadata
				.token_endpoint_auth_method()
				.uses_secret()
				.then(|| secret_hash(1)),
			metadata,
			origin,
			registration_token_hash: token_hash(1),
			issued_at: ts(1000),
		}
	}

	// ---- Registro ------------------------------------------------------

	#[test]
	fn br001_fr005_fr001_a_new_client_is_active_and_third_party() {
		let client = secret_client();
		assert_eq!(client.status(), ClientStatus::Active);
		assert_eq!(client.trust_level(), TrustLevel::ThirdParty);
		assert_eq!(client.id(), &client_id());
		assert_eq!(client.issued_at(), ts(1000));
	}

	#[test]
	fn fr006_the_registration_origin_is_kept() {
		assert_eq!(secret_client().origin(), RegistrationOrigin::Open);
		let with_token = register_with(valid_draft(), RegistrationOrigin::Token);
		assert_eq!(with_token.origin(), RegistrationOrigin::Token);
	}

	#[test]
	fn fr003_a_secret_method_registers_with_its_secret_hash() {
		let client = secret_client();
		assert!(client.has_secret());
		assert!(client.secret_matches(&secret_hash(1)));
		assert!(client.secret_hash().is_some());
	}

	#[test]
	fn fr003_a_secret_method_without_a_secret_hash_is_rejected() {
		let mut data = data(valid_draft(), RegistrationOrigin::Open);
		data.secret_hash = None;
		assert!(Client::register(data).is_err());
	}

	#[test]
	fn fr004_a_method_without_secret_registers_without_one() {
		let client = public_client();
		assert!(!client.has_secret());
		assert!(client.secret_hash().is_none());
	}

	#[test]
	fn fr004_a_method_without_secret_rejects_a_secret_hash() {
		for draft in [
			native_public_draft(),
			ClientMetadataDraft {
				token_endpoint_auth_method: Some("private_key_jwt".to_owned()),
				jwks: Some(rsa_jwks()),
				..valid_draft()
			},
		] {
			let mut data = data(draft, RegistrationOrigin::Open);
			data.secret_hash = Some(secret_hash(1));
			assert!(Client::register(data).is_err());
		}
	}

	#[test]
	fn br002_the_aggregate_rejects_client_credentials_for_an_open_origin() {
		// Defensa del invariante aunque los metadatos se hayan validado con otro origen.
		let mut data = data(
			ClientMetadataDraft {
				grant_types: Some(strings(&["client_credentials"])),
				response_types: Some(Vec::new()),
				redirect_uris: None,
				..valid_draft()
			},
			RegistrationOrigin::Token,
		);
		data.origin = RegistrationOrigin::Open;
		let error = Client::register(data).expect_err("BR-002");
		assert_eq!(
			error.argument_kind(),
			Some(crate::shared_kernel::ArgumentKind::InvalidClientMetadata)
		);
	}

	#[test]
	fn fr001_fr087_registering_records_a_client_registered_event() {
		let mut client = secret_client();
		let events = client.pull_events();
		assert_eq!(
			events,
			vec![ClientEvent::Registered {
				client_id: client_id(),
				occurred_at: ts(1000),
				actor: Actor::Integrator,
				origin: RegistrationOrigin::Open,
			}]
		);
	}

	#[test]
	fn pull_events_drains_the_pending_events_in_order() {
		let mut client = secret_client();
		client.suspend(ts(1100), admin()).unwrap();
		client.reactivate(ts(1200), admin()).unwrap();
		let names: Vec<&str> = client.pull_events().iter().map(ClientEvent::name).collect();
		assert_eq!(
			names,
			[
				"client_registered",
				"client_suspended",
				"client_reactivated"
			]
		);
		assert!(client.pull_events().is_empty());
	}

	// NFR-003: ni el agregado ni sus eventos revelan hashes o tokens
	#[test]
	fn nfr003_debug_output_never_includes_secret_or_token_bytes() {
		let mut client = secret_client();
		client.suspend(ts(1100), admin()).unwrap();
		let rendered = format!("{client:?}");
		assert!(rendered.contains("redacted"), "{rendered}");
		assert!(!rendered.contains("[1, 1, 1"), "{rendered}");
		let events = format!("{:?}", client.pull_events());
		assert!(!events.contains("redacted") && !events.contains("[1, 1, 1"));
	}

	// ---- Acceso RFC 7592 (FR-067…FR-069) -------------------------------

	#[test]
	fn fr055_a_valid_registration_token_authorizes_an_active_client() {
		assert!(
			secret_client()
				.authorize_registration(&token_hash(1))
				.is_ok()
		);
	}

	#[test]
	fn fr067_a_token_that_does_not_match_is_unauthenticated() {
		assert_unauthenticated(secret_client().authorize_registration(&token_hash(2)));
	}

	#[test]
	fn fr068_a_revoked_client_is_unauthenticated_even_with_its_old_token() {
		let mut client = secret_client();
		client.revoke(ts(2000), admin()).unwrap();
		assert_unauthenticated(client.authorize_registration(&token_hash(1)));
	}

	#[test]
	fn fr069_br011_a_suspended_client_with_a_valid_token_is_forbidden() {
		let mut client = secret_client();
		client.suspend(ts(2000), admin()).unwrap();
		assert_forbidden(client.authorize_registration(&token_hash(1)));
	}

	#[test]
	fn fr067_a_suspended_client_with_a_wrong_token_is_unauthenticated() {
		let mut client = secret_client();
		client.suspend(ts(2000), admin()).unwrap();
		assert_unauthenticated(client.authorize_registration(&token_hash(9)));
	}

	// ---- Reemplazo de metadatos (FR-057, FR-061…FR-063) ------------------

	#[test]
	fn fr057_replacing_metadata_substitutes_all_of_it() {
		let mut client = register_with(
			ClientMetadataDraft {
				client_name: Some("Panel de flota".to_owned()),
				contacts: Some(strings(&["flota@ejemplo.co"])),
				..valid_draft()
			},
			RegistrationOrigin::Open,
		);
		let new = metadata(ClientMetadataDraft {
			redirect_uris: Some(strings(&["https://panel.ejemplo.co/nuevo-callback"])),
			client_name: Some("Panel de flota v2".to_owned()),
			..valid_draft()
		});
		client
			.replace_metadata(new.clone(), token_hash(2), None, ts(2000), as_client())
			.unwrap();
		assert_eq!(client.metadata(), &new);
		assert_eq!(client.metadata().client_name(), Some("Panel de flota v2"));
		assert!(client.metadata().contacts().is_empty());
	}

	#[test]
	fn fr061_br008_the_registration_token_rotates_on_every_update() {
		let mut client = secret_client();
		client
			.replace_metadata(
				basic_metadata_named("v2"),
				token_hash(2),
				None,
				ts(2000),
				as_client(),
			)
			.unwrap();
		assert_unauthenticated(client.authorize_registration(&token_hash(1)));
		assert!(client.authorize_registration(&token_hash(2)).is_ok());
		client
			.replace_metadata(
				basic_metadata_named("v3"),
				token_hash(3),
				None,
				ts(3000),
				as_client(),
			)
			.unwrap();
		assert_unauthenticated(client.authorize_registration(&token_hash(2)));
		assert!(client.authorize_registration(&token_hash(3)).is_ok());
	}

	#[test]
	fn fr087_replacing_metadata_records_a_client_metadata_updated_event() {
		let mut client = secret_client();
		client.pull_events();
		client
			.replace_metadata(
				basic_metadata_named("v2"),
				token_hash(2),
				None,
				ts(2000),
				as_client(),
			)
			.unwrap();
		assert_eq!(
			client.pull_events(),
			vec![ClientEvent::MetadataUpdated {
				client_id: client_id(),
				occurred_at: ts(2000),
				actor: as_client(),
			}]
		);
	}

	#[test]
	fn fr062_moving_to_a_secret_method_requires_a_new_secret_hash() {
		let mut client = public_client();
		let new = metadata(valid_draft());
		assert!(
			client
				.replace_metadata(new.clone(), token_hash(2), None, ts(2000), as_client())
				.is_err()
		);
		// Falló sin efectos: sigue sin secreto y con su token.
		assert!(!client.has_secret());
		assert!(client.authorize_registration(&token_hash(1)).is_ok());

		client
			.replace_metadata(
				new,
				token_hash(2),
				Some(secret_hash(5)),
				ts(2000),
				as_client(),
			)
			.unwrap();
		assert!(client.secret_matches(&secret_hash(5)));
		assert_eq!(
			client.metadata().token_endpoint_auth_method(),
			TokenEndpointAuthMethod::ClientSecretBasic
		);
	}

	#[test]
	fn fr062_private_key_jwt_to_a_secret_method_also_requires_a_secret_hash() {
		let mut client = register_with(
			ClientMetadataDraft {
				token_endpoint_auth_method: Some("private_key_jwt".to_owned()),
				jwks: Some(rsa_jwks()),
				..valid_draft()
			},
			RegistrationOrigin::Open,
		);
		let new = metadata(ClientMetadataDraft {
			token_endpoint_auth_method: Some("client_secret_post".to_owned()),
			..valid_draft()
		});
		assert!(
			client
				.replace_metadata(new.clone(), token_hash(2), None, ts(2000), as_client())
				.is_err()
		);
		assert!(
			client
				.replace_metadata(
					new,
					token_hash(2),
					Some(secret_hash(5)),
					ts(2000),
					as_client()
				)
				.is_ok()
		);
	}

	#[test]
	fn fr063_moving_to_a_method_without_secret_invalidates_the_current_secret() {
		for new_draft in [
			native_public_draft(),
			ClientMetadataDraft {
				token_endpoint_auth_method: Some("private_key_jwt".to_owned()),
				jwks_uri: Some("https://panel.ejemplo.co/jwks.json".to_owned()),
				..valid_draft()
			},
		] {
			let mut client = secret_client();
			assert!(client.secret_matches(&secret_hash(1)));
			client
				.replace_metadata(
					metadata(new_draft),
					token_hash(2),
					None,
					ts(2000),
					as_client(),
				)
				.unwrap();
			assert!(!client.has_secret());
			assert!(!client.secret_matches(&secret_hash(1)));
		}
	}

	#[test]
	fn fr056_while_a_secret_method_remains_the_secret_hash_is_kept() {
		let mut client = secret_client();
		client
			.replace_metadata(
				metadata(ClientMetadataDraft {
					token_endpoint_auth_method: Some("client_secret_post".to_owned()),
					..valid_draft()
				}),
				token_hash(2),
				None,
				ts(2000),
				as_client(),
			)
			.unwrap();
		assert!(client.secret_matches(&secret_hash(1)));
	}

	#[test]
	fn a_surplus_secret_hash_is_rejected_when_no_new_secret_is_needed() {
		// Sigue con secreto: no se admite uno nuevo en la actualización.
		let mut client = secret_client();
		assert!(
			client
				.replace_metadata(
					basic_metadata_named("v2"),
					token_hash(2),
					Some(secret_hash(7)),
					ts(2000),
					as_client()
				)
				.is_err()
		);
		assert!(client.secret_matches(&secret_hash(1)));
		// Pasa a sin secreto: tampoco.
		assert!(
			client
				.replace_metadata(
					metadata(native_public_draft()),
					token_hash(2),
					Some(secret_hash(7)),
					ts(2000),
					as_client()
				)
				.is_err()
		);
		// Sin secreto y sigue sin secreto: tampoco.
		let mut public = public_client();
		assert!(
			public
				.replace_metadata(
					metadata(native_public_draft()),
					token_hash(2),
					Some(secret_hash(7)),
					ts(2000),
					as_client()
				)
				.is_err()
		);
	}

	#[test]
	fn a_failed_replacement_changes_nothing() {
		let mut client = secret_client();
		client.pull_events();
		let before = client.metadata().clone();
		assert!(
			client
				.replace_metadata(
					basic_metadata_named("v2"),
					token_hash(2),
					Some(secret_hash(7)),
					ts(2000),
					as_client()
				)
				.is_err()
		);
		assert_eq!(client.metadata(), &before);
		assert!(client.authorize_registration(&token_hash(1)).is_ok());
		assert!(client.pull_events().is_empty());
	}

	#[test]
	fn br002_a_replacement_with_client_credentials_is_rejected_for_an_open_origin() {
		let mut client = secret_client();
		let forbidden = Env::mvp()
			.validate(
				ClientMetadataDraft {
					grant_types: Some(strings(&["client_credentials"])),
					response_types: Some(Vec::new()),
					redirect_uris: None,
					..valid_draft()
				},
				RegistrationOrigin::Token,
			)
			.unwrap();
		assert!(
			client
				.replace_metadata(forbidden, token_hash(2), None, ts(2000), as_client())
				.is_err()
		);
	}

	#[test]
	fn fr040_an_origin_token_client_keeps_client_credentials_on_update() {
		let draft = ClientMetadataDraft {
			grant_types: Some(strings(&["client_credentials"])),
			response_types: Some(Vec::new()),
			redirect_uris: None,
			..valid_draft()
		};
		let mut client = register_with(draft.clone(), RegistrationOrigin::Token);
		let new = Env::mvp()
			.validate(
				ClientMetadataDraft {
					client_name: Some("Bot de WhatsApp".to_owned()),
					..draft
				},
				RegistrationOrigin::Token,
			)
			.unwrap();
		assert!(
			client
				.replace_metadata(new, token_hash(2), None, ts(2000), as_client())
				.is_ok()
		);
	}

	#[test]
	fn replacing_metadata_follows_the_access_rules_of_the_registration_token() {
		let mut suspended = secret_client();
		suspended.suspend(ts(1500), admin()).unwrap();
		assert_forbidden(suspended.replace_metadata(
			basic_metadata_named("v2"),
			token_hash(2),
			None,
			ts(2000),
			as_client(),
		));
		let mut revoked = secret_client();
		revoked.revoke(ts(1500), admin()).unwrap();
		assert_unauthenticated(revoked.replace_metadata(
			basic_metadata_named("v2"),
			token_hash(2),
			None,
			ts(2000),
			as_client(),
		));
	}

	// ---- Verificación del secreto (FR-086) -------------------------------

	#[test]
	fn fr086_secret_matches_compares_with_the_current_hash_only() {
		let client = secret_client();
		assert!(client.secret_matches(&secret_hash(1)));
		assert!(!client.secret_matches(&secret_hash(2)));
		assert!(!public_client().secret_matches(&secret_hash(1)));
	}

	// ---- Eliminación por el cliente (FR-065, FR-066) ---------------------

	#[test]
	fn fr065_fr066_deleting_revokes_the_client_and_invalidates_its_token() {
		let mut client = secret_client();
		client.pull_events();
		client.delete_by_client(ts(2000)).unwrap();
		assert_eq!(client.status(), ClientStatus::Revoked);
		assert!(client.registration_token_hash().is_none());
		assert_unauthenticated(client.authorize_registration(&token_hash(1)));
		assert_eq!(
			client.pull_events(),
			vec![ClientEvent::Revoked {
				client_id: client_id(),
				occurred_at: ts(2000),
				actor: as_client(),
			}]
		);
	}

	#[test]
	fn fr068_deleting_an_already_revoked_client_is_unauthenticated() {
		let mut client = secret_client();
		client.delete_by_client(ts(2000)).unwrap();
		assert_unauthenticated(client.delete_by_client(ts(3000)));
	}

	#[test]
	fn fr069_a_suspended_client_cannot_delete_itself() {
		let mut client = secret_client();
		client.suspend(ts(1500), admin()).unwrap();
		assert_forbidden(client.delete_by_client(ts(2000)));
		assert_eq!(client.status(), ClientStatus::Suspended);
	}

	// ---- Estado por el administrador (FR-075…FR-079) ----------------------

	#[test]
	fn fr075_br009_suspending_an_active_client_suspends_it() {
		let mut client = secret_client();
		client.pull_events();
		client.suspend(ts(2000), admin()).unwrap();
		assert_eq!(client.status(), ClientStatus::Suspended);
		assert_eq!(
			client.pull_events(),
			vec![ClientEvent::Suspended {
				client_id: client_id(),
				occurred_at: ts(2000),
				actor: admin(),
			}]
		);
	}

	#[test]
	fn fr076_br009_reactivating_a_suspended_client_activates_it() {
		let mut client = secret_client();
		client.suspend(ts(2000), admin()).unwrap();
		client.pull_events();
		client.reactivate(ts(3000), admin()).unwrap();
		assert_eq!(client.status(), ClientStatus::Active);
		assert_eq!(client.pull_events()[0].name(), "client_reactivated");
		// La reactivación conserva el token de registro (suspender no lo invalida).
		assert!(client.authorize_registration(&token_hash(1)).is_ok());
	}

	#[test]
	fn fr077_fr066_br009_revoking_an_active_or_suspended_client_invalidates_its_token() {
		for suspend_first in [false, true] {
			let mut client = secret_client();
			if suspend_first {
				client.suspend(ts(1500), admin()).unwrap();
			}
			client.pull_events();
			client.revoke(ts(2000), admin()).unwrap();
			assert_eq!(client.status(), ClientStatus::Revoked);
			assert!(client.registration_token_hash().is_none());
			assert_unauthenticated(client.authorize_registration(&token_hash(1)));
			assert_eq!(
				client.pull_events(),
				vec![ClientEvent::Revoked {
					client_id: client_id(),
					occurred_at: ts(2000),
					actor: admin(),
				}]
			);
		}
	}

	#[test]
	fn fr078_a_revoked_client_admits_no_state_change() {
		let mut client = secret_client();
		client.revoke(ts(2000), admin()).unwrap();
		client.pull_events();
		assert_conflict(client.suspend(ts(3000), admin()));
		assert_conflict(client.reactivate(ts(3000), admin()));
		assert_conflict(client.revoke(ts(3000), admin()));
		assert_eq!(client.status(), ClientStatus::Revoked);
		assert!(client.pull_events().is_empty());
	}

	#[test]
	fn fr079_a_transition_that_does_not_exist_is_a_conflict_without_changes() {
		let mut active = secret_client();
		active.pull_events();
		assert_conflict(active.reactivate(ts(2000), admin()));
		assert_eq!(active.status(), ClientStatus::Active);
		assert!(active.pull_events().is_empty());

		let mut suspended = secret_client();
		suspended.suspend(ts(1500), admin()).unwrap();
		suspended.pull_events();
		assert_conflict(suspended.suspend(ts(2000), admin()));
		assert_eq!(suspended.status(), ClientStatus::Suspended);
		assert!(suspended.pull_events().is_empty());
	}

	// ---- Nivel de confianza (FR-080…FR-082, D-12) ------------------------

	#[test]
	fn fr080_br001_promoting_a_third_party_client_makes_it_first_party() {
		let mut client = secret_client();
		client.pull_events();
		client
			.promote(&ScopeCatalog::default_mvp(), ts(2000), admin())
			.unwrap();
		assert_eq!(client.trust_level(), TrustLevel::FirstParty);
		assert_eq!(client.pull_events()[0].name(), "client_promoted");
	}

	#[test]
	fn fr081_br001_demoting_a_first_party_client_makes_it_third_party() {
		let mut client = secret_client();
		let catalog = ScopeCatalog::default_mvp();
		client.promote(&catalog, ts(2000), admin()).unwrap();
		client.pull_events();
		client.demote(&catalog, ts(3000), admin()).unwrap();
		assert_eq!(client.trust_level(), TrustLevel::ThirdParty);
		assert_eq!(client.pull_events()[0].name(), "client_demoted");
	}

	#[test]
	fn fr082_br021_promoting_keeps_the_scopes_and_adds_none() {
		let catalog = catalog_with_x();
		let mut client = secret_client();
		client.promote(&catalog, ts(2000), admin()).unwrap();
		assert_eq!(
			client.metadata().scope().to_space_delimited(),
			"openid profile email"
		);
		assert!(
			!client
				.metadata()
				.scope()
				.iter()
				.any(|scope| scope.as_str() == "X")
		);
	}

	#[test]
	fn fr082_br021_demoting_trims_the_scopes_to_the_base_ones() {
		let env = Env::mvp().with_catalog(catalog_with_x());
		let mut client = secret_client();
		client.promote(&env.catalog, ts(2000), admin()).unwrap();
		// Un cliente propio puede actualizarse con scopes fuera de la base.
		let with_x = ClientMetadata::validate(
			ClientMetadataDraft {
				scope: Some(strings(&["openid", "profile", "X"])),
				..valid_draft()
			},
			&env.context(RegistrationOrigin::Open, client.trust_level()),
		)
		.unwrap();
		client
			.replace_metadata(with_x, token_hash(2), None, ts(2500), as_client())
			.unwrap();
		assert_eq!(
			client.metadata().scope().to_space_delimited(),
			"openid profile X"
		);

		client.demote(&env.catalog, ts(3000), admin()).unwrap();
		assert_eq!(
			client.metadata().scope().to_space_delimited(),
			"openid profile"
		);
	}

	#[test]
	fn d12_promoting_a_first_party_or_demoting_a_third_party_is_a_conflict() {
		let catalog = ScopeCatalog::default_mvp();
		let mut client = secret_client();
		assert_conflict(client.demote(&catalog, ts(2000), admin()));
		client.promote(&catalog, ts(2000), admin()).unwrap();
		client.pull_events();
		assert_conflict(client.promote(&catalog, ts(3000), admin()));
		assert_eq!(client.trust_level(), TrustLevel::FirstParty);
		assert!(client.pull_events().is_empty());
	}

	#[test]
	fn fr078_a_revoked_client_admits_no_trust_level_change() {
		let catalog = ScopeCatalog::default_mvp();
		let mut third_party = secret_client();
		third_party.revoke(ts(2000), admin()).unwrap();
		assert_conflict(third_party.promote(&catalog, ts(3000), admin()));
		assert_eq!(third_party.trust_level(), TrustLevel::ThirdParty);

		let mut first_party = secret_client();
		first_party.promote(&catalog, ts(1500), admin()).unwrap();
		first_party.revoke(ts(2000), admin()).unwrap();
		assert_conflict(first_party.demote(&catalog, ts(3000), admin()));
		assert_eq!(first_party.trust_level(), TrustLevel::FirstParty);
	}

	#[test]
	fn a_suspended_client_can_change_trust_level() {
		let mut client = secret_client();
		client.suspend(ts(1500), admin()).unwrap();
		assert!(
			client
				.promote(&ScopeCatalog::default_mvp(), ts(2000), admin())
				.is_ok()
		);
	}

	// ---- Rotación del secreto (FR-083, FR-084, D-12) ----------------------

	#[test]
	fn fr083_br007_rotating_replaces_the_secret_and_invalidates_the_old_one() {
		let mut client = secret_client();
		client.pull_events();
		client
			.rotate_secret(secret_hash(2), ts(2000), admin())
			.unwrap();
		assert!(client.secret_matches(&secret_hash(2)));
		assert!(!client.secret_matches(&secret_hash(1)));
		assert_eq!(
			client.pull_events(),
			vec![ClientEvent::SecretRotated {
				client_id: client_id(),
				occurred_at: ts(2000),
				actor: admin(),
			}]
		);
	}

	#[test]
	fn fr084_rotating_a_client_without_a_secret_method_is_a_conflict() {
		let mut client = public_client();
		client.pull_events();
		assert_conflict(client.rotate_secret(secret_hash(2), ts(2000), admin()));
		assert!(!client.has_secret());
		assert!(client.pull_events().is_empty());
	}

	#[test]
	fn d12_rotating_the_secret_of_a_suspended_or_revoked_client_is_a_conflict() {
		let mut suspended = secret_client();
		suspended.suspend(ts(1500), admin()).unwrap();
		assert_conflict(suspended.rotate_secret(secret_hash(2), ts(2000), admin()));
		assert!(suspended.secret_matches(&secret_hash(1)));

		let mut revoked = secret_client();
		revoked.revoke(ts(1500), admin()).unwrap();
		assert_conflict(revoked.rotate_secret(secret_hash(2), ts(2000), admin()));
		assert!(revoked.secret_matches(&secret_hash(1)));
	}

	// BR-012 de `authorization`: el instante nunca retrocede y la revocación
	// no lo fija
	#[test]
	fn suspension_sets_tokens_invalid_before_monotonically() {
		let mut client = secret_client();
		assert_eq!(client.tokens_invalid_before(), None);
		client.suspend(ts(2000), admin()).unwrap();
		client.reactivate(ts(3000), admin()).unwrap();
		client.suspend(ts(1500), admin()).unwrap();
		assert_eq!(client.tokens_invalid_before(), Some(ts(2000)));

		let mut revoked = secret_client();
		revoked.revoke(ts(2000), admin()).unwrap();
		assert_eq!(revoked.tokens_invalid_before(), None);
	}
}
