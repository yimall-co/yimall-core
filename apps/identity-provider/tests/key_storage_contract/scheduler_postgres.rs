//! Programador de rotación y API de administración contra PostgreSQL real,
//! con varias «instancias» (programadores y casos de uso independientes sobre
//! la misma base) que compiten de verdad: NFR-007 (exactamente una activa y a
//! lo sumo una siguiente por algoritmo) con índices únicos parciales y
//! `FOR UPDATE`. Se omiten sin `TEST_DATABASE_URL`.

use std::sync::Arc;
use std::sync::atomic::{AtomicU8, Ordering};

use async_trait::async_trait;
use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use identity_provider::key_management::application::ports::{
	AdminAuthError, AdminAuthenticator, AdminIdentity, Clock, GeneratedKeyPair, KeyGenerationError,
	KeyGenerator,
};
use identity_provider::key_management::application::{
	Custody, KeyAdminError, KeyInventory, KeyView, RevokeKey, RotateAlgorithm, RotationActionKind,
	RotationScheduler, TickReport,
};
use identity_provider::key_management::domain::{
	AdministratorId, Algorithm, AuditEventType, KeyStatus, PrivateKeyDer,
};
use identity_provider::key_management::infrastructure::crypto::{
	AesGcmPrivateKeyCipher, MasterKey,
};
use identity_provider::key_management::infrastructure::memory::ManualClock;
use identity_provider::key_management::infrastructure::postgres::{
	PostgresKeyQueries, PostgresUnitOfWork,
};

use super::backends::PgBackend;
use super::support::{active, jwk, store, ts};

const DAY: i64 = 86_400;
const T0: i64 = 1_800_000_000;

/// Generador determinista y rápido; cada llamada da una clave distinta y cada
/// instancia usa su rango de semillas.
struct SeededGenerator(AtomicU8);

#[async_trait]
impl KeyGenerator for SeededGenerator {
	async fn generate(&self, algorithm: Algorithm) -> Result<GeneratedKeyPair, KeyGenerationError> {
		tokio::task::yield_now().await;
		let seed = self.0.fetch_add(1, Ordering::SeqCst);
		Ok(GeneratedKeyPair {
			public_jwk: jwk(algorithm, seed),
			private_key: PrivateKeyDer::new(vec![seed; 48]).map_err(|_| KeyGenerationError)?,
		})
	}
}

struct Admin;

#[async_trait::async_trait]
impl AdminAuthenticator for Admin {
	async fn authenticate(&self, _: Option<&str>) -> Result<AdminIdentity, AdminAuthError> {
		Ok(AdminIdentity::new(
			AdministratorId::parse("admin-pg").expect("id"),
		))
	}
}

fn custody() -> Custody {
	let key = MasterKey::from_base64(&STANDARD.encode([1_u8; 32])).expect("clave maestra");
	Custody::Available(Arc::new(AesGcmPrivateKeyCipher::new(&key)))
}

fn clock() -> Arc<ManualClock> {
	Arc::new(ManualClock::new(ts(T0)))
}

/// Una «instancia» con su propio generador (rango de semillas) sobre la base
/// compartida.
struct Instance {
	scheduler: Arc<RotationScheduler>,
	rotate: Arc<RotateAlgorithm>,
	revoke: Arc<RevokeKey>,
}

fn instance(backend: &PgBackend, first_seed: u8, clock: Arc<ManualClock>) -> Instance {
	let uow = Arc::new(PostgresUnitOfWork::new(backend.pool.clone()));
	let queries = Arc::new(PostgresKeyQueries::new(backend.pool.clone()));
	let generator: Arc<dyn KeyGenerator> = Arc::new(SeededGenerator(AtomicU8::new(first_seed)));
	let clock: Arc<dyn Clock> = clock;
	Instance {
		scheduler: Arc::new(RotationScheduler::new(
			uow.clone(),
			queries.clone(),
			generator.clone(),
			custody(),
			clock.clone(),
		)),
		rotate: Arc::new(RotateAlgorithm::new(
			Arc::new(Admin),
			uow.clone(),
			queries.clone(),
			generator.clone(),
			custody(),
			clock.clone(),
		)),
		revoke: Arc::new(RevokeKey::new(
			Arc::new(Admin),
			uow,
			queries,
			generator,
			custody(),
			clock,
		)),
	}
}

