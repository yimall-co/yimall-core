//! Wiring of `authorization`: its storage, its relay towards the central copy,
//! what it gives the other contexts and its routes.
//!
//! The context is **disabled** without the catalog of resource servers
//! (`IDP_AUTHZ_RESOURCE_SERVERS`, `IDP_AUTHZ_DEFAULT_RESOURCE_SERVER`): it
//! could not issue anything. Then none of its routes exist, `authentication`
//! keeps its provisional adapter and `audit-and-security` its static ones.

use std::sync::Arc;
use std::time::Duration;

use axum::Router;
use thiserror::Error;

use super::consent::{ConsentAndGrants, Storage as ConsentStorage};
use super::{Adapters, AuditSecurity, Authentication, IdentityAccounts, KeyManagement};
use crate::audit_and_security::domain::OriginContext;
use crate::audit_and_security::infrastructure::UnionClientMembership;
use crate::audit_and_security::infrastructure::administrator_acl as audit_acl;
use crate::audit_and_security::infrastructure::authorization_acl::{
	AuthorizationClientMembership, IntrospectionClientAuthenticator,
};
use crate::audit_and_security::infrastructure::client_registry_acl::RegistryClientEligibility;
use crate::audit_and_security::interface::http as audit_http;
use crate::authentication::infrastructure::AuthorizationAcl;
use crate::authentication::infrastructure::administrator_acl as authentication_acl;
use crate::authorization::application::ports::{
	AccountDirectory, AdministratorDirectory, ClientDirectory, Clock, CodeQueries, Entropy,
	HousekeepingStore, InteractionEntry, IssuerKeys, PendingRequestQueries, TokenAttemptQueries,
	TokenQueries, UnitOfWork,
};
use crate::authorization::application::{
	AccessTokenInspector, AccessTokenInspectorPorts, AdministratorAuthentication,
	ClientAuthenticator, ClientAuthenticatorPorts, ClientCredentialsGrant, ClientCredentialsPorts,
	ClientCrypto, ClientMembership, CodeExchange, CodeExchangePorts, GrantHandlers, GrantType,
	IdTokenHints, Introspection, IntrospectionEndpoint, IntrospectionEndpointPorts,
	IntrospectionPorts, Logout, LogoutPorts, PendingInteractions, RefreshGrant, RefreshGrantPorts,
	RequestObjects, ResumeAuthorization, ResumeAuthorizationPorts, RevocationNotices,
	StartAuthorization, StartAuthorizationPorts, SuspensionSweep, TokenAdministration,
	TokenAdministrationPorts, TokenEndpoint, TokenEndpointPorts, TokenIssuer, TokenRevocation,
	TokenRevocationPorts, UserInfo, UserInfoPorts,
};
use crate::authorization::domain::ResourceCatalog;
use crate::authorization::infrastructure::acl::{
	AuthenticationSessions, ClientRegistryDirectory, IdentityAccounts as AccountsAcl,
	IdentityAdministrators, KeyManagementDecrypter, KeyManagementIssuerKeys, KeyManagementSigner,
};
use crate::authorization::infrastructure::memory::InMemoryStore;
use crate::authorization::infrastructure::postgres::{
	self, PgPool, PoolSettings, PostgresOutboxStore, PostgresQueries, PostgresUnitOfWork,
	StorageInitError,
};
use crate::authorization::infrastructure::{
	AuthorizationBackground, CachingClientKeys, Deadline, OsEntropy, ResourceCatalogConfigError,
	RustCryptoClientJose, SignInScreens, SystemClock, resource_catalog_from,
	spawn_authorization_maintenance,
};
use crate::authorization::interface::http::{
	AdminTokensHttpState, AuthorizeHttpState, IntrospectionHttpState, LogoutHttpState,
	ResumeHttpState, RevocationHttpState, TOKEN_PATH, TokenHttpState, UserInfoHttpState,
	build_admin_tokens_router, build_introspection_router, build_logout_router,
	build_resume_router, build_revocation_router, build_router as build_authorize_router,
	build_token_router, build_userinfo_router,
};
use crate::client_registry::application::ports::JwksFetcher;
use crate::client_registry::application::{LookupClient, VerifyClientSecret};
use crate::client_registry::infrastructure::authorization_acl as registry_acl;
use crate::client_registry::infrastructure::config::{AppConfig, DatabaseContext};
use crate::consent_and_grants::infrastructure::acl::AuthorizationAccess;
use crate::consent_and_grants::infrastructure::postgres::StorageInitError as ConsentStorageInitError;
use crate::identity_and_accounts::infrastructure::account_pages_acl::{
	AuthorizationSignIn, ConsentApplications,
};
use crate::identity_and_accounts::infrastructure::administrator_acl as identity_acl;
use crate::identity_and_accounts::interface::http::pages::{
	AccountPagesPorts, AccountPagesState, CALLBACK_PATH, CANCEL_DELETION_PATH,
	build_account_pages_router,
};
use crate::key_management::infrastructure::administrator_acl as key_acl;
use crate::outbox::{OutboxRelay, OutboxStore, RelayHandle, SubscriberRegistry, spawn_relay};

