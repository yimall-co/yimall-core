//! ACL de «Mi cuenta» (BR-018): `authorization` como cliente OpenID Connect
//! propio y la API del usuario final de `consent-and-grants`, las dos en
//! proceso. El navegador sí recorre el flujo normal: solo el canje del código
//! y la introspección no salen del proceso.

use std::net::IpAddr;
use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use serde_json::Value;
use url::form_urlencoded;

use crate::authorization::application::{
	Introspection, RequestForm, TokenCall, TokenEndpoint, TokenOutcome,
};
use crate::authorization::domain::{Acr, TokenSubject};
use crate::consent_and_grants::application::{ApiError, UserGrants};
use crate::consent_and_grants::domain as consent;
use crate::consent_and_grants::interface::http::descriptions::describe;
use crate::identity_and_accounts::application::ports::{
	AccountSignIn, ConnectedApplication, ConnectedApplications, PageSession, RedeemError,
	SENSITIVE_MAX_AGE_SECS, SignInAttempt,
};
use crate::identity_and_accounts::domain::{AccountId, SecretText};
use crate::shared_kernel::{DomainError, Timestamp};

/// Espera máxima de `consent-and-grants`: sin respuesta, «Mi cuenta» muestra lo
/// demás (FR-135).
const GRANTS_TIMEOUT: Duration = Duration::from_secs(2);

pub struct AuthorizationSignIn {
	tokens: Arc<TokenEndpoint>,
	introspection: Arc<Introspection>,
	client_id: String,
	redirect_uri: String,
}

impl AuthorizationSignIn {
	/// `client_id`: un cliente público, `propio`, con `redirect_uri`.
	pub fn new(
		tokens: Arc<TokenEndpoint>,
		introspection: Arc<Introspection>,
		client_id: String,
		redirect_uri: String,
	) -> Self {
		Self {
			tokens,
			introspection,
			client_id,
			redirect_uri,
		}
	}
}

/// El `nonce` de un ID token recibido directamente de `authorization` en este
/// proceso: no hace falta verificar su firma (OpenID Connect Core, 3.1.3.7).
fn nonce_of(id_token: &str) -> Option<String> {
	let payload = URL_SAFE_NO_PAD.decode(id_token.split('.').nth(1)?).ok()?;
	let claims: Value = serde_json::from_slice(&payload).ok()?;
	claims.get("nonce")?.as_str().map(str::to_owned)
}

#[async_trait]
impl AccountSignIn for AuthorizationSignIn {
	fn authorization_location(&self, attempt: &SignInAttempt) -> String {
		let mut query = form_urlencoded::Serializer::new(String::new());
		query
			.append_pair("response_type", "code")
			.append_pair("client_id", &self.client_id)
			.append_pair("redirect_uri", &self.redirect_uri)
			.append_pair("scope", "openid")
			.append_pair("state", &attempt.state)
			.append_pair("nonce", &attempt.nonce)
			.append_pair("code_challenge", &attempt.code_challenge)
			.append_pair("code_challenge_method", "S256");
		if attempt.recent {
			query.append_pair("max_age", &SENSITIVE_MAX_AGE_SECS.to_string());
		}
		if attempt.second_factor {
			query.append_pair("acr_values", "mfa");
		}
		format!("/authorize?{}", query.finish())
	}

	async fn redeem(
		&self,
		code: &str,
		verifier: &str,
		nonce: &str,
		ip: Option<IpAddr>,
	) -> Result<SecretText, RedeemError> {
		let form = [
			("grant_type", "authorization_code"),
			("client_id", self.client_id.as_str()),
			("redirect_uri", self.redirect_uri.as_str()),
			("code", code),
			("code_verifier", verifier),
		];
		let call = TokenCall {
			well_formed: true,
			form: RequestForm::new(
				form.into_iter()
					.map(|(name, value)| (name.to_owned(), value.to_owned()))
					.collect(),
			),
			authorization: Vec::new(),
			ip,
		};
		match self.tokens.handle(call).await {
			TokenOutcome::Issued(issued) => {
				let same = issued.id_token.as_deref().and_then(nonce_of).as_deref() == Some(nonce);
				if same {
					Ok(SecretText::new(issued.access_token))
				} else {
					Err(RedeemError::Rejected)
				}
			}
			TokenOutcome::Unavailable => Err(RedeemError::Unavailable),
			_ => Err(RedeemError::Rejected),
		}
	}

	async fn session(&self, token: &SecretText) -> Result<Option<PageSession>, DomainError> {
		let active = self.introspection.internal(token.expose()).await?;
		Ok(active
			.filter(|active| active.client_id.as_str() == self.client_id)
			.and_then(|active| {
				let TokenSubject::User(sub) = &active.subject else {
					return None;
				};
				Some(PageSession {
					sub: AccountId::restore(sub.as_str()).ok()?,
					auth_time: Timestamp::from_epoch_secs(active.auth_time?.epoch_secs()),
					second_factor: active.acr? == Acr::Mfa,
				})
			}))
	}
}

pub struct ConsentApplications(UserGrants);

impl ConsentApplications {
	pub fn new(grants: UserGrants) -> Self {
		Self(grants)
	}
}

fn bearer(token: &SecretText) -> String {
	format!("Bearer {}", token.expose())
}

fn no_answer<E>(_: E) -> DomainError {
	DomainError::unavailable("consent-and-grants no respondió")
}

#[async_trait]
impl ConnectedApplications for ConsentApplications {
	async fn list(
		&self,
		token: &SecretText,
	) -> Result<(Vec<ConnectedApplication>, bool), DomainError> {
		let bearer = bearer(token);
		let found = tokio::time::timeout(GRANTS_TIMEOUT, self.0.list(Some(&bearer), None))
			.await
			.map_err(no_answer)?
			.map_err(no_answer)?;
		let applications = found
			.grants
			.into_iter()
			.map(|view| ConnectedApplication {
				client_id: view.grant.key().client_id.as_str().to_owned(),
				name: view.client_name,
				since: view.grant.last_extended_at(),
				permissions: describe(view.grant.permissions()),
			})
			.collect();
		Ok((applications, found.has_more))
	}

	async fn revoke(
		&self,
		token: &SecretText,
		client_id: &str,
		ip: Option<IpAddr>,
	) -> Result<(), DomainError> {
		let bearer = bearer(token);
		let context = consent::RequestContext {
			ip,
			user_agent: None,
		};
		let call = self.0.revoke(Some(&bearer), client_id, &context);
		match tokio::time::timeout(GRANTS_TIMEOUT, call).await {
			Ok(Ok(()) | Err(ApiError::NotFound)) => Ok(()),
			_ => Err(no_answer(())),
		}
	}
}
