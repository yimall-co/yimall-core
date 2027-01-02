//! Wiring of `consent-and-grants`: its storage, its relay towards the central
//! copy and `authorization`, what it gives the other contexts and its routes.
//!
//! It is enabled together with `authorization` (decision C-01): it only works
//! on its requests and tokens. [`super::Authorization`] builds and owns it.

use std::sync::Arc;
use std::time::Duration;

use axum::Router;

use super::{Adapters, AuditSecurity, Authentication};
use crate::audit_and_security::domain::OriginContext;
use crate::audit_and_security::infrastructure::consent_acl::ConsentClientMembership;
use crate::authorization::application::ports::ConsentService;
use crate::authorization::application::{
	AdministratorAuthentication, Introspection, PendingInteractions, RevocationNotices,
};
use crate::authorization::infrastructure::Deadline as AuthorizationDeadline;
use crate::authorization::infrastructure::acl::ConsentAndGrants as ConsentAcl;
use crate::client_registry::application::{ConsentNoticeSubscriber, LookupClient};
use crate::client_registry::infrastructure::consent_acl::ConsentLifecycleNotices;
use crate::consent_and_grants::application::ports::AccessControl;
use crate::consent_and_grants::application::ports::{
	AuditQueries, ClientDirectory, Clock, ConsentRecordQueries, GrantQueries, HousekeepingStore,
	PendingRequests, UnitOfWork,
};
use crate::consent_and_grants::application::{
	AdminGrants, AdminGrantsPorts, ConsentResults, ConsentScreen, ConsentScreenPorts,
	DecideConsent, GrantMembership, LifecycleNotices, TokenRevocationSubscriber, UserGrants,
	UserGrantsPorts,
};
use crate::consent_and_grants::infrastructure::acl::{
	AuthenticationSessions, AuthorizationAccess, AuthorizationRequests, AuthorizationTokens,
	ClientRegistryDirectory,
};
use crate::consent_and_grants::infrastructure::memory::InMemoryStore;
use crate::consent_and_grants::infrastructure::postgres::{
	self, PgPool, PoolSettings, PostgresOutboxStore, PostgresQueries, PostgresUnitOfWork,
	StorageInitError,
};
use crate::consent_and_grants::infrastructure::{
	ConsentBackground, Deadline, OsEntropy, PURGE_INTERVAL, SystemClock, spawn_consent_maintenance,
};
use crate::consent_and_grants::interface::http::{ConsentHttpState, build_router};
use crate::outbox::{OutboxRelay, OutboxStore, RelayHandle, SubscriberRegistry, spawn_relay};

/// The stores of one backend.
pub(super) struct Storage {
	uow: Arc<dyn UnitOfWork>,
	grants: Arc<dyn GrantQueries>,
	records: Arc<dyn ConsentRecordQueries>,
	audit: Arc<dyn AuditQueries>,
	housekeeping: Arc<dyn HousekeepingStore>,
	outbox: Arc<dyn OutboxStore>,
}

impl Storage {
	pub(super) fn in_memory() -> Self {
		let store = InMemoryStore::new();
		Self {
			outbox: Arc::new(store.outbox()),
			uow: Arc::new(store.clone()),
			grants: Arc::new(store.clone()),
			records: Arc::new(store.clone()),
			audit: Arc::new(store.clone()),
			housekeeping: Arc::new(store),
		}
	}

	/// Opens its pool on `idp_consent_and_grants` and applies its migrations.
	pub(super) async fn postgres(url: &str, max_size: u32) -> Result<Self, StorageInitError> {
		let settings = PoolSettings {
			max_size,
			..PoolSettings::default()
		};
		let pool: PgPool = postgres::connect_pool_from_url(url, settings).await?;
		postgres::migrate(&pool).await?;
		let queries = PostgresQueries::new(pool.clone());
		Ok(Self {
			uow: Arc::new(PostgresUnitOfWork::new(pool.clone())),
			grants: Arc::new(queries.clone()),
			records: Arc::new(queries.clone()),
			audit: Arc::new(queries.clone()),
			housekeeping: Arc::new(queries),
			outbox: Arc::new(PostgresOutboxStore::new(pool)),
		})
	}

	/// The other half of the membership of BR-015 of `audit-and-security`.
	pub(super) fn membership(&self) -> ConsentClientMembership {
		ConsentClientMembership::new(GrantMembership::new(self.grants.clone()))
	}
}

/// `consent-and-grants`, enabled and ready to be connected.
pub struct ConsentAndGrants {
	storage: Storage,
	clients: Arc<dyn ClientDirectory>,
	pending: Arc<dyn PendingRequests>,
	clock: Arc<dyn Clock>,
	relay: Arc<OutboxRelay>,
}

