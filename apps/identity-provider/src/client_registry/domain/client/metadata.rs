//! `ClientMetadata`: metadatos válidos e inmutables del cliente.
//!
//! Único camino para obtenerlos es `ClientMetadata::validate`, que aplica
//! las reglas del registro (FR-015…FR-052, FR-093, BR-002, BR-003,
//! BR-012…BR-016, BR-021) tanto al registrar como al actualizar (FR-058).
//! La accesibilidad del `jwks_uri` (FR-092) no se comprueba aquí: requiere
//! E/S y es del puerto `JwksFetcher` de la capa de aplicación.

use super::scope_catalog::is_only_ssf_manage;
use super::{
	AbsoluteUrl, AlgorithmPolicy, ApplicationType, ClientMetadataDraft, ClientMetadataPrimitives,
	EncryptionAlgorithms, EncryptionPrimitives, GrantType, Jwks, JwksSource, OptionalSigningAlg,
	PostLogoutRedirectUri, RedirectUris, RegistrationOrigin, ResponseType, Scope, ScopeCatalog,
	ScopeSet, SigningAlg, SubjectType, TokenEndpointAuthMethod, TrustLevel,
};
use crate::shared_kernel::DomainError;

/// Contexto contra el que se validan los metadatos.
#[derive(Debug, Clone, Copy)]
pub struct ValidationContext<'a> {
	/// Origen del registro: abierto o con token (BR-002, FR-040).
	pub origin: RegistrationOrigin,
	pub scope_catalog: &'a ScopeCatalog,
	/// Nivel con el que se recortan los scopes (BR-006, BR-021).
	pub trust_level: TrustLevel,
	pub algorithm_policy: &'a AlgorithmPolicy,
}

/// Metadatos del cliente, completos y válidos. Inmutable.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClientMetadata {
	redirect_uris: RedirectUris,
	grant_types: Vec<GrantType>,
	response_types: Vec<ResponseType>,
	token_endpoint_auth_method: TokenEndpointAuthMethod,
	token_endpoint_auth_signing_alg: Option<SigningAlg>,
	scope: ScopeSet,
	application_type: ApplicationType,
	client_name: Option<String>,
	contacts: Vec<String>,
	software_id: Option<String>,
	software_version: Option<String>,
	logo_uri: Option<AbsoluteUrl>,
	client_uri: Option<AbsoluteUrl>,
	policy_uri: Option<AbsoluteUrl>,
	tos_uri: Option<AbsoluteUrl>,
	jwks_source: Option<JwksSource>,
	id_token_signed_response_alg: SigningAlg,
	subject_type: SubjectType,
	sector_identifier_uri: Option<AbsoluteUrl>,
	id_token_encryption: Option<EncryptionAlgorithms>,
	userinfo_signed_response_alg: Option<OptionalSigningAlg>,
	userinfo_encryption: Option<EncryptionAlgorithms>,
	request_object_signing_alg: Option<OptionalSigningAlg>,
	request_object_encryption: Option<EncryptionAlgorithms>,
	request_uris: Vec<AbsoluteUrl>,
	post_logout_redirect_uris: Vec<PostLogoutRedirectUri>,
}

impl ClientMetadata {
	/// Valida un borrador, aplica los valores por defecto del SPEC y recorta
	/// los scopes al nivel de confianza del contexto.
	///
	/// Falla en el primer incumplimiento. `InvalidRedirectUri` solo para las
	/// redirect URIs (FR-029…FR-034); el resto es `InvalidClientMetadata`.
	pub fn validate(
		draft: ClientMetadataDraft,
		ctx: &ValidationContext<'_>,
	) -> Result<Self, DomainError> {
		// Desestructurar sin `..` obliga a decidir qué hacer con cada campo
		// nuevo del borrador.
		let ClientMetadataDraft {
			redirect_uris,
			grant_types,
			response_types,
			token_endpoint_auth_method,
			token_endpoint_auth_signing_alg,
			scope,
			application_type,
			client_name,
			contacts,
			software_id,
			software_version,
			logo_uri,
			client_uri,
			policy_uri,
			tos_uri,
			jwks,
			jwks_uri,
			id_token_signed_response_alg,
			subject_type,
			sector_identifier_uri,
			id_token_encrypted_response_alg,
			id_token_encrypted_response_enc,
			userinfo_signed_response_alg,
			userinfo_encrypted_response_alg,
			userinfo_encrypted_response_enc,
			request_object_signing_alg,
			request_object_encryption_alg,
			request_object_encryption_enc,
			request_uris,
			post_logout_redirect_uris,
		} = draft;
		let policy = ctx.algorithm_policy;

		// FR-035, FR-036
		let application_type =
			parse_or_default(application_type.as_deref(), ApplicationType::parse)?;
		// FR-015…FR-020 (BR-012)
		let (grant_types, response_types) =
			grant_and_response_types(grant_types.as_deref(), response_types.as_deref())?;
		// FR-023, FR-024 (BR-015)
		let token_endpoint_auth_method = parse_or_default(
			token_endpoint_auth_method.as_deref(),
			TokenEndpointAuthMethod::parse,
		)?;
		// FR-021, FR-022, FR-040, FR-101 (BR-002, BR-003)
		let requested_scope = requested_scopes(scope.as_deref())?;
		check_client_credentials(
			&grant_types,
			token_endpoint_auth_method,
			ctx.origin,
			requested_scope.as_ref(),
		)?;
		// FR-029…FR-034 (BR-016)
		let redirect_uris =
			parse_redirect_uris(redirect_uris.as_deref(), &grant_types, application_type)?;
		// FR-027, FR-028 (BR-014): ausente = se aceptan todos los del catálogo
		let token_endpoint_auth_signing_alg = token_endpoint_auth_signing_alg
			.as_deref()
			.map(|raw| resolve_signing("token_endpoint_auth_signing_alg", raw, policy))
			.transpose()?;
		// FR-025, FR-026, FR-052
		let jwks_source = parse_jwks_source(jwks, jwks_uri.as_deref(), token_endpoint_auth_method)?;
		// FR-037…FR-039, FR-100 (BR-006, BR-021, D-7, D-24)
		let scope = ctx.scope_catalog.effective_scopes(
			requested_scope.as_ref(),
			ctx.trust_level,
			token_endpoint_auth_method,
		);
		// FR-041…FR-044 (BR-013, BR-014)
		let id_token_signed_response_alg = match id_token_signed_response_alg.as_deref() {
			Some(raw) => resolve_signing("id_token_signed_response_alg", raw, policy)?,
			None => SigningAlg::default(),
		};
		let subject_type = parse_or_default(subject_type.as_deref(), SubjectType::parse)?;
		// FR-045…FR-048 (D-3)
		let id_token_encryption = resolve_encryption(
			(
				"id_token_encrypted_response_alg",
				"id_token_encrypted_response_enc",
			),
			id_token_encrypted_response_alg.as_deref(),
			id_token_encrypted_response_enc.as_deref(),
			policy,
		)?;
		let userinfo_encryption = resolve_encryption(
			(
				"userinfo_encrypted_response_alg",
				"userinfo_encrypted_response_enc",
			),
			userinfo_encrypted_response_alg.as_deref(),
			userinfo_encrypted_response_enc.as_deref(),
			policy,
		)?;
		let request_object_encryption = resolve_encryption(
			(
				"request_object_encryption_alg",
				"request_object_encryption_enc",
			),
			request_object_encryption_alg.as_deref(),
			request_object_encryption_enc.as_deref(),
			policy,
		)?;
		if (id_token_encryption.is_some() || userinfo_encryption.is_some()) && jwks_source.is_none()
		{
			return Err(invalid(
				"FR-048: cifrar el ID token o userinfo exige jwks o jwks_uri",
			));
		}
		// FR-049 (D-4)
		let userinfo_signed_response_alg = resolve_optional_signing(
			"userinfo_signed_response_alg",
			userinfo_signed_response_alg.as_deref(),
			policy,
		)?;
		let request_object_signing_alg = resolve_optional_signing(
			"request_object_signing_alg",
			request_object_signing_alg.as_deref(),
			policy,
		)?;
		// FR-050
		let request_uris = parse_request_uris(request_uris.as_deref(), request_object_signing_alg)?;
		// FR-051, FR-093 (D-5)
		let post_logout_redirect_uris = parse_post_logout_redirect_uris(
			post_logout_redirect_uris.as_deref(),
			token_endpoint_auth_method,
			policy,
		)?;
		// FR-052
		let logo_uri = parse_optional_url("logo_uri", logo_uri.as_deref())?;
		let client_uri = parse_optional_url("client_uri", client_uri.as_deref())?;
		let policy_uri = parse_optional_url("policy_uri", policy_uri.as_deref())?;
		let tos_uri = parse_optional_url("tos_uri", tos_uri.as_deref())?;
		let sector_identifier_uri =
			parse_optional_url("sector_identifier_uri", sector_identifier_uri.as_deref())?;

		Ok(Self {
			redirect_uris,
			grant_types,
			response_types,
			token_endpoint_auth_method,
			token_endpoint_auth_signing_alg,
			scope,
			application_type,
			client_name,
			contacts: contacts.unwrap_or_default(),
			software_id,
			software_version,
			logo_uri,
			client_uri,
			policy_uri,
			tos_uri,
			jwks_source,
			id_token_signed_response_alg,
			subject_type,
			sector_identifier_uri,
			id_token_encryption,
			userinfo_signed_response_alg,
			userinfo_encryption,
			request_object_signing_alg,
			request_object_encryption,
			request_uris,
			post_logout_redirect_uris,
		})
	}