/// Una clave activa por algoritmo desde T0, con semillas distintas.
async fn seed_active_keys(backend: &PgBackend) {
	let uow = PostgresUnitOfWork::new(backend.pool.clone());
	for (index, algorithm) in Algorithm::ALL.into_iter().enumerate() {
		let seed = 10 + u8::try_from(index).expect("índice");
		store(&uow, &active(algorithm, seed, T0)).await;
	}
}

fn inventory(backend: &PgBackend) -> KeyInventory {
	KeyInventory::new(Arc::new(PostgresKeyQueries::new(backend.pool.clone())))
}

async fn keys(backend: &PgBackend) -> Vec<KeyView> {
	inventory(backend).keys().await.expect("claves")
}

fn of(keys: &[KeyView], algorithm: Algorithm, status: KeyStatus) -> Vec<&KeyView> {
	keys.iter()
		.filter(|key| key.algorithm == algorithm && key.status == status)
		.collect()
}

async fn count_events(backend: &PgBackend, kind: AuditEventType) -> usize {
	inventory(backend)
		.audit_events()
		.await
		.expect("eventos")
		.iter()
		.filter(|event| event.event_type() == kind)
		.count()
}

fn kinds(report: &TickReport, algorithm: Algorithm) -> Vec<RotationActionKind> {
	report
		.actions
		.iter()
		.filter(|action| action.algorithm == algorithm)
		.map(|action| action.kind)
		.collect()
}

/// Sondea a la vez con varias instancias, en tareas paralelas.
async fn tick_together(instances: &[&Instance]) -> Vec<TickReport> {
	let handles: Vec<_> = instances
		.iter()
		.map(|instance| {
			let scheduler = instance.scheduler.clone();
			tokio::spawn(async move { scheduler.tick().await })
		})
		.collect();
	let mut reports = Vec::new();
	for handle in handles {
		reports.push(handle.await.expect("el sondeo no entra en pánico"));
	}
	reports
}

macro_rules! pg_tests {
	($($name:ident => |$backend:ident| $body:block),+ $(,)?) => {
		$(
			#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
			async fn $name() {
				let Some($backend) = PgBackend::connect_or_skip(stringify!($name)).await else {
					return;
				};
				$body
			}
		)+
	};
}

