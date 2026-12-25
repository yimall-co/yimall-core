//! Composición de los documentos de descubrimiento (US-003, FR-028, FR-029,
//! FR-038, FR-041).
//!
//! El gestor de claves aporta `issuer`, `jwks_uri` y las listas de algoritmos
//! (FR-028); cada contexto aporta sus propios campos por el puerto
//! [`DiscoveryContributor`] (FR-029). Si un contexto no los entrega ahora, se
//! usan los últimos que entregó; si **nunca** los entregó, el documento no se
//! publica (503, FR-038 y FR-041).

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use serde_json::{Map, Value};
use thiserror::Error;

use super::AlgorithmCatalog;
use super::ports::{DiscoveryContext, DiscoveryContributor, DiscoveryDocument};

/// El documento no se puede componer.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum DiscoveryError {
	/// Faltan los campos de estos contextos, que nunca los entregaron
	/// (FR-038, FR-041): el documento no se publica (503).
	#[error("faltan los campos de {} contexto(s) que nunca los entregaron", .missing.len())]
	NeverDelivered { missing: Vec<DiscoveryContext> },
	/// Ningún contexto aporta campos al documento (decisión 23): no hay nada
	/// que publicar y el documento no existe (404), no un `{}` vacío.
	#[error("ningún contexto aporta campos a este documento")]
	NotConfigured,
}

/// Qué contextos deben haber entregado campos para cada documento. Un
/// contexto requerido cuyo contributor no entrega (o no está registrado)
/// cuenta como «nunca entregó».
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RequiredContexts {
	pub openid_configuration: Vec<DiscoveryContext>,
	pub ssf_configuration: Vec<DiscoveryContext>,
}

impl RequiredContexts {
	/// Decisión 18: solo cuentan como requeridos los contextos que tienen un
	/// contributor implementado. Siempre `client-registry`
	/// (`registration_endpoint`, FR-029); `authorization` se añade con
	/// [`RequiredContexts::requiring`] cuando está habilitado, para que su
	/// ausencia por configuración no haga permanente el 503.
	pub fn mvp() -> Self {
		Self {
			openid_configuration: vec![DiscoveryContext::ClientRegistry],
			ssf_configuration: Vec::new(),
		}
	}

	/// También exige los campos de `context` en el documento OpenID.
	pub fn requiring(mut self, context: DiscoveryContext) -> Self {
		if !self.openid_configuration.contains(&context) {
			self.openid_configuration.push(context);
		}
		self
	}
}

/// Compone los documentos y recuerda los últimos campos entregados por cada
/// contexto (en memoria del proceso).
pub struct DiscoveryComposer {
	issuer: String,
	catalog: AlgorithmCatalog,
	contributors: Vec<Arc<dyn DiscoveryContributor>>,
	required: RequiredContexts,
	last_known: Mutex<HashMap<(DiscoveryDocument, DiscoveryContext), Map<String, Value>>>,
}

impl DiscoveryComposer {
	pub fn new(
		issuer: impl Into<String>,
		catalog: AlgorithmCatalog,
		contributors: Vec<Arc<dyn DiscoveryContributor>>,
		required: RequiredContexts,
	) -> Self {
		Self {
			issuer: issuer.into(),
			catalog,
			contributors,
			required,
			last_known: Mutex::new(HashMap::new()),
		}
	}

	/// `jwks_uri` = `<IDP_ISSUER>/jwks.json`.
	pub fn jwks_uri(&self) -> String {
		format!("{}/jwks.json", self.issuer.trim_end_matches('/'))
	}

	/// `/.well-known/openid-configuration` (FR-028, FR-029, FR-038).
	pub async fn openid_configuration(&self) -> Result<Value, DiscoveryError> {
		let mut document = self
			.collect(
				DiscoveryDocument::OpenIdConfiguration,
				&self.required.openid_configuration,
			)
			.await?;
		// Los campos propios del gestor mandan sobre los aportados.
		for (name, value) in self.own_openid_fields() {
			document.insert(name.to_owned(), value);
		}
		Ok(Value::Object(document))
	}

	/// `/.well-known/ssf-configuration` (FR-041): solo los campos que aporta
	/// `audit-and-security`. Sin ningún campo aportado por ningún contexto
	/// (decisión 23) el documento no existe: [`DiscoveryError::NotConfigured`].
	pub async fn ssf_configuration(&self) -> Result<Value, DiscoveryError> {
		let fields = self
			.collect(
				DiscoveryDocument::SsfConfiguration,
				&self.required.ssf_configuration,
			)
			.await?;
		if fields.is_empty() {
			return Err(DiscoveryError::NotConfigured);
		}
		Ok(Value::Object(fields))
	}