/// Seconds between two runs of the maintenance (suspension sweep and purge).
pub const AUTHORIZATION_MAINTENANCE_INTERVAL_VAR: &str = "IDP_AUTHZ_MAINTENANCE_INTERVAL_SECS";
pub const DEFAULT_AUTHORIZATION_MAINTENANCE_INTERVAL: Duration = Duration::from_secs(60);

/// Why `authorization` could not be prepared; never quotes a value.
#[derive(Debug, Error)]
pub enum AuthorizationInitError {
	#[error("no se pudo preparar el almacenamiento de authorization: {0}")]
	Storage(#[source] StorageInitError),
	#[error("no se pudo preparar el almacenamiento de consent-and-grants: {0}")]
	ConsentStorage(#[source] ConsentStorageInitError),
	#[error("catálogo de resource servers inválido: {0}")]
	Catalog(#[source] ResourceCatalogConfigError),
	#[error("IDP_AUTHZ_MAINTENANCE_INTERVAL_SECS debe ser un entero de segundos entre 1 y 86400")]
	Interval,
}

/// The stores of one backend.
struct Storage {
	uow: Arc<dyn UnitOfWork>,
	tokens: Arc<dyn TokenQueries>,
	pending: Arc<dyn PendingRequestQueries>,
	attempts: Arc<dyn TokenAttemptQueries>,
	codes: Arc<dyn CodeQueries>,
	housekeeping: Arc<dyn HousekeepingStore>,
	outbox: Arc<dyn OutboxStore>,
}

impl Storage {
	fn in_memory() -> Self {
		let store = InMemoryStore::new();
		Self {
			outbox: Arc::new(store.outbox()),
			uow: Arc::new(store.clone()),
			tokens: Arc::new(store.clone()),
			pending: Arc::new(store.clone()),
			attempts: Arc::new(store.clone()),
			codes: Arc::new(store.clone()),
			housekeeping: Arc::new(store),
		}
	}

	fn postgres(pool: PgPool) -> Self {
		let queries = PostgresQueries::new(pool.clone());
		Self {
			uow: Arc::new(PostgresUnitOfWork::new(pool.clone())),
			tokens: Arc::new(queries.clone()),
			pending: Arc::new(queries.clone()),
			attempts: Arc::new(queries.clone()),
			codes: Arc::new(queries.clone()),
			housekeeping: Arc::new(queries),
			outbox: Arc::new(PostgresOutboxStore::new(pool)),
		}
	}
}

/// What every route and use case shares once the other contexts run.
struct Services {
	jose: Arc<RustCryptoClientJose>,
	issuer_keys: Arc<dyn IssuerKeys>,
	accounts: Arc<dyn AccountDirectory>,
	inspector: Arc<AccessTokenInspector>,
	introspection: Arc<Introspection>,
}

/// The `client_id` of the account pages (BR-018 of `identity-and-accounts`).
pub const ACCOUNT_PAGES_CLIENT_VAR: &str = "IDP_ACCOUNT_PAGES_CLIENT_ID";

fn administrators(identity: &IdentityAccounts) -> Arc<dyn AdministratorDirectory> {
	Arc::new(Deadline::new(Arc::new(IdentityAdministrators::new(
		identity.adapters.check_administrator(),
	))))
}

/// `authorization`, enabled and ready to be connected.
pub struct Authorization {
	storage: Storage,
	catalog: ResourceCatalog,
	clients: Arc<dyn ClientDirectory>,
	jwks_fetcher: Arc<dyn JwksFetcher>,
	clock: Arc<dyn Clock>,
	entropy: Arc<dyn Entropy>,
	relay: Arc<OutboxRelay>,
	maintenance_interval: Duration,
	/// The client of the account pages; without it they do not exist.
	account_pages_client: Option<String>,
	/// Enabled together with this context (its decision C-01).
	consent: ConsentAndGrants,
}

impl Authorization {
	/// `None` without the catalog of resource servers: the context stays
	/// disabled. With `IDP_DATABASE_URL` it opens its pool on
	/// `idp_authorization`, the one of `consent-and-grants` on
	/// `idp_consent_and_grants`, and **applies their migrations** (if it
	/// fails, the start fails); without it, memory.
	///
	/// It connects `audit-and-security` to `client-registry` and to its own
	/// tokens, so it must be called **before** any subscriber of the central
	/// copy is registered.
	pub async fn from_config(
		config: &AppConfig,
		registry: &Adapters,
		audit: &mut AuditSecurity,
		lookup: impl Fn(&str) -> Option<String>,
	) -> Result<Option<Self>, AuthorizationInitError> {
		let Some((catalog, interval)) = Self::settings(&lookup)? else {
			return Ok(None);
		};
		let (storage, consent) = match (
			config.database_url_of(DatabaseContext::Authorization),
			config.database_url_of(DatabaseContext::ConsentAndGrants),
		) {
			(Some(url), Some(consent_url)) => {
				let max_size = config.context_databases.pool_size;
				let settings = PoolSettings {
					max_size,
					..PoolSettings::default()
				};
				let pool = postgres::connect_pool_from_url(url, settings)
					.await
					.map_err(AuthorizationInitError::Storage)?;
				postgres::migrate(&pool)
					.await
					.map_err(AuthorizationInitError::Storage)?;
				let consent = ConsentStorage::postgres(consent_url, max_size)
					.await
					.map_err(AuthorizationInitError::ConsentStorage)?;
				(Storage::postgres(pool), consent)
			}
			_ => {
				tracing::warn!(
					"authorization y consent-and-grants con \
					 almacenamiento volátil: solo desarrollo (sin IDP_DATABASE_URL los tokens, \
					 las concesiones y su auditoría se pierden al reiniciar)"
				);
				(Storage::in_memory(), ConsentStorage::in_memory())
			}
		};
		let enabled = Self::with_storage((storage, consent), catalog, interval, registry, audit);
		Ok(Some(Self {
			account_pages_client: lookup(ACCOUNT_PAGES_CLIENT_VAR)
				.map(|raw| raw.trim().to_owned())
				.filter(|client_id| !client_id.is_empty()),
			..enabled
		}))
	}

	/// Memory (tests and development); does not look at `IDP_DATABASE_URL`.
	pub fn in_memory(
		registry: &Adapters,
		audit: &mut AuditSecurity,
		lookup: impl Fn(&str) -> Option<String>,
	) -> Result<Option<Self>, AuthorizationInitError> {
		Ok(Self::settings(&lookup)?.map(|(catalog, interval)| {
			Self::with_storage(
				(Storage::in_memory(), ConsentStorage::in_memory()),
				catalog,
				interval,
				registry,
				audit,
			)
		}))
	}

	fn settings(
		lookup: &impl Fn(&str) -> Option<String>,
	) -> Result<Option<(ResourceCatalog, Duration)>, AuthorizationInitError> {
		let Some(catalog) =
			resource_catalog_from(lookup).map_err(AuthorizationInitError::Catalog)?
		else {
			return Ok(None);
		};
		let interval = match lookup(AUTHORIZATION_MAINTENANCE_INTERVAL_VAR)
			.filter(|raw| !raw.trim().is_empty())
		{
			None => DEFAULT_AUTHORIZATION_MAINTENANCE_INTERVAL,
			Some(raw) => raw
				.trim()
				.parse::<u64>()
				.ok()
				.filter(|secs| (1..=86_400).contains(secs))
				.map(Duration::from_secs)
				.ok_or(AuthorizationInitError::Interval)?,
		};
		Ok(Some((catalog, interval)))
	}

	fn with_storage(
		(storage, consent): (Storage, ConsentStorage),
		catalog: ResourceCatalog,
		maintenance_interval: Duration,
		registry: &Adapters,
		audit: &mut AuditSecurity,
	) -> Self {
		let lookup_client = Arc::new(LookupClient::new(registry.queries.clone()));
		// Every port over another context has a limit (US-022, BR-027).
		let clients: Arc<dyn ClientDirectory> =
			Arc::new(Deadline::new(Arc::new(ClientRegistryDirectory::new(
				lookup_client.clone(),
				Arc::new(VerifyClientSecret::new(
					registry.unit_of_work.clone(),
					registry.hasher.clone(),
				)),
			))));
		let clock: Arc<dyn Clock> = Arc::new(SystemClock);
		let membership = AuthorizationClientMembership::new(ClientMembership::new(
			storage.tokens.clone(),
			clients.clone(),
			clock.clone(),
		));
		audit.adapters = audit
			.adapters
			.clone()
			// BR-015: a client with active tokens or with a grant.
			.with_membership(Arc::new(UnionClientMembership::new(vec![
				Arc::new(membership),
				Arc::new(consent.membership()),
			])))
			.with_client_eligibility(Arc::new(RegistryClientEligibility::new(lookup_client)));
		let subscribers =
			audit.register_subscribers_of(OriginContext::Authorization, SubscriberRegistry::new());
		let relay_clock = clock.clone();
		let relay = Arc::new(OutboxRelay::new(
			storage.outbox.clone(),
			subscribers,
			Arc::new(move || relay_clock.now()),
		));
		let consent = ConsentAndGrants::new(
			consent,
			registry,
			audit,
			PendingInteractions::new(storage.pending.clone(), storage.uow.clone(), clock.clone()),
			RevocationNotices::new(storage.uow.clone(), clock.clone()),
		);
		Self {
			storage,
			catalog,
			clients,
			jwks_fetcher: registry.jwks_fetcher.clone(),
			clock,
			entropy: Arc::new(OsEntropy),
			relay,
			maintenance_interval,
			account_pages_client: None,
			consent,
		}
	}

	/// `consent-and-grants`: its relay, its purge and its notices.
	pub fn consent(&self) -> &ConsentAndGrants {
		&self.consent
	}

	/// What other contexts notify and ends tokens (FR-107, FR-126, FR-136).
	pub(super) fn revocation_notices(&self) -> Arc<RevocationNotices> {
		Arc::new(RevocationNotices::new(
			self.storage.uow.clone(),
			self.clock.clone(),
		))
	}

	/// Replaces the provisional contract of `authentication` by the real one:
	/// the pending requests and the revocation of the closed sessions.
	pub fn connect_authentication(&self, authentication: &mut Authentication) {
		let acl = Arc::new(AuthorizationAcl::new(
			Arc::new(PendingInteractions::new(
				self.storage.pending.clone(),
				self.storage.uow.clone(),
				self.clock.clone(),
			)),
			self.revocation_notices(),
		));
		authentication.adapters = authentication
			.adapters
			.clone()
			.with_authorization(acl.clone(), acl);
	}

	/// The streams API authenticates its clients by introspection (FR-037);
	/// `IDP_SSF_CLIENTS` stops counting. Call it before building the router.
	pub fn connect_audit(
		&self,
		audit: &mut AuditSecurity,
		key_management: &KeyManagement,
		identity: &IdentityAccounts,
		issuer: &str,
	) {
		let services = self.services(key_management, identity, issuer);
		audit.adapters = audit.adapters.clone().with_client_authenticator(Arc::new(
			IntrospectionClientAuthenticator::new(services.introspection),
		));
	}

	/// Every administration API is operated by the access token of an active
	/// administrator with `mfa` (BR-021 of `identity-and-accounts`);
	/// `IDP_ADMIN_TOKEN` stops counting. Call it before building the router.
	pub fn connect_administration(
		&self,
		registry: &mut Adapters,
		key_management: &mut KeyManagement,
		audit: &mut AuditSecurity,
		identity: &mut IdentityAccounts,
		authentication: &mut Authentication,
		issuer: &str,
	) {
		let services = self.services(key_management, identity, issuer);
		let administrators = Arc::new(AdministratorAuthentication::new(
			services.introspection,
			administrators(identity),
		));
		registry.admin_authenticator = Arc::new(registry_acl::AccessTokenAdminAuthenticator::new(
			administrators.clone(),
		));
		key_management.connect_administration(Arc::new(
			key_acl::AccessTokenAdminAuthenticator::new(administrators.clone()),
		));
		audit.adapters.admin_authenticator = Arc::new(
			audit_acl::AccessTokenAdminAuthenticator::new(administrators.clone()),
		);
		identity.adapters.admin_authenticator = Arc::new(
			identity_acl::AccessTokenAdminAuthenticator::new(administrators.clone()),
		);
		authentication.adapters.admin_authenticator = Arc::new(
			authentication_acl::AccessTokenAdminAuthenticator::new(administrators),
		);
	}

	fn crypto(&self, jose: &Arc<RustCryptoClientJose>) -> ClientCrypto {
		ClientCrypto::new(
			jose.clone(),
			Arc::new(CachingClientKeys::new(
				self.jwks_fetcher.clone(),
				self.clock.clone(),
			)),
		)
	}

	fn services(
		&self,
		key_management: &KeyManagement,
		identity: &IdentityAccounts,
		issuer: &str,
	) -> Services {
		let jose = Arc::new(RustCryptoClientJose::new(self.entropy.clone()));
		let issuer_keys: Arc<dyn IssuerKeys> = Arc::new(Deadline::new(Arc::new(
			KeyManagementIssuerKeys::new(key_management.published_jwks()),
		)));
		let accounts: Arc<dyn AccountDirectory> = Arc::new(Deadline::new(Arc::new(
			AccountsAcl::new(identity.adapters.query_account()),
		)));
		let inspector = Arc::new(AccessTokenInspector::new(AccessTokenInspectorPorts {
			jose: jose.clone(),
			keys: issuer_keys.clone(),
			tokens: self.storage.tokens.clone(),
			clients: self.clients.clone(),
			clock: self.clock.clone(),
			issuer: issuer.to_owned(),
		}));
		let introspection = Arc::new(Introspection::new(IntrospectionPorts {
			inspector: inspector.clone(),
			accounts: accounts.clone(),
		}));
		Services {
			jose,
			issuer_keys,
			accounts,
			inspector,
			introspection,
		}
	}

	/// Its routes and the ones of `consent-and-grants`. `/token` refuses a blocked IP (FR-142, FR-143).
	pub(super) fn router(
		&self,
		key_management: &KeyManagement,
		identity: &IdentityAccounts,
		authentication: &Authentication,
		issuer: &str,
		audit: &AuditSecurity,
	) -> Router {
		let Services {
			jose,
			issuer_keys,
			accounts,
			inspector,
			introspection,
		} = self.services(key_management, identity, issuer);
		let Storage {
			uow,
			tokens,
			pending,
			attempts,
			codes,
			..
		} = &self.storage;
		let (clients, clock, entropy) = (&self.clients, &self.clock, &self.entropy);
		let interaction: Arc<dyn InteractionEntry> = Arc::new(SignInScreens);
		let signer = Arc::new(Deadline::new(Arc::new(KeyManagementSigner::new(
			key_management.signer.clone(),
		))));
		let hints = || IdTokenHints::new(jose.clone(), issuer_keys.clone(), issuer.to_owned());

		let authorize = AuthorizeHttpState::new(
			Arc::new(StartAuthorization::new(StartAuthorizationPorts {
				clients: clients.clone(),
				request_objects: RequestObjects::new(
					self.crypto(&jose),
					jose.clone(),
					Arc::new(Deadline::new(Arc::new(KeyManagementDecrypter::new(
						key_management.decryptor.clone(),
					)))),
					clock.clone(),
					issuer.to_owned(),
				),
				id_token_hints: hints(),
				resources: Arc::new(self.catalog.clone()),
				uow: uow.clone(),
				interaction: interaction.clone(),
				entropy: entropy.clone(),
				clock: clock.clone(),
				issuer: issuer.to_owned(),
			})),
			entropy.clone(),
		);
		let resume = ResumeAuthorization::new(ResumeAuthorizationPorts {
			pending: pending.clone(),
			clients: clients.clone(),
			accounts: accounts.clone(),
			sessions: Arc::new(Deadline::new(Arc::new(AuthenticationSessions::new(
				authentication.adapters.session_queries.clone(),
			)))),
			consent: self.consent.service(),
			interaction: interaction.clone(),
			uow: uow.clone(),
			entropy: entropy.clone(),
			clock: clock.clone(),
			issuer: issuer.to_owned(),
		});
		let logout = Logout::new(LogoutPorts {
			clients: clients.clone(),
			id_token_hints: hints(),
			uow: uow.clone(),
			interaction,
			entropy: entropy.clone(),
			clock: clock.clone(),
		});

		let token_issuer = Arc::new(TokenIssuer::new(
			signer.clone(),
			self.crypto(&jose),
			entropy.clone(),
			issuer.to_owned(),
		));
		let exchange = CodeExchange::new(CodeExchangePorts {
			clients: clients.clone(),
			accounts: accounts.clone(),
			codes: codes.clone(),
			uow: uow.clone(),
			clock: clock.clone(),
			entropy: entropy.clone(),
			issuer: token_issuer.clone(),
		});
		let refresh = RefreshGrant::new(RefreshGrantPorts {
			clients: clients.clone(),
			accounts: accounts.clone(),
			tokens: tokens.clone(),
			uow: uow.clone(),
			clock: clock.clone(),
			entropy: entropy.clone(),
			issuer: token_issuer.clone(),
		});
		let client_credentials = ClientCredentialsGrant::new(ClientCredentialsPorts {
			clients: clients.clone(),
			uow: uow.clone(),
			clock: clock.clone(),
			catalog: Arc::new(self.catalog.clone()),
			issuer: token_issuer,
		});
		let authenticator = Arc::new(ClientAuthenticator::new(ClientAuthenticatorPorts {
			clients: clients.clone(),
			crypto: self.crypto(&jose),
			uow: uow.clone(),
			clock: clock.clone(),
			issuer: issuer.to_owned(),
			token_endpoint: format!("{}{TOKEN_PATH}", issuer.trim_end_matches('/')),
		}));
		let token = Arc::new(TokenEndpoint::new(TokenEndpointPorts {
			authenticator: authenticator.clone(),
			attempts: attempts.clone(),
			uow: uow.clone(),
			clock: clock.clone(),
			grants: GrantHandlers::new()
				.with(GrantType::AuthorizationCode, Arc::new(exchange))
				.with(GrantType::RefreshToken, Arc::new(refresh))
				.with(GrantType::ClientCredentials, Arc::new(client_credentials)),
		}));
		let account_pages = self.account_pages_client.as_ref().map(|client_id| {
			self.account_pages(
				client_id,
				identity,
				token.clone(),
				introspection.clone(),
				issuer,
			)
		});

		let userinfo = UserInfo::new(UserInfoPorts {
			inspector: inspector.clone(),
			accounts: accounts.clone(),
			signer,
			crypto: self.crypto(&jose),
		});
		let revocation = TokenRevocation::new(TokenRevocationPorts {
			authenticator: authenticator.clone(),
			inspector,
			tokens: tokens.clone(),
			uow: uow.clone(),
			clock: clock.clone(),
		});
		let introspection_endpoint = IntrospectionEndpoint::new(IntrospectionEndpointPorts {
			authenticator,
			introspection: introspection.clone(),
			resources: self.catalog.clone(),
		});
		let consent = self.consent.router(
			authentication,
			introspection.clone(),
			AdministratorAuthentication::new(introspection.clone(), administrators(identity)),
			issuer,
		);
		let administration = TokenAdministration::new(TokenAdministrationPorts {
			introspection,
			administrators: administrators(identity),
			clients: clients.clone(),
			tokens: tokens.clone(),
			uow: uow.clone(),
			clock: clock.clone(),
		});

		let block_query = audit.adapters.ip_block_query();
		build_authorize_router(authorize.clone())
			.merge(build_resume_router(ResumeHttpState {
				resume: Arc::new(resume),
				authorize: authorize.clone(),
			}))
			.merge(build_logout_router(LogoutHttpState {
				logout: Arc::new(logout),
				authorize,
			}))
			.merge(build_token_router(TokenHttpState::new(token), |route| {
				route.layer(axum::middleware::from_fn_with_state(
					block_query,
					audit_http::reject_blocked_ip,
				))
			}))
			.merge(build_userinfo_router(UserInfoHttpState::new(Arc::new(
				userinfo,
			))))
			.merge(build_revocation_router(RevocationHttpState::new(Arc::new(
				revocation,
			))))
			.merge(build_introspection_router(IntrospectionHttpState::new(
				Arc::new(introspection_endpoint),
			)))
			.merge(build_admin_tokens_router(AdminTokensHttpState::new(
				Arc::new(administration),
			)))
			.merge(consent)
			.merge(account_pages.unwrap_or_default())
	}

	/// `Mi cuenta` (BR-018 of `identity-and-accounts`): a first party client
	/// that redeems its codes in process.
	fn account_pages(
		&self,
		client_id: &str,
		identity: &IdentityAccounts,
		tokens: Arc<TokenEndpoint>,
		introspection: Arc<Introspection>,
		issuer: &str,
	) -> Router {
		let base = issuer.trim_end_matches('/');
		let access = Arc::new(AuthorizationAccess::new(
			introspection.clone(),
			AdministratorAuthentication::new(introspection.clone(), administrators(identity)),
		));
		build_account_pages_router(AccountPagesState::new(
			AccountPagesPorts {
				my_account: identity
					.adapters
					.my_account(format!("{base}{CANCEL_DELETION_PATH}")),
				sign_in: Arc::new(AuthorizationSignIn::new(
					tokens,
					introspection,
					client_id.to_owned(),
					format!("{base}{CALLBACK_PATH}"),
				)),
				applications: Arc::new(ConsentApplications::new(self.consent.user_grants(access))),
				factors: identity.adapters.list_second_factors(),
				clock: identity.adapters.clock.clone(),
			},
			issuer,
		))
	}

	/// Are the account pages served?
	pub fn has_account_pages(&self) -> bool {
		self.account_pages_client.is_some()
	}

	/// The relay of its outbox (tests and manual polling).
	pub fn outbox_relay(&self) -> Arc<OutboxRelay> {
		self.relay.clone()
	}

	/// Starts the relay. Call [`RelayHandle::shutdown`] when stopping.
	pub fn spawn_outbox_relay(&self, interval: Duration) -> RelayHandle {
		spawn_relay(self.relay.clone(), interval)
	}

	/// The suspension sweep of this instance.
	pub fn suspension_sweep(&self) -> SuspensionSweep {
		SuspensionSweep::new(
			self.storage.tokens.clone(),
			self.clients.clone(),
			self.storage.uow.clone(),
			self.clock.clone(),
		)
	}

	/// Starts the maintenance. Call
	/// [`AuthorizationBackground::shutdown`] when stopping.
	pub fn spawn_background(&self) -> AuthorizationBackground {
		spawn_authorization_maintenance(
			self.suspension_sweep(),
			self.storage.housekeeping.clone(),
			self.clock.clone(),
			self.maintenance_interval,
		)
	}
}