	/// Copia con los scopes recortados a los `allowed` (FR-082). Solo quita:
	/// nunca añade scopes. Visible solo para el agregado `Client`.
	pub(super) fn trimmed_to(&self, allowed: &ScopeSet) -> Self {
		Self {
			scope: self.scope.intersect(allowed),
			..self.clone()
		}
	}

	/// Extrae los metadatos como valores primitivos para guardarlos (D-36).
	pub fn to_primitives(&self) -> ClientMetadataPrimitives {
		let encryption = |pair: &Option<EncryptionAlgorithms>| {
			pair.as_ref().map(|pair| EncryptionPrimitives {
				alg: pair.alg().to_owned(),
				enc: pair.enc().to_owned(),
			})
		};
		let url = |url: &Option<AbsoluteUrl>| url.as_ref().map(|url| url.as_str().to_owned());
		ClientMetadataPrimitives {
			redirect_uris: self
				.redirect_uris
				.iter()
				.map(|uri| uri.as_str().to_owned())
				.collect(),
			grant_types: self
				.grant_types
				.iter()
				.map(|grant| grant.as_str().to_owned())
				.collect(),
			response_types: self
				.response_types
				.iter()
				.map(|response| response.as_str().to_owned())
				.collect(),
			token_endpoint_auth_method: self.token_endpoint_auth_method.as_str().to_owned(),
			token_endpoint_auth_signing_alg: self
				.token_endpoint_auth_signing_alg
				.map(|alg| alg.as_str().to_owned()),
			scope: self
				.scope
				.iter()
				.map(|scope| scope.as_str().to_owned())
				.collect(),
			application_type: self.application_type.as_str().to_owned(),
			client_name: self.client_name.clone(),
			contacts: self.contacts.clone(),
			software_id: self.software_id.clone(),
			software_version: self.software_version.clone(),
			logo_uri: url(&self.logo_uri),
			client_uri: url(&self.client_uri),
			policy_uri: url(&self.policy_uri),
			tos_uri: url(&self.tos_uri),
			jwks: self.jwks().map(|jwks| jwks.as_value().clone()),
			jwks_uri: self.jwks_uri().map(|uri| uri.as_str().to_owned()),
			id_token_signed_response_alg: self.id_token_signed_response_alg.as_str().to_owned(),
			subject_type: self.subject_type.as_str().to_owned(),
			sector_identifier_uri: url(&self.sector_identifier_uri),
			id_token_encryption: encryption(&self.id_token_encryption),
			userinfo_signed_response_alg: self
				.userinfo_signed_response_alg
				.map(|alg| alg.as_str().to_owned()),
			userinfo_encryption: encryption(&self.userinfo_encryption),
			request_object_signing_alg: self
				.request_object_signing_alg
				.map(|alg| alg.as_str().to_owned()),
			request_object_encryption: encryption(&self.request_object_encryption),
			request_uris: self
				.request_uris
				.iter()
				.map(|uri| uri.as_str().to_owned())
				.collect(),
			post_logout_redirect_uris: self
				.post_logout_redirect_uris
				.iter()
				.map(|uri| uri.as_str().to_owned())
				.collect(),
		}
	}

	/// Rehidrata metadatos ya guardados (D-36). A diferencia de `validate`,
	/// **no** reaplica las políticas (catálogo de scopes, `AlgorithmPolicy`,
	/// origen, reglas por tipo de aplicación, coherencia entre campos): lo
	/// guardado ya las cumplía cuando se aceptó y la política puede haber
	/// cambiado desde entonces. Solo exige que cada valor sea estructuralmente
	/// válido (un enum conocido, una URL, un JWK Set bien formado).
	pub fn from_primitives(primitives: ClientMetadataPrimitives) -> Result<Self, DomainError> {
		// Desestructurar sin `..` obliga a decidir qué hacer con cada campo
		// nuevo.
		let ClientMetadataPrimitives {
			redirect_uris,
			grant_types,
			response_types,
			token_endpoint_auth_method,
			token_endpoint_auth_signing_alg,
			scope,
			application_type,
			client_name,
			contacts,
			software_id,
			software_version,
			logo_uri,
			client_uri,
			policy_uri,
			tos_uri,
			jwks,
			jwks_uri,
			id_token_signed_response_alg,
			subject_type,
			sector_identifier_uri,
			id_token_encryption,
			userinfo_signed_response_alg,
			userinfo_encryption,
			request_object_signing_alg,
			request_object_encryption,
			request_uris,
			post_logout_redirect_uris,
		} = primitives;

		let optional_url = |raw: Option<String>| raw.as_deref().map(AbsoluteUrl::parse).transpose();
		let encryption = |pair: Option<EncryptionPrimitives>| {
			pair.map(|pair| EncryptionAlgorithms::new(pair.alg, pair.enc))
		};
		let jwks_source = match (jwks, jwks_uri) {
			(Some(_), Some(_)) => {
				return Err(invalid("jwks y jwks_uri guardados a la vez"));
			}
			(Some(value), None) => Some(JwksSource::Inline(Jwks::from_value(value)?)),
			(None, Some(uri)) => Some(JwksSource::Uri(AbsoluteUrl::parse(&uri)?)),
			(None, None) => None,
		};
		let scope = ScopeSet::new(
			scope
				.iter()
				.map(|raw| Scope::parse(raw))
				.collect::<Result<Vec<_>, _>>()?,
		);
		Ok(Self {
			redirect_uris: RedirectUris::restore(&redirect_uris)?,
			grant_types: grant_types
				.iter()
				.map(|raw| GrantType::parse(raw))
				.collect::<Result<_, _>>()?,
			response_types: response_types
				.iter()
				.map(|raw| ResponseType::parse(raw))
				.collect::<Result<_, _>>()?,
			token_endpoint_auth_method: TokenEndpointAuthMethod::parse(
				&token_endpoint_auth_method,
			)?,
			token_endpoint_auth_signing_alg: token_endpoint_auth_signing_alg
				.as_deref()
				.map(SigningAlg::parse)
				.transpose()?,
			scope,
			application_type: ApplicationType::parse(&application_type)?,
			client_name,
			contacts,
			software_id,
			software_version,
			logo_uri: optional_url(logo_uri)?,
			client_uri: optional_url(client_uri)?,
			policy_uri: optional_url(policy_uri)?,
			tos_uri: optional_url(tos_uri)?,
			jwks_source,
			id_token_signed_response_alg: SigningAlg::parse(&id_token_signed_response_alg)?,
			subject_type: SubjectType::parse(&subject_type)?,
			sector_identifier_uri: optional_url(sector_identifier_uri)?,
			id_token_encryption: encryption(id_token_encryption),
			userinfo_signed_response_alg: userinfo_signed_response_alg
				.as_deref()
				.map(OptionalSigningAlg::parse)
				.transpose()?,
			userinfo_encryption: encryption(userinfo_encryption),
			request_object_signing_alg: request_object_signing_alg
				.as_deref()
				.map(OptionalSigningAlg::parse)
				.transpose()?,
			request_object_encryption: encryption(request_object_encryption),
			request_uris: request_uris
				.iter()
				.map(|raw| AbsoluteUrl::parse(raw))
				.collect::<Result<_, _>>()?,
			post_logout_redirect_uris: post_logout_redirect_uris
				.iter()
				.map(|raw| PostLogoutRedirectUri::restore(raw))
				.collect::<Result<_, _>>()?,
		})
	}

	pub fn redirect_uris(&self) -> &RedirectUris {
		&self.redirect_uris
	}

	pub fn grant_types(&self) -> &[GrantType] {
		&self.grant_types
	}

	pub fn response_types(&self) -> &[ResponseType] {
		&self.response_types
	}

	pub fn token_endpoint_auth_method(&self) -> TokenEndpointAuthMethod {
		self.token_endpoint_auth_method
	}