	fn own_openid_fields(&self) -> Vec<(&'static str, Value)> {
		let list = |values: Vec<String>| Value::from(values);
		let signing = self.catalog.id_token_and_client_auth_signing_algs();
		let optional = self.catalog.userinfo_and_request_object_signing_algs();
		let algs = self.catalog.encryption_algs();
		let encs = self.catalog.encryption_encs();
		vec![
			("issuer", self.issuer.clone().into()),
			("jwks_uri", self.jwks_uri().into()),
			(
				"id_token_signing_alg_values_supported",
				list(signing.clone()),
			),
			(
				"token_endpoint_auth_signing_alg_values_supported",
				list(signing),
			),
			(
				"userinfo_signing_alg_values_supported",
				list(optional.clone()),
			),
			(
				"request_object_signing_alg_values_supported",
				list(optional),
			),
			(
				"id_token_encryption_alg_values_supported",
				list(algs.clone()),
			),
			(
				"id_token_encryption_enc_values_supported",
				list(encs.clone()),
			),
			(
				"userinfo_encryption_alg_values_supported",
				list(algs.clone()),
			),
			(
				"userinfo_encryption_enc_values_supported",
				list(encs.clone()),
			),
			("request_object_encryption_alg_values_supported", list(algs)),
			("request_object_encryption_enc_values_supported", list(encs)),
		]
	}

	/// Reúne los campos de los contextos requeridos y de los registrados:
	/// los de ahora, o los últimos conocidos.
	async fn collect(
		&self,
		document: DiscoveryDocument,
		required: &[DiscoveryContext],
	) -> Result<Map<String, Value>, DiscoveryError> {
		let mut contexts: Vec<DiscoveryContext> = required.to_vec();
		for contributor in &self.contributors {
			if !contexts.contains(&contributor.context()) {
				contexts.push(contributor.context());
			}
		}
		let mut merged = Map::new();
		let mut missing = Vec::new();
		for context in contexts {
			let delivered = match self
				.contributors
				.iter()
				.find(|contributor| contributor.context() == context)
			{
				Some(contributor) => contributor.contribute(document).await,
				None => None,
			};
			let fields = match delivered {
				Some(fields) => {
					self.remember(document, context, &fields);
					Some(fields)
				}
				None => self.recall(document, context),
			};
			match fields {
				Some(fields) => merged.extend(fields),
				None if required.contains(&context) => missing.push(context),
				None => {}
			}
		}
		if missing.is_empty() {
			Ok(merged)
		} else {
			Err(DiscoveryError::NeverDelivered { missing })
		}
	}

	fn remember(
		&self,
		document: DiscoveryDocument,
		context: DiscoveryContext,
		fields: &Map<String, Value>,
	) {
		if let Ok(mut known) = self.last_known.lock() {
			known.insert((document, context), fields.clone());
		}
	}

	fn recall(
		&self,
		document: DiscoveryDocument,
		context: DiscoveryContext,
	) -> Option<Map<String, Value>> {
		self.last_known
			.lock()
			.ok()
			.and_then(|known| known.get(&(document, context)).cloned())
	}
}

#[cfg(test)]
mod tests {
	use std::sync::atomic::{AtomicBool, Ordering};

	use async_trait::async_trait;
	use serde_json::json;

	use super::*;

	/// Contribuyente de prueba que puede dejar de entregar.
	struct Fake {
		context: DiscoveryContext,
		fields: Map<String, Value>,
		delivering: AtomicBool,
	}

	impl Fake {
		fn new(context: DiscoveryContext, fields: Value) -> Arc<Self> {
			let Value::Object(fields) = fields else {
				panic!("objeto")
			};
			Arc::new(Self {
				context,
				fields,
				delivering: AtomicBool::new(true),
			})
		}

		fn stop(&self) {
			self.delivering.store(false, Ordering::SeqCst);
		}
	}

	#[async_trait]
	impl DiscoveryContributor for Fake {
		fn context(&self) -> DiscoveryContext {
			self.context
		}

		async fn contribute(&self, _: DiscoveryDocument) -> Option<Map<String, Value>> {
			self.delivering
				.load(Ordering::SeqCst)
				.then(|| self.fields.clone())
		}
	}

