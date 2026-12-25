//! Contents and signature of the tokens (US-012), shared by every grant.

use std::sync::Arc;

use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use serde_json::{Map, Value, json};
use sha2::{Digest, Sha256, Sha512};

use super::ports::{
	Entropy, ProfileClaims, RegisteredClient, SigningAlg, TokenSigner, Transaction, random,
};
use super::{ClientCrypto, record, user_claim};
use crate::authorization::domain::{
	ACCESS_TOKEN_SECS, AccessToken, AccessTokenOrigin, Audience, AuditContext, AuditEvent,
	AuditFact, ID_TOKEN_SECS, Jti, NewAccessToken, Nonce, RequestedClaims, ResourceSet, Scope,
	ScopeSet, TokenEvent, TokenSubject, UserAuthentication,
};
use crate::shared_kernel::{DomainError, Timestamp};

/// The user a token is issued for.
#[derive(Debug, Clone, Copy)]
pub struct UserGrant<'a> {
	pub authentication: &'a UserAuthentication,
	pub profile: &'a ProfileClaims,
	/// Only at the code exchange (FR-069, FR-076).
	pub nonce: Option<&'a Nonce>,
}

/// What a grant decided to issue.
#[derive(Debug, Clone)]
pub struct TokenGrant<'a> {
	pub client: &'a RegisteredClient,
	pub scopes: &'a ScopeSet,
	/// Already narrowed to what this request asked (FR-023).
	pub resources: &'a ResourceSet,
	pub claims: &'a RequestedClaims,
	pub origin: AccessTokenOrigin,
	/// `None` with `client_credentials`.
	pub user: Option<UserGrant<'a>>,
}

/// `Debug` is not derived: these are credentials.
pub struct IssuedTokens {
	pub access_token: String,
	/// Present with a user and `openid`.
	pub id_token: Option<String>,
	pub expires_in: i64,
}

pub struct TokenIssuer {
	signer: Arc<dyn TokenSigner>,
	crypto: ClientCrypto,
	entropy: Arc<dyn Entropy>,
	issuer: String,
}

impl TokenIssuer {
	pub fn new(
		signer: Arc<dyn TokenSigner>,
		crypto: ClientCrypto,
		entropy: Arc<dyn Entropy>,
		issuer: String,
	) -> Self {
		Self {
			signer,
			crypto,
			entropy,
			issuer,
		}
	}

	/// Signs (and encrypts) the tokens, records the access token and audits
	/// what was issued (FR-115). Nothing is kept unless the caller commits: an
	/// error here must drop the transaction, so the grant is not spent.
	pub async fn issue(
		&self,
		tx: &mut dyn Transaction,
		grant: TokenGrant<'_>,
		now: Timestamp,
		context: &AuditContext,
	) -> Result<IssuedTokens, DomainError> {
		let subject = match grant.user {
			Some(user) => TokenSubject::User(user.authentication.sub.clone()),
			None => TokenSubject::Client(grant.client.client_id.clone()),
		};
		let audience = Audience::of(grant.resources, grant.scopes, &self.issuer);
		let jti = self.jti()?;
		let access_token = self
			.access_token(&grant, &subject, &audience, &jti, now)
			.await?;
		let (id_token, id_token_jti) = match grant.user {
			Some(user) if grant.scopes.contains(Scope::OPENID) => {
				let jti = self.jti()?;
				let token = self
					.id_token(&grant, user, &access_token, &jti, now)
					.await?;
				(Some(token), Some(jti))
			}
			_ => (None, None),
		};
		let mut record_of = AccessToken::issue(
			NewAccessToken {
				jti,
				client_id: grant.client.client_id.clone(),
				subject,
				scopes: grant.scopes.clone(),
				audience,
				origin: grant.origin,
				authentication: grant.user.map(|user| user.authentication.clone()),
				claims: grant.claims.clone(),
				id_token_jti,
			},
			now,
		);
		tx.access_tokens().insert(&record_of).await?;
		record_issued(tx, record_of.pull_events(), context).await?;
		Ok(IssuedTokens {
			access_token,
			id_token,
			expires_in: ACCESS_TOKEN_SECS,
		})
	}