	/// `None` = se aceptan RS256 y ES256 (FR-027).
	pub fn token_endpoint_auth_signing_alg(&self) -> Option<SigningAlg> {
		self.token_endpoint_auth_signing_alg
	}

	/// Scopes efectivamente registrados (tras el recorte).
	pub fn scope(&self) -> &ScopeSet {
		&self.scope
	}

	pub fn application_type(&self) -> ApplicationType {
		self.application_type
	}

	pub fn client_name(&self) -> Option<&str> {
		self.client_name.as_deref()
	}

	pub fn contacts(&self) -> &[String] {
		&self.contacts
	}

	pub fn software_id(&self) -> Option<&str> {
		self.software_id.as_deref()
	}

	pub fn software_version(&self) -> Option<&str> {
		self.software_version.as_deref()
	}

	pub fn logo_uri(&self) -> Option<&AbsoluteUrl> {
		self.logo_uri.as_ref()
	}

	pub fn client_uri(&self) -> Option<&AbsoluteUrl> {
		self.client_uri.as_ref()
	}

	pub fn policy_uri(&self) -> Option<&AbsoluteUrl> {
		self.policy_uri.as_ref()
	}

	pub fn tos_uri(&self) -> Option<&AbsoluteUrl> {
		self.tos_uri.as_ref()
	}

	/// Claves públicas del cliente: por valor o por referencia (excluyentes).
	pub fn jwks_source(&self) -> Option<&JwksSource> {
		self.jwks_source.as_ref()
	}

	pub fn jwks(&self) -> Option<&Jwks> {
		match &self.jwks_source {
			Some(JwksSource::Inline(jwks)) => Some(jwks),
			_ => None,
		}
	}

	pub fn jwks_uri(&self) -> Option<&AbsoluteUrl> {
		match &self.jwks_source {
			Some(JwksSource::Uri(uri)) => Some(uri),
			_ => None,
		}
	}

	pub fn id_token_signed_response_alg(&self) -> SigningAlg {
		self.id_token_signed_response_alg
	}

	pub fn subject_type(&self) -> SubjectType {
		self.subject_type
	}

	pub fn sector_identifier_uri(&self) -> Option<&AbsoluteUrl> {
		self.sector_identifier_uri.as_ref()
	}

	pub fn id_token_encryption(&self) -> Option<&EncryptionAlgorithms> {
		self.id_token_encryption.as_ref()
	}

	pub fn userinfo_signed_response_alg(&self) -> Option<OptionalSigningAlg> {
		self.userinfo_signed_response_alg
	}

	pub fn userinfo_encryption(&self) -> Option<&EncryptionAlgorithms> {
		self.userinfo_encryption.as_ref()
	}

	pub fn request_object_signing_alg(&self) -> Option<OptionalSigningAlg> {
		self.request_object_signing_alg
	}

	pub fn request_object_encryption(&self) -> Option<&EncryptionAlgorithms> {
		self.request_object_encryption.as_ref()
	}

	pub fn request_uris(&self) -> &[AbsoluteUrl] {
		&self.request_uris
	}

	pub fn post_logout_redirect_uris(&self) -> &[PostLogoutRedirectUri] {
		&self.post_logout_redirect_uris
	}
}

fn invalid(detail: &str) -> DomainError {
	DomainError::invalid_client_metadata(detail)
}

/// Valor del metadato o, si falta, el `Default` del tipo (el valor por
/// defecto del SPEC).
fn parse_or_default<T: Default>(
	raw: Option<&str>,
	parse: fn(&str) -> Result<T, DomainError>,
) -> Result<T, DomainError> {
	raw.map_or_else(|| Ok(T::default()), parse)
}

/// Parsea cada elemento y descarta repetidos conservando el primer orden.
fn parse_unique<T: PartialEq>(
	raws: &[String],
	parse: fn(&str) -> Result<T, DomainError>,
) -> Result<Vec<T>, DomainError> {
	let mut parsed: Vec<T> = Vec::with_capacity(raws.len());
	for raw in raws {
		let value = parse(raw)?;
		if !parsed.contains(&value) {
			parsed.push(value);
		}
	}
	Ok(parsed)
}

/// FR-015…FR-020.
fn grant_and_response_types(
	grant_types: Option<&[String]>,
	response_types: Option<&[String]>,
) -> Result<(Vec<GrantType>, Vec<ResponseType>), DomainError> {
	let grant_types = match grant_types {
		None => vec![GrantType::AuthorizationCode],
		Some([]) => return Err(invalid("grant_types no puede ser una lista vacía")),
		Some(raws) => parse_unique(raws, GrantType::parse)?,
	};
	let response_types = match response_types {
		None => vec![ResponseType::Code],
		Some(raws) => parse_unique(raws, ResponseType::parse)?,
	};
	let authorization_code = grant_types.contains(&GrantType::AuthorizationCode);
	let code = response_types.contains(&ResponseType::Code);
	if authorization_code && !code {
		return Err(invalid(
			"FR-019: authorization_code exige el response type code",
		));
	}
	if code && !authorization_code {
		return Err(invalid(
			"FR-020: el response type code exige el grant type authorization_code",
		));
	}
	Ok((grant_types, response_types))
}

/// BR-002, BR-003 (FR-021, FR-022, FR-040, FR-101).
fn check_client_credentials(
	grant_types: &[GrantType],
	method: TokenEndpointAuthMethod,
	origin: RegistrationOrigin,
	requested_scope: Option<&ScopeSet>,
) -> Result<(), DomainError> {
	if !grant_types.contains(&GrantType::ClientCredentials) {
		return Ok(());
	}
	// FR-101: sin initial access token solo pidiendo exactamente `ssf.manage`.
	let ssf_exception = method.is_confidential() && requested_scope.is_some_and(is_only_ssf_manage);
	if !origin.allows_client_credentials() && !ssf_exception {
		return Err(invalid(
			"BR-002: un cliente de registro abierto no puede usar client_credentials",
		));
	}
	if !method.is_confidential() {
		return Err(invalid(
			"BR-003: client_credentials exige un cliente confidencial",
		));
	}
	Ok(())
}

/// FR-029…FR-034.
fn parse_redirect_uris(
	raws: Option<&[String]>,
	grant_types: &[GrantType],
	application_type: ApplicationType,
) -> Result<RedirectUris, DomainError> {
	let raws = raws.unwrap_or_default();
	if raws.is_empty() && grant_types.contains(&GrantType::AuthorizationCode) {
		return Err(DomainError::invalid_redirect_uri(
			"FR-029: authorization_code exige al menos una redirect URI",
		));
	}
	RedirectUris::parse(raws, application_type)
}

/// FR-025, FR-026, FR-052.
fn parse_jwks_source(
	jwks: Option<Jwks>,
	jwks_uri: Option<&str>,
	method: TokenEndpointAuthMethod,
) -> Result<Option<JwksSource>, DomainError> {
	let source = match (jwks, jwks_uri) {
		(Some(_), Some(_)) => {
			return Err(invalid("FR-026: jwks y jwks_uri son excluyentes"));
		}
		(Some(jwks), None) => Some(JwksSource::Inline(jwks)),
		(None, Some(uri)) => Some(JwksSource::Uri(parse_url("jwks_uri", uri)?)),
		(None, None) => None,
	};
	if method == TokenEndpointAuthMethod::PrivateKeyJwt && source.is_none() {
		return Err(invalid("FR-025: private_key_jwt exige jwks o jwks_uri"));
	}
	Ok(source)
}

/// Scopes pedidos; `None` si faltan o la lista está vacía (FR-039, D-24).
fn requested_scopes(requested: Option<&[String]>) -> Result<Option<ScopeSet>, DomainError> {
	match requested {
		Some(raws) if !raws.is_empty() => Ok(Some(ScopeSet::new(
			raws.iter()
				.map(|raw| Scope::parse(raw))
				.collect::<Result<Vec<_>, _>>()?,
		))),
		_ => Ok(None),
	}
}

/// FR-045…FR-047 para un par `*_alg` / `*_enc`.
fn resolve_encryption(
	(alg_name, enc_name): (&str, &str),
	alg: Option<&str>,
	enc: Option<&str>,
	policy: &AlgorithmPolicy,
) -> Result<Option<EncryptionAlgorithms>, DomainError> {
	let Some(alg) = alg else {
		return match enc {
			Some(_) => Err(DomainError::invalid_client_metadata(format!(
				"FR-046: {enc_name} exige {alg_name}"
			))),
			None => Ok(None),
		};
	};
	if !policy.allows_encryption_alg(alg) {
		return Err(DomainError::invalid_client_metadata(format!(
			"FR-045: {alg_name} no admitido: {alg:?}"
		)));
	}
	let enc = enc.unwrap_or_else(|| policy.default_enc());
	if !policy.allows_encryption_enc(enc) {
		return Err(DomainError::invalid_client_metadata(format!(
			"FR-045: {enc_name} no admitido: {enc:?}"
		)));
	}
	Ok(Some(EncryptionAlgorithms::new(alg, enc)))
}