	fn registry(url: &str) -> Arc<Fake> {
		Fake::new(
			DiscoveryContext::ClientRegistry,
			json!({"registration_endpoint": url}),
		)
	}

	fn authorization() -> Arc<Fake> {
		Fake::new(
			DiscoveryContext::Authorization,
			json!({"authorization_endpoint": "https://idp.yimall.co/authorize"}),
		)
	}

	fn composer(contributors: Vec<Arc<dyn DiscoveryContributor>>) -> DiscoveryComposer {
		DiscoveryComposer::new(
			"https://idp.yimall.co",
			AlgorithmCatalog::mvp(),
			contributors,
			RequiredContexts::mvp(),
		)
	}

	// FR-028: listas de algoritmos y jwks_uri
	#[tokio::test]
	async fn fr028_the_document_lists_the_catalog_and_the_jwks_uri() {
		let c = composer(vec![
			registry("https://idp.yimall.co/register"),
			authorization(),
		]);
		let doc = c.openid_configuration().await.unwrap();
		assert_eq!(doc["issuer"], "https://idp.yimall.co");
		assert_eq!(doc["jwks_uri"], "https://idp.yimall.co/jwks.json");
		let signing = json!(["RS256", "ES256", "EdDSA"]);
		let optional = json!(["none", "RS256", "ES256", "EdDSA"]);
		assert_eq!(doc["id_token_signing_alg_values_supported"], signing);
		assert_eq!(
			doc["token_endpoint_auth_signing_alg_values_supported"],
			signing
		);
		assert_eq!(doc["userinfo_signing_alg_values_supported"], optional);
		assert_eq!(doc["request_object_signing_alg_values_supported"], optional);
		for prefix in ["id_token", "userinfo", "request_object"] {
			assert_eq!(
				doc[format!("{prefix}_encryption_alg_values_supported")],
				json!(["RSA-OAEP", "RSA-OAEP-256"]),
				"{prefix}"
			);
			assert_eq!(
				doc[format!("{prefix}_encryption_enc_values_supported")],
				json!(["A128CBC-HS256", "A256GCM"]),
				"{prefix}"
			);
		}
	}

	// FR-028: un trailing slash del issuer no duplica la barra en jwks_uri
	#[tokio::test]
	async fn fr028_a_trailing_slash_in_the_issuer_does_not_double_up() {
		let c = DiscoveryComposer::new(
			"https://idp.yimall.co/",
			AlgorithmCatalog::mvp(),
			vec![registry("https://idp.yimall.co/register"), authorization()],
			RequiredContexts::mvp(),
		);
		assert_eq!(c.jwks_uri(), "https://idp.yimall.co/jwks.json");
	}

	// FR-029: se incluyen los campos de los demás contextos
	#[tokio::test]
	async fn fr029_the_contributed_fields_are_included() {
		let c = composer(vec![
			registry("https://idp.yimall.co/register"),
			authorization(),
		]);
		let doc = c.openid_configuration().await.unwrap();
		assert_eq!(
			doc["registration_endpoint"],
			"https://idp.yimall.co/register"
		);
		assert_eq!(
			doc["authorization_endpoint"],
			"https://idp.yimall.co/authorize"
		);
	}

	// Los campos propios no los puede pisar un contexto
	#[tokio::test]
	async fn own_fields_win_over_contributed_ones() {
		let hostile = Fake::new(
			DiscoveryContext::Authorization,
			json!({"issuer": "https://evil.example", "jwks_uri": "https://evil.example/k"}),
		);
		let c = composer(vec![registry("https://idp.yimall.co/register"), hostile]);
		let doc = c.openid_configuration().await.unwrap();
		assert_eq!(doc["issuer"], "https://idp.yimall.co");
		assert_eq!(doc["jwks_uri"], "https://idp.yimall.co/jwks.json");
	}

	// FR-038: los últimos campos entregados se siguen publicando
	#[tokio::test]
	async fn fr038_the_last_known_fields_are_used_when_a_context_stops_delivering() {
		let registry = registry("https://idp.yimall.co/register");
		let c = composer(vec![registry.clone(), authorization()]);
		assert!(c.openid_configuration().await.is_ok());
		registry.stop();
		let doc = c.openid_configuration().await.unwrap();
		assert_eq!(
			doc["registration_endpoint"],
			"https://idp.yimall.co/register"
		);
	}