	fn jti(&self) -> Result<Jti, DomainError> {
		Ok(Jti::from_entropy(random(self.entropy.as_ref())?))
	}

	/// RFC 9068, FR-073 to FR-075.
	async fn access_token(
		&self,
		grant: &TokenGrant<'_>,
		subject: &TokenSubject,
		audience: &Audience,
		jti: &Jti,
		now: Timestamp,
	) -> Result<String, DomainError> {
		let mut claims = json!({
			"iss": self.issuer,
			"sub": subject.as_str(),
			"aud": audience.values(),
			"client_id": grant.client.client_id.as_str(),
			"iat": now.epoch_secs(),
			"exp": now.plus_secs(ACCESS_TOKEN_SECS).epoch_secs(),
			"jti": jti.as_str(),
			"scope": grant.scopes.to_string(),
		});
		if let Some(user) = grant.user {
			claims["auth_time"] = json!(user.authentication.auth_time.epoch_secs());
			claims["acr"] = json!(user.authentication.acr.as_str());
		}
		self.signer
			.sign(
				SigningAlg::Rs256,
				Some("at+jwt"),
				claims.to_string().as_bytes(),
			)
			.await
	}

	/// FR-076 to FR-080. `sid` names the session for a later logout.
	async fn id_token(
		&self,
		grant: &TokenGrant<'_>,
		user: UserGrant<'_>,
		access_token: &str,
		jti: &Jti,
		now: Timestamp,
	) -> Result<String, DomainError> {
		let client = grant.client;
		let authentication = user.authentication;
		let mut claims = Map::new();
		// The claims of the account first: they never replace a protocol one.
		for requested in &grant.claims.id_token {
			if let Some(value) = user_claim(user.profile, &requested.name) {
				claims.insert(requested.name.clone(), value);
			}
		}
		let protocol = [
			("iss", json!(self.issuer)),
			("sub", json!(authentication.sub.as_str())),
			("aud", json!(client.client_id.as_str())),
			("iat", json!(now.epoch_secs())),
			("exp", json!(now.plus_secs(ID_TOKEN_SECS).epoch_secs())),
			("jti", json!(jti.as_str())),
			("auth_time", json!(authentication.auth_time.epoch_secs())),
			("acr", json!(authentication.acr.as_str())),
			("amr", json!(authentication.amr.values())),
			("sid", json!(authentication.sid.as_str())),
			("at_hash", json!(at_hash(client.id_token_alg, access_token))),
		];
		for (name, value) in protocol {
			claims.insert(name.to_owned(), value);
		}
		if let Some(nonce) = user.nonce {
			claims.insert("nonce".to_owned(), json!(nonce.as_str()));
		}
		let signed = self
			.signer
			.sign(
				client.id_token_alg,
				Some("JWT"),
				Value::Object(claims).to_string().as_bytes(),
			)
			.await?;
		match client.id_token_encryption {
			Some(with) => self
				.crypto
				.encrypt(signed.as_bytes(), Some("JWT"), with, &client.keys)
				.await
				.map_err(|_| DomainError::unavailable("cannot encrypt the ID token")),
			None => Ok(signed),
		}
	}
}

/// OpenID Connect Core 3.1.3.6: the left half of the hash of the signature
/// algorithm of the ID token (SHA-512 for Ed25519).
fn at_hash(alg: SigningAlg, access_token: &str) -> String {
	let digest = match alg {
		SigningAlg::Rs256 | SigningAlg::Es256 => Sha256::digest(access_token).to_vec(),
		SigningAlg::EdDsa => Sha512::digest(access_token).to_vec(),
	};
	URL_SAFE_NO_PAD.encode(&digest[..digest.len() / 2])
}

/// Audits the issuances among the events of an aggregate (FR-115).
pub async fn record_issued(
	tx: &mut dyn Transaction,
	events: Vec<TokenEvent>,
	context: &AuditContext,
) -> Result<(), DomainError> {
	for event in events {
		if let TokenEvent::Issued(issued) = event {
			let at = issued.at;
			record(tx, &AuditEvent::new(AuditFact::Issued(issued), at, context)).await?;
		}
	}
	Ok(())
}