/// FR-028, FR-042: firma real (RS256, ES256, EdDSA) según la política, que
/// sale del catálogo de `key-management`.
fn resolve_signing(
	name: &str,
	raw: &str,
	policy: &AlgorithmPolicy,
) -> Result<SigningAlg, DomainError> {
	let alg = SigningAlg::parse(raw)?;
	if !policy.allows_signing_alg(alg) {
		return Err(DomainError::invalid_client_metadata(format!(
			"FR-042: {name} no admitido: {raw:?}"
		)));
	}
	Ok(alg)
}

/// FR-049: `none`, RS256, ES256 y EdDSA según la política.
fn resolve_optional_signing(
	name: &str,
	raw: Option<&str>,
	policy: &AlgorithmPolicy,
) -> Result<Option<OptionalSigningAlg>, DomainError> {
	let Some(raw) = raw else {
		return Ok(None);
	};
	let alg = OptionalSigningAlg::parse(raw)?;
	if !policy.allows_optional_signing_alg(alg) {
		return Err(DomainError::invalid_client_metadata(format!(
			"FR-049: {name} no admitido: {raw:?}"
		)));
	}
	Ok(Some(alg))
}

/// FR-050: URL absoluta; `https` salvo que el request object esté firmado de
/// forma verificable (cualquier firma distinta de `none`).
fn parse_request_uris(
	raws: Option<&[String]>,
	request_object_signing_alg: Option<OptionalSigningAlg>,
) -> Result<Vec<AbsoluteUrl>, DomainError> {
	let mut uris: Vec<AbsoluteUrl> = Vec::new();
	for raw in raws.unwrap_or_default() {
		let uri = parse_url("request_uris", raw)?;
		if !uris.contains(&uri) {
			uris.push(uri);
		}
	}
	let verifiable_signature = request_object_signing_alg.is_some_and(|alg| alg.is_signed());
	if !verifiable_signature && uris.iter().any(|uri| !uri.is_https()) {
		return Err(invalid(
			"FR-050: request_uris exige https salvo con request object firmado (no `none`)",
		));
	}
	Ok(uris)
}

/// FR-051 y FR-093: `http` nunca en clientes públicos (método `none`); en
/// confidenciales solo si la política lo permite.
fn parse_post_logout_redirect_uris(
	raws: Option<&[String]>,
	method: TokenEndpointAuthMethod,
	policy: &AlgorithmPolicy,
) -> Result<Vec<PostLogoutRedirectUri>, DomainError> {
	let mut uris: Vec<PostLogoutRedirectUri> = Vec::new();
	for raw in raws.unwrap_or_default() {
		let uri = PostLogoutRedirectUri::parse(raw)?;
		if uri.is_http() {
			if !method.is_confidential() {
				return Err(invalid(
					"FR-051: un cliente público no puede registrar http en post_logout_redirect_uris",
				));
			}
			if !policy.allow_http_post_logout_for_confidential() {
				return Err(invalid(
					"FR-093: la política rechaza http en post_logout_redirect_uris",
				));
			}
		}
		if !uris.contains(&uri) {
			uris.push(uri);
		}
	}
	Ok(uris)
}

/// FR-052.
fn parse_url(field: &str, raw: &str) -> Result<AbsoluteUrl, DomainError> {
	AbsoluteUrl::parse(raw).map_err(|_| {
		DomainError::invalid_client_metadata(format!(
			"FR-052: {field} debe ser una URL absoluta http o https: {raw:?}"
		))
	})
}

fn parse_optional_url(field: &str, raw: Option<&str>) -> Result<Option<AbsoluteUrl>, DomainError> {
	raw.map(|raw| parse_url(field, raw)).transpose()
}

#[cfg(test)]
mod tests {
	use super::*;
	use crate::client_registry::domain::client::test_support::{
		Env, catalog_with_x, native_public_draft, rsa_jwks, strings, valid_draft, validate,
	};
	use crate::shared_kernel::ArgumentKind;

	fn ok(draft: ClientMetadataDraft) -> ClientMetadata {
		validate(draft).expect("debía aceptarse")
	}

	fn assert_invalid_metadata(draft: ClientMetadataDraft) {
		let error = validate(draft).expect_err("debía rechazarse");
		assert_eq!(
			error.argument_kind(),
			Some(ArgumentKind::InvalidClientMetadata),
			"{error}"
		);
	}

	fn assert_invalid_redirect(draft: ClientMetadataDraft) {
		let error = validate(draft).expect_err("debía rechazarse");
		assert_eq!(
			error.argument_kind(),
			Some(ArgumentKind::InvalidRedirectUri),
			"{error}"
		);
	}

	fn with_token_origin(draft: ClientMetadataDraft) -> Result<ClientMetadata, DomainError> {
		Env::mvp().validate(draft, RegistrationOrigin::Token)
	}

	fn policy_with_encryption() -> AlgorithmPolicy {
		AlgorithmPolicy::default_mvp().with_encryption(["RSA-OAEP"], ["A128CBC-HS256", "A256GCM"])
	}

	fn validate_with_encryption(draft: ClientMetadataDraft) -> Result<ClientMetadata, DomainError> {
		Env::mvp()
			.with_policy(policy_with_encryption())
			.validate(draft, RegistrationOrigin::Open)
	}

	// ---- Valores por defecto -------------------------------------------

	#[test]
	fn fr015_missing_grant_types_defaults_to_authorization_code() {
		assert_eq!(
			ok(valid_draft()).grant_types(),
			&[GrantType::AuthorizationCode]
		);
	}

	#[test]
	fn fr016_missing_response_types_defaults_to_code() {
		assert_eq!(ok(valid_draft()).response_types(), &[ResponseType::Code]);
	}

	#[test]
	fn fr023_missing_auth_method_defaults_to_client_secret_basic() {
		assert_eq!(
			ok(valid_draft()).token_endpoint_auth_method(),
			TokenEndpointAuthMethod::ClientSecretBasic
		);
	}

	#[test]
	fn fr035_missing_application_type_defaults_to_web_and_applies_web_rules() {
		assert_eq!(ok(valid_draft()).application_type(), ApplicationType::Web);
		// FR-035 + FR-033: sin application_type un loopback 127.0.0.1 se rechaza.
		assert_invalid_redirect(ClientMetadataDraft {
			redirect_uris: Some(strings(&["http://127.0.0.1:51004/cb"])),
			..valid_draft()
		});
	}

	#[test]
	fn fr041_missing_id_token_alg_defaults_to_rs256() {
		assert_eq!(
			ok(valid_draft()).id_token_signed_response_alg(),
			SigningAlg::Rs256
		);
	}

	#[test]
	fn fr043_missing_subject_type_defaults_to_public() {
		assert_eq!(ok(valid_draft()).subject_type(), SubjectType::Public);
	}

	// ---- Grant types y response types (FR-017…FR-022) ------------------

	#[test]
	fn fr017_br012_a_supported_grant_combination_is_accepted() {
		let metadata = ok(ClientMetadataDraft {
			grant_types: Some(strings(&["authorization_code", "refresh_token"])),
			response_types: Some(strings(&["code"])),
			..valid_draft()
		});
		assert_eq!(
			metadata.grant_types(),
			&[GrantType::AuthorizationCode, GrantType::RefreshToken]
		);
	}

	#[test]
	fn fr017_br012_unsupported_grant_types_are_rejected() {
		for bad in [
			vec!["authorization_code", "implicit"],
			vec!["password"],
			vec!["urn:ietf:params:oauth:grant-type:device_code"],
		] {
			assert_invalid_metadata(ClientMetadataDraft {
				grant_types: Some(strings(&bad)),
				..valid_draft()
			});
		}
	}

	// Decisión de modelado (a confirmar): `grant_types: []` no es «ausente».
	#[test]
	fn an_empty_grant_types_list_is_rejected() {
		assert_invalid_metadata(ClientMetadataDraft {
			grant_types: Some(Vec::new()),
			response_types: Some(Vec::new()),
			..valid_draft()
		});
	}

	#[test]
	fn duplicated_grant_and_response_types_are_collapsed() {
		let metadata = ok(ClientMetadataDraft {
			grant_types: Some(strings(&["authorization_code", "authorization_code"])),
			response_types: Some(strings(&["code", "code"])),
			..valid_draft()
		});
		assert_eq!(metadata.grant_types().len(), 1);
		assert_eq!(metadata.response_types().len(), 1);
	}