impl ConsentAndGrants {
	/// The membership must already be in `audit`: its subscribers take it.
	pub(super) fn new(
		storage: Storage,
		registry: &Adapters,
		audit: &AuditSecurity,
		requests: PendingInteractions,
		tokens: RevocationNotices,
	) -> Self {
		// Every port over another context has a limit (BR-011).
		let clients: Arc<dyn ClientDirectory> = Arc::new(Deadline::new(Arc::new(
			ClientRegistryDirectory::new(Arc::new(LookupClient::new(registry.queries.clone()))),
		)));
		let pending: Arc<dyn PendingRequests> = Arc::new(Deadline::new(Arc::new(
			AuthorizationRequests::new(Arc::new(requests)),
		)));
		let clock: Arc<dyn Clock> = Arc::new(SystemClock);
		// The central copy (FR-054) and the revocation of tokens (FR-035).
		let subscribers = TokenRevocationSubscriber::register(
			Arc::new(Deadline::new(Arc::new(AuthorizationTokens::new(tokens)))),
			storage.uow.clone(),
			clock.clone(),
			audit.register_subscribers_of(
				OriginContext::ConsentAndGrants,
				SubscriberRegistry::new(),
			),
		);
		let relay_clock = clock.clone();
		let relay = Arc::new(OutboxRelay::new(
			storage.outbox.clone(),
			subscribers,
			Arc::new(move || relay_clock.now()),
		));
		Self {
			storage,
			clients,
			pending,
			clock,
			relay,
		}
	}

	/// The notices of the lifecycle of a client (FR-040 to FR-043). Call it
	/// before the relay of `client-registry` is built.
	pub fn register_client_registry_subscribers(
		&self,
		registry: SubscriberRegistry,
	) -> SubscriberRegistry {
		ConsentNoticeSubscriber::register(
			Arc::new(ConsentLifecycleNotices::new(self.lifecycle_notices())),
			registry,
		)
	}

	/// What clients and accounts notify (FR-038 to FR-043).
	pub(super) fn lifecycle_notices(&self) -> Arc<LifecycleNotices> {
		Arc::new(LifecycleNotices::new(
			self.clients.clone(),
			self.storage.uow.clone(),
			self.clock.clone(),
		))
	}

	/// What `authorization` asks before it issues a code.
	pub(super) fn service(&self) -> Arc<dyn ConsentService> {
		Arc::new(AuthorizationDeadline::new(Arc::new(ConsentAcl::new(
			DecideConsent::new(self.clients.clone(), self.storage.grants.clone()),
			ConsentResults::new(
				self.storage.records.clone(),
				self.pending.clone(),
				self.clock.clone(),
			),
		))))
	}

	/// The API of the user, also for the account pages (FR-133 of
	/// `identity-and-accounts`).
	pub(super) fn user_grants(&self, access: Arc<dyn AccessControl>) -> UserGrants {
		UserGrants::new(UserGrantsPorts {
			access,
			clients: self.clients.clone(),
			grants: self.storage.grants.clone(),
			uow: self.storage.uow.clone(),
			clock: self.clock.clone(),
		})
	}

	/// The screen and the APIs.
	pub(super) fn router(
		&self,
		authentication: &Authentication,
		introspection: Arc<Introspection>,
		administrators: AdministratorAuthentication,
		issuer: &str,
	) -> Router {
		let Storage {
			uow,
			grants,
			records,
			audit,
			..
		} = &self.storage;
		let (clients, clock) = (&self.clients, &self.clock);
		let access = Arc::new(Deadline::new(Arc::new(AuthorizationAccess::new(
			introspection,
			administrators,
		))));
		build_router(ConsentHttpState::new(
			ConsentScreen::new(ConsentScreenPorts {
				pending: self.pending.clone(),
				sessions: Arc::new(Deadline::new(Arc::new(AuthenticationSessions::new(
					authentication.adapters.session_queries.clone(),
				)))),
				clients: clients.clone(),
				grants: grants.clone(),
				records: records.clone(),
				uow: uow.clone(),
				clock: clock.clone(),
			}),
			self.user_grants(access.clone()),
			AdminGrants::new(AdminGrantsPorts {
				access,
				clients: clients.clone(),
				grants: grants.clone(),
				audit: audit.clone(),
				uow: uow.clone(),
				clock: clock.clone(),
			}),
			Arc::new(OsEntropy),
			issuer,
		))
	}

	/// The relay of its outbox (tests and manual polling).
	pub fn outbox_relay(&self) -> Arc<OutboxRelay> {
		self.relay.clone()
	}

	/// Starts the relay. Call [`RelayHandle::shutdown`] when stopping.
	pub fn spawn_outbox_relay(&self, interval: Duration) -> RelayHandle {
		spawn_relay(self.relay.clone(), interval)
	}

	/// Starts the purge. Call [`ConsentBackground::shutdown`] when stopping.
	pub fn spawn_background(&self) -> ConsentBackground {
		spawn_consent_maintenance(
			self.storage.housekeeping.clone(),
			self.clock.clone(),
			PURGE_INTERVAL,
		)
	}
}