pg_tests! {
	// NFR-007 / US-006: varias instancias publican a la vez; una sola siguiente
	// por algoritmo, sin fallos ni duplicados
	four_instances_pre_publish_a_single_next_key_per_algorithm => |backend| {
		seed_active_keys(&backend).await;
		let clock = clock();
		let instances = [
			instance(&backend, 100, clock.clone()),
			instance(&backend, 130, clock.clone()),
			instance(&backend, 160, clock.clone()),
			instance(&backend, 190, clock.clone()),
		];
		clock.set(ts(T0 + 89 * DAY));
		let refs: Vec<&Instance> = instances.iter().collect();
		let reports = tick_together(&refs).await;
		for algorithm in Algorithm::ALL {
			let published = reports
				.iter()
				.flat_map(|report| kinds(report, algorithm))
				.filter(|kind| *kind == RotationActionKind::PrePublished)
				.count();
			assert_eq!(published, 1, "{algorithm:?}");
			assert!(
				reports
					.iter()
					.flat_map(|report| kinds(report, algorithm))
					.all(|kind| matches!(kind, RotationActionKind::PrePublished | RotationActionKind::LostRace)),
				"{algorithm:?}: ninguna instancia falla"
			);
		}
		let all = keys(&backend).await;
		for algorithm in Algorithm::ALL {
			assert_eq!(of(&all, algorithm, KeyStatus::Next).len(), 1, "{algorithm:?}");
			assert_eq!(of(&all, algorithm, KeyStatus::Active).len(), 1, "{algorithm:?}");
		}
		assert_eq!(all.len(), 10);
		assert_eq!(count_events(&backend, AuditEventType::RotationFailure).await, 0);
		assert_eq!(count_events(&backend, AuditEventType::Publication).await, 5);
	},

	// NFR-007: y activan una sola vez; la anterior queda retirada, una sola
	four_instances_activate_the_next_key_once => |backend| {
		seed_active_keys(&backend).await;
		let clock = clock();
		let instances = [
			instance(&backend, 100, clock.clone()),
			instance(&backend, 130, clock.clone()),
			instance(&backend, 160, clock.clone()),
		];
		clock.set(ts(T0 + 89 * DAY));
		instances[0].scheduler.tick().await;
		clock.set(ts(T0 + 90 * DAY));
		let refs: Vec<&Instance> = instances.iter().collect();
		let reports = tick_together(&refs).await;
		for algorithm in Algorithm::ALL {
			let activated = reports
				.iter()
				.flat_map(|report| kinds(report, algorithm))
				.filter(|kind| *kind == RotationActionKind::Activated)
				.count();
			assert_eq!(activated, 1, "{algorithm:?}");
		}
		let all = keys(&backend).await;
		for algorithm in Algorithm::ALL {
			assert_eq!(of(&all, algorithm, KeyStatus::Active).len(), 1, "{algorithm:?}");
			assert_eq!(of(&all, algorithm, KeyStatus::Retired).len(), 1, "{algorithm:?}");
			assert!(of(&all, algorithm, KeyStatus::Next).is_empty(), "{algorithm:?}");
		}
		assert_eq!(count_events(&backend, AuditEventType::Retirement).await, 5);
		assert_eq!(count_events(&backend, AuditEventType::Activation).await, 10);
		assert_eq!(count_events(&backend, AuditEventType::RotationFailure).await, 0);
	},

	// FR-009 / BR-010: la expiración destruye el material en la base
	an_expired_key_has_its_private_material_destroyed_in_the_database => |backend| {
		seed_active_keys(&backend).await;
		let clock = clock();
		let one = instance(&backend, 100, clock.clone());
		for secs in [89 * DAY, 90 * DAY, 91 * DAY + 15 * 60] {
			clock.set(ts(T0 + secs));
			one.scheduler.tick().await;
		}
		assert_eq!(backend.count("SELECT count(*) FROM keys WHERE status = 'expired'").await, 5);
		assert_eq!(
			backend
				.count("SELECT count(*) FROM keys WHERE status = 'expired' AND private_ciphertext IS NULL AND private_nonce IS NULL")
				.await,
			5
		);
		assert_eq!(count_events(&backend, AuditEventType::Expiration).await, 5);
		// los eventos se conservan (BR-010) y los tipos persistidos son los de la SPEC
		assert_eq!(backend.count("SELECT count(*) FROM audit_events WHERE actor_kind = 'rotation_scheduler'").await,
			backend.count("SELECT count(*) FROM audit_events").await);
	},

	// FR-012 / FR-013 / FR-014 / decisión 16 contra PostgreSQL
	the_97_day_limit_and_the_recovery_work_against_postgres => |backend| {
		seed_active_keys(&backend).await;
		let clock = clock();
		let one = instance(&backend, 100, clock.clone());
		clock.set(ts(T0 + 97 * DAY));
		// el generador de la instancia está sano: el límite y la recuperación
		// ocurren en el mismo sondeo
		let report = one.scheduler.tick().await;
		for algorithm in Algorithm::ALL {
			let done = kinds(&report, algorithm);
			assert!(done.contains(&RotationActionKind::DisabledByLimit), "{done:?}");
			assert!(done.contains(&RotationActionKind::Recovered), "{done:?}");
		}
		assert_eq!(count_events(&backend, AuditEventType::LimitDisable).await, 5);
		let all = keys(&backend).await;
		for algorithm in Algorithm::ALL {
			let active_now = of(&all, algorithm, KeyStatus::Active);
			assert_eq!(active_now.len(), 1, "{algorithm:?}");
			assert_eq!(active_now[0].activated_at, Some(ts(T0 + 97 * DAY)));
			assert_eq!(of(&all, algorithm, KeyStatus::Retired).len(), 1, "{algorithm:?}");
		}
	},

	// FR-011 contra PostgreSQL: un fallo de generación deja la activa y el evento
	a_generation_failure_is_recorded_in_the_database => |backend| {
		seed_active_keys(&backend).await;
		struct Broken;
		#[async_trait]
		impl KeyGenerator for Broken {
			async fn generate(&self, _: Algorithm) -> Result<GeneratedKeyPair, KeyGenerationError> {
				Err(KeyGenerationError)
			}
		}
		let clock = clock();
		let uow = Arc::new(PostgresUnitOfWork::new(backend.pool.clone()));
		let queries = Arc::new(PostgresKeyQueries::new(backend.pool.clone()));
		let scheduler = RotationScheduler::new(uow, queries, Arc::new(Broken), custody(), clock.clone());
		clock.set(ts(T0 + 89 * DAY));
		let report = scheduler.tick().await;
		assert!(report.actions.iter().all(|a| a.kind == RotationActionKind::Failed));
		assert_eq!(count_events(&backend, AuditEventType::RotationFailure).await, 5);
		assert_eq!(backend.count("SELECT count(*) FROM keys WHERE status = 'active'").await, 5);
		assert_eq!(backend.count("SELECT count(*) FROM keys WHERE status = 'next'").await, 0);
	},

	// NFR-007: rotaciones manuales simultáneas: una gana, las demás 409
	concurrent_manual_rotations_leave_one_next_key => |backend| {
		seed_active_keys(&backend).await;
		let clock = clock();
		let instances = [
			instance(&backend, 100, clock.clone()),
			instance(&backend, 130, clock.clone()),
			instance(&backend, 160, clock.clone()),
		];
		let handles: Vec<_> = instances
			.iter()
			.map(|i| {
				let rotate = i.rotate.clone();
				tokio::spawn(async move { rotate.handle(None, "ES256").await })
			})
			.collect();
		let mut results = Vec::new();
		for handle in handles {
			results.push(handle.await.expect("sin pánico"));
		}
		assert_eq!(results.iter().filter(|r| r.is_ok()).count(), 1, "{results:?}");
		assert!(results
			.iter()
			.filter(|r| r.is_err())
			.all(|r| matches!(r, Err(KeyAdminError::RotationInProgress))));
		let all = keys(&backend).await;
		assert_eq!(of(&all, Algorithm::Es256, KeyStatus::Next).len(), 1);
		assert_eq!(of(&all, Algorithm::Es256, KeyStatus::Active).len(), 1);
	},

	// NFR-007 / FR-017: revocaciones simultáneas de la activa: una gana, y solo
	// queda una activa nueva
	concurrent_revocations_of_the_active_key_leave_one_replacement => |backend| {
		seed_active_keys(&backend).await;
		let clock = clock();
		let instances = [
			instance(&backend, 100, clock.clone()),
			instance(&backend, 130, clock.clone()),
			instance(&backend, 160, clock.clone()),
		];
		let target = keys(&backend).await.into_iter().find(|k| k.algorithm == Algorithm::Rs256).expect("RS256").kid;
		let handles: Vec<_> = instances
			.iter()
			.map(|i| {
				let revoke = i.revoke.clone();
				let kid = target.as_str().to_owned();
				tokio::spawn(async move { revoke.handle(None, &kid).await })
			})
			.collect();
		let mut results = Vec::new();
		for handle in handles {
			results.push(handle.await.expect("sin pánico"));
		}
		assert_eq!(results.iter().filter(|r| r.is_ok()).count(), 1, "{results:?}");
		assert!(results
			.iter()
			.filter(|r| r.is_err())
			.all(|r| matches!(r, Err(KeyAdminError::KeyNotRevocable))), "{results:?}");
		let all = keys(&backend).await;
		assert_eq!(of(&all, Algorithm::Rs256, KeyStatus::Active).len(), 1);
		assert_eq!(of(&all, Algorithm::Rs256, KeyStatus::Revoked).len(), 1);
		assert_eq!(count_events(&backend, AuditEventType::Revocation).await, 1);
		assert_eq!(
			backend.count("SELECT count(*) FROM keys WHERE status = 'revoked' AND private_ciphertext IS NULL").await,
			1
		);
	},

	// Revocar la activa mientras el programador activa la siguiente: el estado
	// final es coherente, sin dos activas ni dos siguientes
	revoking_while_the_scheduler_activates_stays_consistent => |backend| {
		seed_active_keys(&backend).await;
		let clock = clock();
		let one = instance(&backend, 100, clock.clone());
		let other = instance(&backend, 130, clock.clone());
		clock.set(ts(T0 + 89 * DAY));
		one.scheduler.tick().await;
		clock.set(ts(T0 + 90 * DAY));
		let target = keys(&backend)
			.await
			.into_iter()
			.find(|k| k.algorithm == Algorithm::EdDsa && k.status == KeyStatus::Active)
			.expect("EdDSA activa")
			.kid;
		let scheduler = one.scheduler.clone();
		let revoke = other.revoke.clone();
		let kid = target.as_str().to_owned();
		let (tick, revoked) = tokio::join!(
			tokio::spawn(async move { scheduler.tick().await }),
			tokio::spawn(async move { revoke.handle(None, &kid).await })
		);
		tick.expect("sin pánico");
		// la revocación termina bien o ve la clave ya retirada y la revoca
		assert!(revoked.expect("sin pánico").is_ok());
		let all = keys(&backend).await;
		assert_eq!(of(&all, Algorithm::EdDsa, KeyStatus::Active).len(), 1);
		assert!(of(&all, Algorithm::EdDsa, KeyStatus::Next).len() <= 1);
		assert!(all.iter().any(|k| k.kid == target && k.status == KeyStatus::Revoked));
	},
}