	#[test]
	fn fr018_br012_response_types_other_than_code_are_rejected() {
		for bad in [vec!["token"], vec!["id_token"], vec!["code", "id_token"]] {
			assert_invalid_metadata(ClientMetadataDraft {
				response_types: Some(strings(&bad)),
				..valid_draft()
			});
		}
	}

	#[test]
	fn fr019_authorization_code_without_response_type_code_is_rejected() {
		assert_invalid_metadata(ClientMetadataDraft {
			grant_types: Some(strings(&["authorization_code"])),
			response_types: Some(Vec::new()),
			..valid_draft()
		});
	}

	#[test]
	fn fr020_fr016_response_type_code_without_authorization_code_is_rejected() {
		// `response_types` ausente se completa con ["code"] y choca con FR-020.
		assert_invalid_metadata(ClientMetadataDraft {
			grant_types: Some(strings(&["refresh_token"])),
			..valid_draft()
		});
	}

	#[test]
	fn fr021_br002_an_open_registration_cannot_ask_for_client_credentials() {
		for grants in [
			vec!["client_credentials"],
			vec!["authorization_code", "client_credentials"],
		] {
			assert_invalid_metadata(ClientMetadataDraft {
				grant_types: Some(strings(&grants)),
				response_types: Some(if grants.len() == 1 {
					Vec::new()
				} else {
					strings(&["code"])
				}),
				..valid_draft()
			});
		}
	}

	#[test]
	fn fr040_br002_the_open_origin_rule_also_applies_to_updates() {
		// Una actualización valida con el origen guardado del cliente.
		let draft = ClientMetadataDraft {
			grant_types: Some(strings(&["authorization_code", "client_credentials"])),
			..valid_draft()
		};
		let error = Env::mvp()
			.validate(draft.clone(), RegistrationOrigin::Open)
			.expect_err("origen abierto");
		assert_eq!(
			error.argument_kind(),
			Some(ArgumentKind::InvalidClientMetadata)
		);
		assert!(
			Env::mvp()
				.validate(draft, RegistrationOrigin::Token)
				.is_ok()
		);
	}

	#[test]
	fn fr040_an_origin_token_client_keeps_client_credentials_on_update() {
		let metadata = with_token_origin(ClientMetadataDraft {
			grant_types: Some(strings(&["client_credentials"])),
			response_types: Some(Vec::new()),
			client_name: Some("Bot de WhatsApp".to_owned()),
			redirect_uris: None,
			..valid_draft()
		})
		.expect("origen con token");
		assert_eq!(metadata.grant_types(), &[GrantType::ClientCredentials]);
	}

	#[test]
	fn br003_client_credentials_is_accepted_for_confidential_clients_with_token() {
		for method in ["client_secret_basic", "client_secret_post"] {
			assert!(
				with_token_origin(ClientMetadataDraft {
					grant_types: Some(strings(&["client_credentials"])),
					response_types: Some(Vec::new()),
					token_endpoint_auth_method: Some(method.to_owned()),
					redirect_uris: None,
					..valid_draft()
				})
				.is_ok(),
				"{method}"
			);
		}
		assert!(
			with_token_origin(ClientMetadataDraft {
				grant_types: Some(strings(&["client_credentials"])),
				response_types: Some(Vec::new()),
				token_endpoint_auth_method: Some("private_key_jwt".to_owned()),
				jwks: Some(rsa_jwks()),
				redirect_uris: None,
				..valid_draft()
			})
			.is_ok()
		);
	}

	#[test]
	fn fr016_fr020_a_machine_to_machine_client_without_response_types_fails() {
		let error = with_token_origin(ClientMetadataDraft {
			grant_types: Some(strings(&["client_credentials"])),
			redirect_uris: None,
			..valid_draft()
		})
		.expect_err("falta response_types: []");
		assert_eq!(
			error.argument_kind(),
			Some(ArgumentKind::InvalidClientMetadata)
		);
	}

	#[test]
	fn fr022_br003_client_credentials_with_method_none_is_rejected_even_with_token() {
		let error = with_token_origin(ClientMetadataDraft {
			grant_types: Some(strings(&["client_credentials"])),
			response_types: Some(Vec::new()),
			token_endpoint_auth_method: Some("none".to_owned()),
			redirect_uris: None,
			..valid_draft()
		})
		.expect_err("cliente público");
		assert_eq!(
			error.argument_kind(),
			Some(ArgumentKind::InvalidClientMetadata)
		);
	}

	// ---- Autenticación y claves (FR-024…FR-028, FR-052) ---------------

	#[test]
	fn fr024_br015_unsupported_auth_methods_are_rejected() {
		for bad in ["client_secret_jwt", "tls_client_auth", "secreto"] {
			assert_invalid_metadata(ClientMetadataDraft {
				token_endpoint_auth_method: Some(bad.to_owned()),
				..valid_draft()
			});
		}
	}

	#[test]
	fn fr024_br015_all_supported_auth_methods_are_accepted() {
		for method in ["client_secret_basic", "client_secret_post"] {
			ok(ClientMetadataDraft {
				token_endpoint_auth_method: Some(method.to_owned()),
				..valid_draft()
			});
		}
		ok(ClientMetadataDraft {
			token_endpoint_auth_method: Some("private_key_jwt".to_owned()),
			jwks: Some(rsa_jwks()),
			..valid_draft()
		});
		ok(native_public_draft());
	}

	#[test]
	fn fr025_private_key_jwt_requires_jwks_or_jwks_uri() {
		assert_invalid_metadata(ClientMetadataDraft {
			token_endpoint_auth_method: Some("private_key_jwt".to_owned()),
			..valid_draft()
		});
	}

	#[test]
	fn fr025_private_key_jwt_accepts_keys_by_value_or_by_reference() {
		let by_value = ok(ClientMetadataDraft {
			token_endpoint_auth_method: Some("private_key_jwt".to_owned()),
			jwks: Some(rsa_jwks()),
			..valid_draft()
		});
		assert!(matches!(
			by_value.jwks_source(),
			Some(JwksSource::Inline(_))
		));
		assert!(by_value.jwks().is_some());
		assert!(by_value.jwks_uri().is_none());

		let by_uri = ok(ClientMetadataDraft {
			token_endpoint_auth_method: Some("private_key_jwt".to_owned()),
			jwks_uri: Some("https://panel.ejemplo.co/jwks.json".to_owned()),
			..valid_draft()
		});
		assert!(matches!(by_uri.jwks_source(), Some(JwksSource::Uri(_))));
		assert_eq!(
			by_uri.jwks_uri().map(AbsoluteUrl::as_str),
			Some("https://panel.ejemplo.co/jwks.json")
		);
	}

	#[test]
	fn fr026_jwks_and_jwks_uri_together_are_rejected() {
		assert_invalid_metadata(ClientMetadataDraft {
			token_endpoint_auth_method: Some("private_key_jwt".to_owned()),
			jwks: Some(rsa_jwks()),
			jwks_uri: Some("https://panel.ejemplo.co/jwks.json".to_owned()),
			..valid_draft()
		});
	}

	// FR-092 (accesibilidad) es de la aplicación; aquí solo se valida la URL (FR-052).
	#[test]
	fn fr052_fr092_jwks_uri_is_only_validated_as_a_url_here() {
		ok(ClientMetadataDraft {
			jwks_uri: Some("https://inaccesible.invalid/jwks.json".to_owned()),
			..valid_draft()
		});
		assert_invalid_metadata(ClientMetadataDraft {
			jwks_uri: Some("/jwks.json".to_owned()),
			..valid_draft()
		});
	}

	#[test]
	fn fr027_br014_without_signing_alg_both_rs256_and_es256_are_accepted() {
		let metadata = ok(ClientMetadataDraft {
			token_endpoint_auth_method: Some("private_key_jwt".to_owned()),
			jwks: Some(rsa_jwks()),
			..valid_draft()
		});
		assert_eq!(metadata.token_endpoint_auth_signing_alg(), None);
	}

	#[test]
	fn fr028_br014_token_endpoint_auth_signing_alg_admits_only_rs256_and_es256() {
		for (alg, expected) in [
			("RS256", Some(SigningAlg::Rs256)),
			("ES256", Some(SigningAlg::Es256)),
			("HS256", None),
			("PS256", None),
			("none", None),
		] {
			let result = validate(ClientMetadataDraft {
				token_endpoint_auth_method: Some("private_key_jwt".to_owned()),
				jwks: Some(rsa_jwks()),
				token_endpoint_auth_signing_alg: Some(alg.to_owned()),
				..valid_draft()
			});
			match expected {
				Some(parsed) => assert_eq!(
					result.expect(alg).token_endpoint_auth_signing_alg(),
					Some(parsed)
				),
				None => assert_eq!(
					result.expect_err(alg).argument_kind(),
					Some(ArgumentKind::InvalidClientMetadata),
					"{alg}"
				),
			}
		}
	}