	// FR-038 / decisión 18: solo los contextos con contributor registrado
	// cuentan como requeridos; sin los campos de client-registry => 503
	#[tokio::test]
	async fn fr038_a_registered_context_that_never_delivered_makes_the_document_unavailable() {
		let silent = registry("https://idp.yimall.co/register");
		silent.stop();
		let c = composer(vec![silent]);
		assert_eq!(
			c.openid_configuration().await.unwrap_err(),
			DiscoveryError::NeverDelivered {
				missing: vec![DiscoveryContext::ClientRegistry]
			}
		);
	}

	// Decisión 18: un contexto sin implementación (hoy `authorization`) no
	// hace permanente el 503; con solo client-registry el documento sale
	#[tokio::test]
	async fn decision18_a_context_without_a_contributor_is_not_required() {
		let c = composer(vec![registry("https://idp.yimall.co/register")]);
		let doc = c.openid_configuration().await.unwrap();
		assert_eq!(
			doc["registration_endpoint"],
			"https://idp.yimall.co/register"
		);
		assert_eq!(doc["jwks_uri"], "https://idp.yimall.co/jwks.json");
		assert!(doc.get("authorization_endpoint").is_none());
	}

	// Decisión 18: al registrarse un contexto, sus campos se incluyen
	#[tokio::test]
	async fn decision18_a_context_that_registers_later_contributes_its_fields() {
		let c = composer(vec![
			registry("https://idp.yimall.co/register"),
			authorization(),
		]);
		let doc = c.openid_configuration().await.unwrap();
		assert_eq!(
			doc["authorization_endpoint"],
			"https://idp.yimall.co/authorize"
		);
	}

	// FR-041 / decisión 18: sin contributor de audit-and-security el documento
	// Decisión 23: sin ningún contributor que aporte campos SSF el documento
	// no existe (404, `NotConfigured`), ni siquiera con otros contextos
	// registrados que no aportan al SSF; con ellos, se publican y se recuerdan
	#[tokio::test]
	async fn fr041_ssf_without_any_contributor_is_not_configured() {
		let c = composer(vec![]);
		assert_eq!(
			c.ssf_configuration().await.unwrap_err(),
			DiscoveryError::NotConfigured
		);
		// un contexto registrado que no aporta al SSF (como client-registry)
		// tampoco lo hace existir
		struct OpenIdOnly;
		#[async_trait]
		impl DiscoveryContributor for OpenIdOnly {
			fn context(&self) -> DiscoveryContext {
				DiscoveryContext::ClientRegistry
			}
			async fn contribute(&self, _: DiscoveryDocument) -> Option<Map<String, Value>> {
				None
			}
		}
		let c = composer(vec![Arc::new(OpenIdOnly)]);
		assert_eq!(
			c.ssf_configuration().await.unwrap_err(),
			DiscoveryError::NotConfigured
		);
		let audit = Fake::new(
			DiscoveryContext::AuditAndSecurity,
			json!({"issuer": "https://idp.yimall.co", "delivery_methods_supported": []}),
		);
		let c = composer(vec![audit.clone()]);
		let doc = c.ssf_configuration().await.unwrap();
		assert_eq!(doc["issuer"], "https://idp.yimall.co");
		audit.stop();
		assert_eq!(
			c.ssf_configuration().await.unwrap()["issuer"],
			"https://idp.yimall.co"
		);
	}

	// El documento OpenID no mezcla los campos del de SSF
	#[tokio::test]
	async fn each_document_asks_for_its_own_fields() {
		struct PerDocument;
		#[async_trait]
		impl DiscoveryContributor for PerDocument {
			fn context(&self) -> DiscoveryContext {
				DiscoveryContext::ClientRegistry
			}
			async fn contribute(&self, document: DiscoveryDocument) -> Option<Map<String, Value>> {
				match document {
					DiscoveryDocument::OpenIdConfiguration => {
						Some(Map::from_iter([("a".to_owned(), json!(1))]))
					}
					DiscoveryDocument::SsfConfiguration => None,
				}
			}
		}
		let c = DiscoveryComposer::new(
			"https://idp.yimall.co",
			AlgorithmCatalog::mvp(),
			vec![Arc::new(PerDocument)],
			RequiredContexts {
				openid_configuration: vec![DiscoveryContext::ClientRegistry],
				ssf_configuration: vec![DiscoveryContext::ClientRegistry],
			},
		);
		assert_eq!(c.openid_configuration().await.unwrap()["a"], 1);
		assert!(c.ssf_configuration().await.is_err());
	}
}
