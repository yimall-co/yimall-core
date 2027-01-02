//! Conexión a PostgreSQL de cada *Bounded Context* (ADR-002: un rol SQL por
//! contexto, con acceso solo a su esquema).

use std::collections::HashMap;

use super::{ConfigError, validate_database_url};

/// Contexto dueño de un esquema `idp_<contexto>`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DatabaseContext {
	ClientRegistry,
	KeyManagement,
	AuditAndSecurity,
	IdentityAndAccounts,
	Authentication,
	Authorization,
	ConsentAndGrants,
}

impl DatabaseContext {
	pub const ALL: [Self; 7] = [
		Self::ClientRegistry,
		Self::KeyManagement,
		Self::AuditAndSecurity,
		Self::IdentityAndAccounts,
		Self::Authentication,
		Self::Authorization,
		Self::ConsentAndGrants,
	];

	/// Variable con la URL del rol dedicado del contexto.
	pub fn url_variable(self) -> &'static str {
		match self {
			Self::ClientRegistry => "IDP_DATABASE_URL_CLIENT_REGISTRY",
			Self::KeyManagement => "IDP_DATABASE_URL_KEY_MANAGEMENT",
			Self::AuditAndSecurity => "IDP_DATABASE_URL_AUDIT_AND_SECURITY",
			Self::IdentityAndAccounts => "IDP_DATABASE_URL_IDENTITY_AND_ACCOUNTS",
			Self::Authentication => "IDP_DATABASE_URL_AUTHENTICATION",
			Self::Authorization => "IDP_DATABASE_URL_AUTHORIZATION",
			Self::ConsentAndGrants => "IDP_DATABASE_URL_CONSENT_AND_GRANTS",
		}
	}
}

/// Conexiones máximas de cada contexto si no se configura otra cosa.
const DEFAULT_POOL_SIZE: u32 = 10;

/// Las URL son secretas: este tipo no implementa `Debug`.
#[derive(Clone)]
pub struct ContextDatabases {
	urls: HashMap<DatabaseContext, String>,
	/// `IDP_DATABASE_POOL_SIZE`: conexiones máximas **por contexto**.
	pub pool_size: u32,
}

impl Default for ContextDatabases {
	fn default() -> Self {
		Self {
			urls: HashMap::new(),
			pool_size: DEFAULT_POOL_SIZE,
		}
	}
}

impl ContextDatabases {
	/// Una variable vacía cuenta como ausente.
	pub fn from_lookup(lookup: impl Fn(&str) -> Option<String>) -> Result<Self, ConfigError> {
		let get = |name: &str| lookup(name).filter(|value| !value.trim().is_empty());
		let mut urls = HashMap::new();
		for context in DatabaseContext::ALL {
			if let Some(raw) = get(context.url_variable()) {
				urls.insert(context, validate_database_url(context.url_variable(), raw)?);
			}
		}
		let pool_size = match get("IDP_DATABASE_POOL_SIZE") {
			None => DEFAULT_POOL_SIZE,
			Some(raw) => raw
				.trim()
				.parse()
				.ok()
				.filter(|size| (1..=100).contains(size))
				.ok_or(ConfigError::Invalid {
					variable: "IDP_DATABASE_POOL_SIZE",
					reason: "debe ser un entero entre 1 y 100",
				})?,
		};
		Ok(Self { urls, pool_size })
	}

	/// La URL del rol dedicado, si se configuró.
	pub fn url_of(&self, context: DatabaseContext) -> Option<&str> {
		self.urls.get(&context).map(String::as_str)
	}
}