	fn catalog_policy() -> AlgorithmPolicy {
		let strings = |values: &[&str]| values.iter().map(|v| (*v).to_owned()).collect();
		AlgorithmPolicy::from_catalog(&crate::client_registry::domain::AlgorithmCatalog {
			id_token_and_client_auth_signing_algs: strings(&["RS256", "ES256", "EdDSA"]),
			userinfo_and_request_object_signing_algs: strings(&["none", "RS256", "ES256", "EdDSA"]),
			encryption_algs: strings(&["RSA-OAEP", "RSA-OAEP-256"]),
			encryption_encs: strings(&["A128CBC-HS256", "A256GCM"]),
		})
	}

	fn eddsa_draft() -> ClientMetadataDraft {
		ClientMetadataDraft {
			token_endpoint_auth_method: Some("private_key_jwt".to_owned()),
			jwks: Some(rsa_jwks()),
			token_endpoint_auth_signing_alg: Some("EdDSA".to_owned()),
			id_token_signed_response_alg: Some("EdDSA".to_owned()),
			userinfo_signed_response_alg: Some("EdDSA".to_owned()),
			request_object_signing_alg: Some("EdDSA".to_owned()),
			..valid_draft()
		}
	}

	// FR-030 (key-management): con la política del catálogo EdDSA se admite
	// en las cuatro firmas; con la política por defecto, no
	#[test]
	fn fr030_eddsa_is_admitted_only_when_the_policy_lists_it() {
		let from_catalog = Env::mvp().with_policy(catalog_policy());
		let metadata = from_catalog
			.validate(eddsa_draft(), RegistrationOrigin::Open)
			.expect("el catálogo admite EdDSA");
		assert_eq!(
			metadata.token_endpoint_auth_signing_alg(),
			Some(SigningAlg::EdDsa)
		);
		assert_eq!(metadata.id_token_signed_response_alg(), SigningAlg::EdDsa);
		let error = validate(eddsa_draft()).expect_err("la política por defecto no lo admite");
		assert_eq!(
			error.argument_kind(),
			Some(ArgumentKind::InvalidClientMetadata)
		);
	}

	// FR-030: cada campo de firma se comprueba contra la política
	#[test]
	fn fr030_each_signing_field_is_checked_against_the_policy() {
		for field in [
			"token_endpoint_auth_signing_alg",
			"id_token_signed_response_alg",
		] {
			let mut draft = ClientMetadataDraft {
				token_endpoint_auth_method: Some("private_key_jwt".to_owned()),
				jwks: Some(rsa_jwks()),
				..valid_draft()
			};
			match field {
				"token_endpoint_auth_signing_alg" => {
					draft.token_endpoint_auth_signing_alg = Some("EdDSA".to_owned());
				}
				_ => draft.id_token_signed_response_alg = Some("EdDSA".to_owned()),
			}
			assert!(validate(draft).is_err(), "{field}");
		}
	}

	// ---- Redirect URIs (FR-029…FR-036) --------------------------------

	#[test]
	fn fr029_authorization_code_without_redirect_uris_is_an_invalid_redirect_uri() {
		for redirect_uris in [None, Some(Vec::new())] {
			assert_invalid_redirect(ClientMetadataDraft {
				redirect_uris,
				..valid_draft()
			});
		}
	}

	#[test]
	fn fr029_redirect_uris_are_optional_without_authorization_code() {
		let metadata = with_token_origin(ClientMetadataDraft {
			grant_types: Some(strings(&["client_credentials"])),
			response_types: Some(Vec::new()),
			redirect_uris: None,
			..valid_draft()
		})
		.expect("sin authorization_code");
		assert!(metadata.redirect_uris().is_empty());
	}

	#[test]
	fn fr030_fr031_fr032_br016_invalid_redirect_uris_are_invalid_redirect_uri_errors() {
		for bad in [
			"/callback",
			"panel.ejemplo.co/callback",
			"https://panel.ejemplo.co/callback#inicio",
			"https://*.ejemplo.co/callback",
			"https://panel.ejemplo.co/*",
		] {
			assert_invalid_redirect(ClientMetadataDraft {
				redirect_uris: Some(strings(&[bad])),
				..valid_draft()
			});
		}
	}

	#[test]
	fn fr033_br016_web_clients_accept_https_and_http_localhost_only() {
		for good in [
			"https://panel.ejemplo.co/callback",
			"http://localhost/callback",
			"http://localhost:3000/callback",
		] {
			ok(ClientMetadataDraft {
				redirect_uris: Some(strings(&[good])),
				..valid_draft()
			});
		}
		for bad in [
			"http://panel.ejemplo.co/callback",
			"http://127.0.0.1:3000/callback",
			"co.yimall.app:/callback",
		] {
			assert_invalid_redirect(ClientMetadataDraft {
				redirect_uris: Some(strings(&[bad])),
				..valid_draft()
			});
		}
	}

	#[test]
	fn fr033_a_single_invalid_redirect_uri_rejects_the_whole_list() {
		assert_invalid_redirect(ClientMetadataDraft {
			redirect_uris: Some(strings(&[
				"https://panel.ejemplo.co/callback",
				"http://panel.ejemplo.co/otro",
			])),
			..valid_draft()
		});
	}

	#[test]
	fn fr034_br016_native_clients_accept_https_loopback_and_private_schemes() {
		for good in [
			"https://app.ejemplo.co/cb",
			"http://127.0.0.1:51004/cb",
			"http://[::1]:51004/cb",
			"co.yimall.app:/callback",
		] {
			ok(ClientMetadataDraft {
				redirect_uris: Some(strings(&[good])),
				..native_public_draft()
			});
		}
		for bad in ["http://app.ejemplo.co/cb", "http://localhost:51004/cb"] {
			assert_invalid_redirect(ClientMetadataDraft {
				redirect_uris: Some(strings(&[bad])),
				..native_public_draft()
			});
		}
	}

	#[test]
	fn d25_native_clients_reject_dangerous_private_schemes() {
		assert_invalid_redirect(ClientMetadataDraft {
			redirect_uris: Some(strings(&["javascript:alert(1)"])),
			..native_public_draft()
		});
	}

	#[test]
	fn fr036_unknown_application_types_are_rejected() {
		assert_invalid_metadata(ClientMetadataDraft {
			application_type: Some("desktop".to_owned()),
			..valid_draft()
		});
	}

	// ---- Scopes (FR-037…FR-039) ---------------------------------------

	#[test]
	fn fr037_fr038_br021_base_scopes_are_registered_unchanged() {
		let metadata = ok(ClientMetadataDraft {
			scope: Some(strings(&["openid", "profile", "email"])),
			..valid_draft()
		});
		assert_eq!(
			metadata.scope().to_space_delimited(),
			"openid profile email"
		);
	}

	#[test]
	fn fr037_fr038_br006_a_scope_outside_the_catalog_is_trimmed_not_rejected() {
		let metadata = ok(ClientMetadataDraft {
			scope: Some(strings(&["openid", "profile", "scope-inexistente"])),
			..valid_draft()
		});
		assert_eq!(metadata.scope().to_space_delimited(), "openid profile");
	}

	#[test]
	fn fr037_br021_a_non_base_catalog_scope_is_trimmed_for_third_parties_only() {
		let env = Env::mvp().with_catalog(catalog_with_x());
		let draft = ClientMetadataDraft {
			scope: Some(strings(&["openid", "X"])),
			..valid_draft()
		};
		let third_party = ClientMetadata::validate(
			draft.clone(),
			&env.context(RegistrationOrigin::Open, TrustLevel::ThirdParty),
		)
		.unwrap();
		assert_eq!(third_party.scope().to_space_delimited(), "openid");

		let first_party = ClientMetadata::validate(
			draft,
			&env.context(RegistrationOrigin::Open, TrustLevel::FirstParty),
		)
		.unwrap();
		assert_eq!(first_party.scope().to_space_delimited(), "openid X");
	}

	#[test]
	fn br017_trimming_uses_the_catalog_of_the_context() {
		// Con el catálogo del MVP, `X` no existe y se recorta aunque sea nivel propio.
		let metadata = ClientMetadata::validate(
			ClientMetadataDraft {
				scope: Some(strings(&["openid", "X"])),
				..valid_draft()
			},
			&Env::mvp().context(RegistrationOrigin::Open, TrustLevel::FirstParty),
		)
		.unwrap();
		assert_eq!(metadata.scope().to_space_delimited(), "openid");
	}

