//! The fields this context gives `key-management` for the OpenID discovery
//! document (US-018, FR-108). `issuer` is repeated as FR-108 lists it; the
//! one of `key-management` prevails and is the same.

use async_trait::async_trait;
use serde_json::{Map, Value, json};

use super::http::{
	AUTHORIZE_PATH, INTROSPECTION_PATH, LOGOUT_PATH, REVOCATION_PATH, TOKEN_PATH, USERINFO_PATH,
};
use crate::key_management::application::ports::{
	DiscoveryContext, DiscoveryContributor, DiscoveryDocument,
};

pub struct AuthorizationDiscoveryContributor {
	issuer: String,
}

impl AuthorizationDiscoveryContributor {
	pub fn new(issuer: impl Into<String>) -> Self {
		Self {
			issuer: issuer.into(),
		}
	}

	fn fields(&self) -> Map<String, Value> {
		let base = self.issuer.trim_end_matches('/');
		let at = |path: &str| Value::from(format!("{base}{path}"));
		let secret_and_key = [
			"client_secret_basic",
			"client_secret_post",
			"private_key_jwt",
		];
		// `none` is the public client, which introspection does not admit.
		let any_client = [
			"none",
			"client_secret_basic",
			"client_secret_post",
			"private_key_jwt",
		];
		Map::from_iter(
			[
				("issuer", self.issuer.clone().into()),
				("authorization_endpoint", at(AUTHORIZE_PATH)),
				("token_endpoint", at(TOKEN_PATH)),
				("userinfo_endpoint", at(USERINFO_PATH)),
				("revocation_endpoint", at(REVOCATION_PATH)),
				("introspection_endpoint", at(INTROSPECTION_PATH)),
				("end_session_endpoint", at(LOGOUT_PATH)),
				(
					"scopes_supported",
					json!(["openid", "profile", "email", "offline_access", "ssf.manage"]),
				),
				("response_types_supported", json!(["code"])),
				("response_modes_supported", json!(["query"])),
				(
					"grant_types_supported",
					json!(["authorization_code", "refresh_token", "client_credentials"]),
				),
				("code_challenge_methods_supported", json!(["S256"])),
				("token_endpoint_auth_methods_supported", json!(any_client)),
				(
					"revocation_endpoint_auth_methods_supported",
					json!(any_client),
				),
				(
					"introspection_endpoint_auth_methods_supported",
					json!(secret_and_key),
				),
				("subject_types_supported", json!(["public"])),
				(
					"claims_supported",
					json!([
						"sub",
						"iss",
						"aud",
						"exp",
						"iat",
						"auth_time",
						"nonce",
						"acr",
						"amr",
						"email",
						"email_verified",
						"name",
						"given_name",
						"family_name",
						"birthdate",
						"preferred_username",
						"updated_at"
					]),
				),
				("claims_parameter_supported", true.into()),
				("request_parameter_supported", true.into()),
				("request_uri_parameter_supported", false.into()),
				("acr_values_supported", json!(["pwd", "mfa"])),
				(
					"prompt_values_supported",
					json!(["none", "login", "consent", "select_account", "create"]),
				),
				// RFC 9207 (decision D-15): every authorization response has `iss`.
				(
					"authorization_response_iss_parameter_supported",
					true.into(),
				),
			]
			.map(|(name, value)| (name.to_owned(), value)),
		)
	}
}

#[async_trait]
impl DiscoveryContributor for AuthorizationDiscoveryContributor {
	fn context(&self) -> DiscoveryContext {
		DiscoveryContext::Authorization
	}

	async fn contribute(&self, document: DiscoveryDocument) -> Option<Map<String, Value>> {
		match document {
			DiscoveryDocument::OpenIdConfiguration => Some(self.fields()),
			DiscoveryDocument::SsfConfiguration => None,
		}
	}
}