	#[test]
	fn fr039_without_scopes_the_base_scopes_are_assigned() {
		let metadata = ok(valid_draft());
		for scope in ["openid", "email", "profile"] {
			assert!(
				metadata.scope().iter().any(|s| s.as_str() == scope),
				"{scope}"
			);
		}
		assert_eq!(metadata.scope().len(), 3);
	}

	// D-24: lista vacía = ausente
	#[test]
	fn d24_an_empty_scope_list_is_treated_as_absent() {
		assert_eq!(
			ok(ClientMetadataDraft {
				scope: Some(Vec::new()),
				..valid_draft()
			})
			.scope()
			.len(),
			3
		);
	}

	// D-7: si se recortan todos, el conjunto queda vacío
	#[test]
	fn d7_when_every_requested_scope_is_trimmed_the_set_is_empty() {
		let metadata = ok(ClientMetadataDraft {
			scope: Some(strings(&["scope-inexistente"])),
			..valid_draft()
		});
		assert!(metadata.scope().is_empty());
	}

	#[test]
	fn a_malformed_scope_token_is_an_invalid_client_metadata() {
		assert_invalid_metadata(ClientMetadataDraft {
			scope: Some(strings(&["open id"])),
			..valid_draft()
		});
	}

	// ---- OIDC: firma, subject_type, URLs (FR-041…FR-044, FR-052) -------

	#[test]
	fn fr042_br014_id_token_alg_admits_only_rs256_and_es256() {
		for alg in ["RS256", "ES256"] {
			ok(ClientMetadataDraft {
				id_token_signed_response_alg: Some(alg.to_owned()),
				..valid_draft()
			});
		}
		for alg in ["HS256", "PS256", "none"] {
			assert_invalid_metadata(ClientMetadataDraft {
				id_token_signed_response_alg: Some(alg.to_owned()),
				..valid_draft()
			});
		}
	}

	#[test]
	fn fr044_br013_pairwise_subject_type_is_rejected() {
		assert_invalid_metadata(ClientMetadataDraft {
			subject_type: Some("pairwise".to_owned()),
			..valid_draft()
		});
		assert_eq!(
			ok(ClientMetadataDraft {
				subject_type: Some("public".to_owned()),
				..valid_draft()
			})
			.subject_type(),
			SubjectType::Public
		);
	}

	#[test]
	fn fr052_informative_absolute_urls_are_accepted_and_kept_verbatim() {
		let metadata = ok(ClientMetadataDraft {
			logo_uri: Some("https://panel.ejemplo.co/logo.png".to_owned()),
			client_uri: Some("https://panel.ejemplo.co".to_owned()),
			policy_uri: Some("https://panel.ejemplo.co/privacidad".to_owned()),
			tos_uri: Some("https://panel.ejemplo.co/terminos".to_owned()),
			sector_identifier_uri: Some("https://panel.ejemplo.co/sector.json".to_owned()),
			..valid_draft()
		});
		assert_eq!(
			metadata.client_uri().map(AbsoluteUrl::as_str),
			Some("https://panel.ejemplo.co")
		);
		assert!(metadata.logo_uri().is_some());
		assert!(metadata.policy_uri().is_some());
		assert!(metadata.tos_uri().is_some());
		assert!(metadata.sector_identifier_uri().is_some());
	}

	#[test]
	fn fr052_non_absolute_urls_are_rejected() {
		type Set = fn(&mut ClientMetadataDraft, String);
		let cases: [(&str, Set, &str); 6] = [
			("logo_uri", |d, v| d.logo_uri = Some(v), "/logo.png"),
			(
				"client_uri",
				|d, v| d.client_uri = Some(v),
				"panel.ejemplo.co",
			),
			(
				"policy_uri",
				|d, v| d.policy_uri = Some(v),
				"privacidad.html",
			),
			("tos_uri", |d, v| d.tos_uri = Some(v), "terminos"),
			("jwks_uri", |d, v| d.jwks_uri = Some(v), "/jwks.json"),
			(
				"sector_identifier_uri",
				|d, v| d.sector_identifier_uri = Some(v),
				"sector.json",
			),
		];
		for (name, set, value) in cases {
			let mut draft = valid_draft();
			set(&mut draft, value.to_owned());
			let error = validate(draft).expect_err(name);
			assert_eq!(
				error.argument_kind(),
				Some(ArgumentKind::InvalidClientMetadata),
				"{name}"
			);
		}
	}

	#[test]
	fn free_text_fields_are_kept_and_contacts_default_to_empty() {
		let metadata = ok(ClientMetadataDraft {
			client_name: Some("Panel de flota".to_owned()),
			contacts: Some(strings(&["flota@ejemplo.co"])),
			software_id: Some("panel".to_owned()),
			software_version: Some("2.1".to_owned()),
			..valid_draft()
		});
		assert_eq!(metadata.client_name(), Some("Panel de flota"));
		assert_eq!(metadata.contacts(), ["flota@ejemplo.co".to_owned()]);
		assert_eq!(metadata.software_id(), Some("panel"));
		assert_eq!(metadata.software_version(), Some("2.1"));

		let bare = ok(valid_draft());
		assert_eq!(bare.client_name(), None);
		assert!(bare.contacts().is_empty());
	}

	// ---- Cifrado (FR-045…FR-048, D-3) ----------------------------------

	#[test]
	fn fr045_d3_encryption_is_rejected_while_no_algorithm_is_admitted() {
		for draft in [
			ClientMetadataDraft {
				id_token_encrypted_response_alg: Some("RSA-OAEP".to_owned()),
				jwks: Some(rsa_jwks()),
				..valid_draft()
			},
			ClientMetadataDraft {
				userinfo_encrypted_response_alg: Some("RSA-OAEP".to_owned()),
				jwks: Some(rsa_jwks()),
				..valid_draft()
			},
			ClientMetadataDraft {
				request_object_encryption_alg: Some("RSA-OAEP".to_owned()),
				..valid_draft()
			},
		] {
			assert_invalid_metadata(draft);
		}
	}

	#[test]
	fn fr045_an_unadmitted_alg_or_enc_is_rejected_with_a_configured_policy() {
		assert!(
			validate_with_encryption(ClientMetadataDraft {
				id_token_encrypted_response_alg: Some("RSA-OAEP".to_owned()),
				id_token_encrypted_response_enc: Some("A256GCM".to_owned()),
				jwks: Some(rsa_jwks()),
				..valid_draft()
			})
			.is_ok()
		);
		for (alg, enc) in [("RSA1_5", "A256GCM"), ("RSA-OAEP", "A192GCM")] {
			let error = validate_with_encryption(ClientMetadataDraft {
				id_token_encrypted_response_alg: Some(alg.to_owned()),
				id_token_encrypted_response_enc: Some(enc.to_owned()),
				jwks: Some(rsa_jwks()),
				..valid_draft()
			})
			.expect_err("no admitido");
			assert_eq!(
				error.argument_kind(),
				Some(ArgumentKind::InvalidClientMetadata)
			);
		}
	}

	#[test]
	fn fr046_an_enc_without_its_alg_is_rejected() {
		for draft in [
			ClientMetadataDraft {
				id_token_encrypted_response_enc: Some("A128CBC-HS256".to_owned()),
				..valid_draft()
			},
			ClientMetadataDraft {
				userinfo_encrypted_response_enc: Some("A128CBC-HS256".to_owned()),
				..valid_draft()
			},
			ClientMetadataDraft {
				request_object_encryption_enc: Some("A128CBC-HS256".to_owned()),
				..valid_draft()
			},
		] {
			let error = validate_with_encryption(draft).expect_err("enc sin alg");
			assert_eq!(
				error.argument_kind(),
				Some(ArgumentKind::InvalidClientMetadata)
			);
		}
	}

	#[test]
	fn fr047_a_missing_enc_defaults_to_a128cbc_hs256() {
		let metadata = validate_with_encryption(ClientMetadataDraft {
			request_object_encryption_alg: Some("RSA-OAEP".to_owned()),
			..valid_draft()
		})
		.unwrap();
		let pair = metadata.request_object_encryption().expect("cifrado");
		assert_eq!(pair.alg(), "RSA-OAEP");
		assert_eq!(pair.enc(), "A128CBC-HS256");
	}

	#[test]
	fn fr047_d3_if_the_default_enc_is_not_admitted_the_request_is_rejected() {
		let policy = AlgorithmPolicy::default_mvp().with_encryption(["RSA-OAEP"], ["A256GCM"]);
		let error = Env::mvp()
			.with_policy(policy)
			.validate(
				ClientMetadataDraft {
					request_object_encryption_alg: Some("RSA-OAEP".to_owned()),
					..valid_draft()
				},
				RegistrationOrigin::Open,
			)
			.expect_err("enc por defecto no admitido");
		assert_eq!(
			error.argument_kind(),
			Some(ArgumentKind::InvalidClientMetadata)
		);
	}

	#[test]
	fn fr048_encrypting_the_id_token_or_userinfo_requires_client_keys() {
		for draft in [
			ClientMetadataDraft {
				id_token_encrypted_response_alg: Some("RSA-OAEP".to_owned()),
				..valid_draft()
			},
			ClientMetadataDraft {
				userinfo_encrypted_response_alg: Some("RSA-OAEP".to_owned()),
				..valid_draft()
			},
		] {
			let error = validate_with_encryption(draft).expect_err("sin claves");
			assert_eq!(
				error.argument_kind(),
				Some(ArgumentKind::InvalidClientMetadata)
			);
		}
	}

	#[test]
	fn fr048_client_keys_by_value_or_by_reference_satisfy_the_requirement() {
		for keys in [
			ClientMetadataDraft {
				jwks: Some(rsa_jwks()),
				..valid_draft()
			},
			ClientMetadataDraft {
				jwks_uri: Some("https://panel.ejemplo.co/jwks.json".to_owned()),
				..valid_draft()
			},
		] {
			let metadata = validate_with_encryption(ClientMetadataDraft {
				userinfo_encrypted_response_alg: Some("RSA-OAEP".to_owned()),
				..keys
			})
			.unwrap();
			assert!(metadata.userinfo_encryption().is_some());
			assert!(metadata.id_token_encryption().is_none());
		}
	}

	#[test]
	fn fr048_request_object_encryption_does_not_require_client_keys() {
		let metadata = validate_with_encryption(ClientMetadataDraft {
			request_object_encryption_alg: Some("RSA-OAEP".to_owned()),
			request_object_encryption_enc: Some("A128CBC-HS256".to_owned()),
			..valid_draft()
		})
		.expect("sin jwks");
		assert!(metadata.jwks_source().is_none());
	}

	// ---- Firma de userinfo y request objects (FR-049, D-4) -------------

	#[test]
	fn fr049_d4_none_rs256_and_es256_are_admitted() {
		for alg in ["none", "RS256", "ES256"] {
			let metadata = ok(ClientMetadataDraft {
				userinfo_signed_response_alg: Some(alg.to_owned()),
				request_object_signing_alg: Some(alg.to_owned()),
				..valid_draft()
			});
			assert_eq!(
				metadata.userinfo_signed_response_alg().map(|a| a.as_str()),
				Some(alg)
			);
			assert_eq!(
				metadata.request_object_signing_alg().map(|a| a.as_str()),
				Some(alg)
			);
		}
	}

	#[test]
	fn fr049_other_signing_algorithms_are_rejected() {
		for alg in ["HS256", "PS256", "RS512"] {
			assert_invalid_metadata(ClientMetadataDraft {
				userinfo_signed_response_alg: Some(alg.to_owned()),
				..valid_draft()
			});
			assert_invalid_metadata(ClientMetadataDraft {
				request_object_signing_alg: Some(alg.to_owned()),
				..valid_draft()
			});
		}
	}

	#[test]
	fn fr049_the_admitted_set_comes_from_the_policy() {
		let policy = AlgorithmPolicy::default_mvp()
			.with_optional_signing_algs([OptionalSigningAlg::Signed(SigningAlg::Rs256)]);
		let error = Env::mvp()
			.with_policy(policy)
			.validate(
				ClientMetadataDraft {
					userinfo_signed_response_alg: Some("none".to_owned()),
					..valid_draft()
				},
				RegistrationOrigin::Open,
			)
			.expect_err("none ya no está admitido");
		assert_eq!(
			error.argument_kind(),
			Some(ArgumentKind::InvalidClientMetadata)
		);
	}

	// ---- request_uris (FR-050) -----------------------------------------

	#[test]
	fn fr050_request_uris_must_be_absolute_urls() {
		for bad in ["/solicitudes/req-1.jwt", "panel.ejemplo.co/req-1.jwt"] {
			assert_invalid_metadata(ClientMetadataDraft {
				request_object_signing_alg: Some("none".to_owned()),
				request_uris: Some(strings(&[bad])),
				..valid_draft()
			});
		}
	}

	#[test]
	fn fr050_http_request_uris_need_a_verifiable_signature() {
		for signing in [Some("none".to_owned()), None] {
			assert_invalid_metadata(ClientMetadataDraft {
				request_object_signing_alg: signing,
				request_uris: Some(strings(&["http://panel.ejemplo.co/solicitudes/req-1.jwt"])),
				..valid_draft()
			});
		}
		for alg in ["RS256", "ES256"] {
			ok(ClientMetadataDraft {
				request_object_signing_alg: Some(alg.to_owned()),
				request_uris: Some(strings(&["http://panel.ejemplo.co/solicitudes/req-1.jwt"])),
				..valid_draft()
			});
		}
	}

	#[test]
	fn fr050_https_request_uris_are_always_registered() {
		for signing in [Some("none".to_owned()), None] {
			let metadata = ok(ClientMetadataDraft {
				request_object_signing_alg: signing,
				request_uris: Some(strings(&["https://panel.ejemplo.co/solicitudes/req-1.jwt"])),
				..valid_draft()
			});
			assert_eq!(metadata.request_uris().len(), 1);
		}
	}

	// ---- post_logout_redirect_uris (FR-051, FR-093, D-5) -----------------

	#[test]
	fn fr051_post_logout_redirect_uris_must_be_absolute() {
		assert_invalid_metadata(ClientMetadataDraft {
			post_logout_redirect_uris: Some(strings(&["/sesion-cerrada"])),
			..valid_draft()
		});
	}

	#[test]
	fn fr051_a_public_client_cannot_register_http_post_logout_uris() {
		assert_invalid_metadata(ClientMetadataDraft {
			post_logout_redirect_uris: Some(strings(&["http://app.ejemplo.co/sesion-cerrada"])),
			..native_public_draft()
		});
	}

	#[test]
	fn fr051_a_public_client_accepts_https_and_alternative_schemes() {
		for good in [
			"https://app.ejemplo.co/sesion-cerrada",
			"co.yimall.app:/sesion-cerrada",
		] {
			let metadata = ok(ClientMetadataDraft {
				post_logout_redirect_uris: Some(strings(&[good])),
				..native_public_draft()
			});
			assert_eq!(metadata.post_logout_redirect_uris()[0].as_str(), good);
		}
	}

	#[test]
	fn fr093_d5_http_post_logout_uris_of_confidential_clients_are_rejected_by_default() {
		assert_invalid_metadata(ClientMetadataDraft {
			post_logout_redirect_uris: Some(strings(&["http://panel.ejemplo.co/sesion-cerrada"])),
			..valid_draft()
		});
	}

	#[test]
	fn fr093_d5_the_policy_can_allow_http_post_logout_uris_for_confidential_clients() {
		let env = Env::mvp().with_policy(
			AlgorithmPolicy::default_mvp().with_allow_http_post_logout_for_confidential(true),
		);
		let draft = ClientMetadataDraft {
			post_logout_redirect_uris: Some(strings(&["http://panel.ejemplo.co/sesion-cerrada"])),
			..valid_draft()
		};
		assert!(env.validate(draft, RegistrationOrigin::Open).is_ok());

		// Aun así, un cliente público nunca puede (FR-051).
		let public = ClientMetadataDraft {
			post_logout_redirect_uris: Some(strings(&["http://app.ejemplo.co/sesion-cerrada"])),
			..native_public_draft()
		};
		assert!(env.validate(public, RegistrationOrigin::Open).is_err());
	}

	// ---- Inmutabilidad y recorte posterior -------------------------------

	#[test]
	fn trimmed_to_keeps_only_the_allowed_scopes_and_never_adds_any() {
		let env = Env::mvp().with_catalog(catalog_with_x());
		let metadata = ClientMetadata::validate(
			ClientMetadataDraft {
				scope: Some(strings(&["openid", "profile", "X"])),
				..valid_draft()
			},
			&env.context(RegistrationOrigin::Open, TrustLevel::FirstParty),
		)
		.unwrap();
		assert_eq!(metadata.scope().to_space_delimited(), "openid profile X");

		let base = env.catalog.allowed_for(
			TrustLevel::ThirdParty,
			metadata.token_endpoint_auth_method(),
		);
		let trimmed = metadata.trimmed_to(&base);
		assert_eq!(trimmed.scope().to_space_delimited(), "openid profile");
		// El original no cambia y el resto de campos se conserva.
		assert_eq!(metadata.scope().to_space_delimited(), "openid profile X");
		assert_eq!(trimmed.redirect_uris(), metadata.redirect_uris());
		assert_eq!(trimmed.grant_types(), metadata.grant_types());
	}
}
