//! Programador de rotación (US-006, US-007; FR-006..FR-014, BR-005..BR-007).
//!
//! Cada instancia del Identity Provider ejecuta su propio sondeo ([`tick`]):
//! mira las claves de cada algoritmo y aplica, con el `Clock` inyectado, los
//! plazos fijos de [`rotation_policy`]: pre-publicar la siguiente (FR-006),
//! activarla y retirar la anterior (FR-007), expirar las retiradas (FR-009,
//! FR-010), reintentar con espera exponencial si falla (FR-011), retirar por
//! el límite de 97 días (FR-012) y restablecer un algoritmo sin clave activa
//! de inmediato (FR-014, decisión 16).
//!
//! **Concurrencia (NFR-007, decisión 5).** Las lecturas para decidir no
//! bloquean (`KeyQueries`). Antes de mutar, cada transición abre su propia
//! transacción, vuelve a leer las claves implicadas con `FOR UPDATE` y
//! comprueba que su estado sigue siendo el esperado: si otra instancia se
//! adelantó, el resultado es [`RotationActionKind::LostRace`], no un fallo ni
//! un duplicado. Los índices únicos parciales (una activa y una siguiente por
//! algoritmo) son la última defensa. La generación de claves, costosa,
//! ocurre antes de abrir la transacción.
//!
//! **Modo degradado (FR-033).** Sin custodia disponible el sondeo no hace
//! nada: ni genera, ni activa, ni rota, ni expira.
//!
//! Cada transición se audita en la misma transacción (FR-037, US-013), con
//! el programador de rotación como actor.
//!
//! [`tick`]: RotationScheduler::tick
//! [`rotation_policy`]: super::rotation_policy

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use super::custody::Custody;
use super::key_factory::generate_new_key;
use super::ports::{Clock, KeyGenerator, PrivateKeyCipher, Transaction, UnitOfWork};
use super::published_events::record_audit;
use super::rotation_policy::{
	activation_due, backoff_secs, expiry_due, limit_due, pre_publication_due,
};
use super::{KeyQueries, KeyView};
use crate::key_management::domain::{
	Actor, Algorithm, AuditEvent, AuditEventType, Key, KeyStatus, Kid,
};
use crate::shared_kernel::{DomainError, Timestamp};

/// Qué hizo el programador con un algoritmo en un sondeo.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RotationActionKind {
	/// Generó y publicó la clave siguiente (FR-006).
	PrePublished,
	/// Activó la siguiente y retiró la anterior (FR-007).
	Activated,
	/// La activa cumplió 97 días: pasó a retirada (FR-012).
	DisabledByLimit,
	/// Restableció un algoritmo sin clave activa, sin pre-publicación
	/// (FR-014, decisión 16).
	Recovered,
	/// Una retirada expiró y se destruyó su material (FR-009, FR-010).
	Expired,
	/// Falló la generación o la activación: evento y reintento (FR-011).
	Failed,
	/// En espera del siguiente reintento (FR-011).
	BackingOff,
	/// Otra instancia hizo antes la misma transición (NFR-007).
	LostRace,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RotationAction {
	pub algorithm: Algorithm,
	pub kind: RotationActionKind,
}

/// Resultado de un sondeo.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TickReport {
	/// Modo degradado (FR-033): no se hizo nada.
	pub degraded: bool,
	pub actions: Vec<RotationAction>,
}

impl TickReport {
	fn push(&mut self, algorithm: Algorithm, kind: RotationActionKind) {
		self.actions.push(RotationAction { algorithm, kind });
	}
}

/// Fallos seguidos de un algoritmo y cuándo se puede volver a intentar.
#[derive(Debug, Clone, Copy)]
struct FailureState {
	failures: u32,
	retry_at: Timestamp,
}

/// Resultado de una transición que no falló.
enum Step {
	Done,
	/// El estado ya no es el esperado: otra instancia se adelantó.
	LostRace,
}

/// Lo que toca hacer con un algoritmo ahora (FR-006, FR-007, FR-014).
enum Plan {
	Publish { active: Kid },
	Activate { active: Kid, next: Kid },
	RecoverWithNext { next: Kid },
	GenerateActive,
}

pub struct RotationScheduler {
	uow: Arc<dyn UnitOfWork>,
	queries: Arc<dyn KeyQueries>,
	generator: Arc<dyn KeyGenerator>,
	custody: Custody,
	clock: Arc<dyn Clock>,
	/// Estado de reintentos por algoritmo, solo en memoria de esta instancia.
	failures: Mutex<HashMap<Algorithm, FailureState>>,
}

impl RotationScheduler {
	pub fn new(
		uow: Arc<dyn UnitOfWork>,
		queries: Arc<dyn KeyQueries>,
		generator: Arc<dyn KeyGenerator>,
		custody: Custody,
		clock: Arc<dyn Clock>,
	) -> Self {
		Self {
			uow,
			queries,
			generator,
			custody,
			clock,
			failures: Mutex::new(HashMap::new()),
		}
	}

	/// ¿Puede esta instancia operar sobre material privado? Sin custodia no
	/// se arranca el sondeo periódico (FR-033).
	pub fn is_operational(&self) -> bool {
		matches!(self.custody, Custody::Available(_))
	}

	/// Un sondeo: revisa cada algoritmo y aplica lo que toque. Nunca falla:
	/// los errores se auditan (FR-011) o se registran y se reintentan en el
	/// siguiente sondeo.
	pub async fn tick(&self) -> TickReport {
		let Custody::Available(cipher) = &self.custody else {
			return TickReport {
				degraded: true,
				actions: Vec::new(),
			};
		};
		let mut report = TickReport::default();
		let views = match self.queries.list_keys().await {
			Ok(views) => views,
			Err(error) => {
				eprintln!("programador de rotación: no se pudieron leer las claves: {error}");
				return report;
			}
		};
		for algorithm in Algorithm::ALL {
			let keys: Vec<&KeyView> = views
				.iter()
				.filter(|key| key.algorithm == algorithm)
				.collect();
			// Un algoritmo sin ninguna clave lo genera el arranque (FR-003).
			if keys.is_empty() {
				continue;
			}
			self.advance(cipher.as_ref(), algorithm, &keys, &mut report)
				.await;
		}
		report
	}

	async fn advance(
		&self,
		cipher: &dyn PrivateKeyCipher,
		algorithm: Algorithm,
		keys: &[&KeyView],
		report: &mut TickReport,
	) {
		self.rotate(cipher, algorithm, keys, report).await;
		self.expire_due(algorithm, keys, report).await;
	}

	/// Pre-publica, activa, retira por límite o restablece (FR-006, FR-007,
	/// FR-012, FR-014).
	async fn rotate(
		&self,
		cipher: &dyn PrivateKeyCipher,
		algorithm: Algorithm,
		keys: &[&KeyView],
		report: &mut TickReport,
	) {
		let now = self.clock.now();
		let mut active = keys.iter().find(|key| key.status == KeyStatus::Active);
		let next = keys.iter().find(|key| key.status == KeyStatus::Next);

		// FR-012: el límite no espera a los reintentos.
		if let Some(current) = active
			&& activated_at(current).is_some_and(|at| !limit_due(at).is_after(now))
		{
			match self.disable_by_limit(&current.kid).await {
				Ok(Step::Done) => {
					report.push(algorithm, RotationActionKind::DisabledByLimit);
					active = None;
				}
				Ok(Step::LostRace) => {
					report.push(algorithm, RotationActionKind::LostRace);
					return;
				}
				Err(error) => {
					eprintln!(
						"programador de rotación: no se pudo retirar por límite ({}): {error}",
						algorithm.as_str()
					);
					return;
				}
			}
		}

		let Some(plan) = plan_for(active.copied(), next.copied(), now) else {
			return;
		};
		if self.waiting(algorithm, now) {
			report.push(algorithm, RotationActionKind::BackingOff);
			return;
		}
		let (done, result) = match plan {
			Plan::Publish { active } => (
				RotationActionKind::PrePublished,
				self.publish_next(cipher, algorithm, &active).await,
			),
			Plan::Activate { active, next } => (
				RotationActionKind::Activated,
				self.activate_next(&active, &next).await,
			),
			Plan::RecoverWithNext { next } => (
				RotationActionKind::Recovered,
				self.recover_with_next(algorithm, &next).await,
			),
			Plan::GenerateActive => (
				RotationActionKind::Recovered,
				self.generate_active(cipher, algorithm).await,
			),
		};
		match result {
			Ok(Step::Done) => {
				self.clear_failures(algorithm);
				report.push(algorithm, done);
			}
			// Perder la carrera no es un fallo (NFR-007).
			Ok(Step::LostRace) | Err(DomainError::Conflict { .. }) => {
				report.push(algorithm, RotationActionKind::LostRace);
			}
			Err(error) => {
				eprintln!(
					"programador de rotación: falló la rotación de {}: {error}",
					algorithm.as_str()
				);
				let kid = failure_subject(keys);
				self.record_failure(algorithm, kid, now).await;
				report.push(algorithm, RotationActionKind::Failed);
			}
		}
	}

	/// Expira las retiradas que cumplieron su plazo (FR-009, FR-010).
	async fn expire_due(&self, algorithm: Algorithm, keys: &[&KeyView], report: &mut TickReport) {
		let now = self.clock.now();
		for key in keys.iter().filter(|key| key.status == KeyStatus::Retired) {
			let due = key
				.retired_at
				.is_some_and(|retired_at| !expiry_due(retired_at).is_after(now));
			if !due {
				continue;
			}
			match self.expire(&key.kid).await {
				Ok(Step::Done) => report.push(algorithm, RotationActionKind::Expired),
				Ok(Step::LostRace) => report.push(algorithm, RotationActionKind::LostRace),
				// Se reintenta en el siguiente sondeo.
				Err(error) => eprintln!(
					"programador de rotación: no se pudo expirar una clave ({}): {error}",
					algorithm.as_str()
				),
			}
		}
	}

	// ---- Transiciones ------------------------------------------------------

	/// FR-006: genera la siguiente y la publica.
	async fn publish_next(
		&self,
		cipher: &dyn PrivateKeyCipher,
		algorithm: Algorithm,
		active: &Kid,
	) -> Result<Step, DomainError> {
		let new_key =
			generate_new_key(self.generator.as_ref(), cipher, algorithm, self.clock.now()).await?;
		let mut key = Key::register_next(new_key, Actor::RotationScheduler)?;
		let mut tx = self.uow.begin().await?;
		let still_active = tx.keys().find_active(algorithm).await?;
		if still_active.is_none_or(|current| current.kid() != active)
			|| tx.keys().find_next(algorithm).await?.is_some()
		{
			return Ok(Step::LostRace);
		}
		tx.keys().insert(&key).await?;
		append_events(tx.as_mut(), &mut key).await?;
		tx.commit().await?;
		Ok(Step::Done)
	}

	/// FR-007: activa la siguiente y retira la anterior.
	async fn activate_next(&self, active: &Kid, next: &Kid) -> Result<Step, DomainError> {
		let mut tx = self.uow.begin().await?;
		let (Some(mut old), Some(mut new)) =
			(tx.keys().get(active).await?, tx.keys().get(next).await?)
		else {
			return Ok(Step::LostRace);
		};
		if old.status() != KeyStatus::Active || new.status() != KeyStatus::Next {
			return Ok(Step::LostRace);
		}
		let now = self.clock.now();
		// La anterior primero: el índice único permite una sola activa.
		old.retire(now, Actor::RotationScheduler)?;
		tx.keys().save(&old).await?;
		new.activate(now, Actor::RotationScheduler)?;
		tx.keys().save(&new).await?;
		append_events(tx.as_mut(), &mut old).await?;
		append_events(tx.as_mut(), &mut new).await?;
		tx.commit().await?;
		Ok(Step::Done)
	}

	/// FR-012: la activa cumplió 97 días: retirada y evento de deshabilitación.
	async fn disable_by_limit(&self, active: &Kid) -> Result<Step, DomainError> {
		let mut tx = self.uow.begin().await?;
		let Some(mut key) = tx.keys().get(active).await? else {
			return Ok(Step::LostRace);
		};
		let now = self.clock.now();
		let still_due = key.status() == KeyStatus::Active
			&& key
				.activated_at()
				.is_some_and(|at| !limit_due(at).is_after(now));
		if !still_due {
			return Ok(Step::LostRace);
		}
		key.retire(now, Actor::RotationScheduler)?;
		tx.keys().save(&key).await?;
		append_events(tx.as_mut(), &mut key).await?;
		record_audit(
			tx.as_mut(),
			AuditEvent::new(
				AuditEventType::LimitDisable,
				key.kid().clone(),
				key.algorithm(),
				now,
				Actor::RotationScheduler,
			),
		)
		.await?;
		tx.commit().await?;
		Ok(Step::Done)
	}

	/// FR-014, decisión 16: sin activa, la siguiente publicada se activa de
	/// inmediato, sin esperar las 24 horas.
	async fn recover_with_next(
		&self,
		algorithm: Algorithm,
		next: &Kid,
	) -> Result<Step, DomainError> {
		let mut tx = self.uow.begin().await?;
		let Some(mut key) = tx.keys().get(next).await? else {
			return Ok(Step::LostRace);
		};
		if key.status() != KeyStatus::Next || tx.keys().find_active(algorithm).await?.is_some() {
			return Ok(Step::LostRace);
		}
		key.activate(self.clock.now(), Actor::RotationScheduler)?;
		tx.keys().save(&key).await?;
		append_events(tx.as_mut(), &mut key).await?;
		tx.commit().await?;
		Ok(Step::Done)
	}

	/// FR-014, decisión 16: sin activa ni siguiente, genera una clave nueva
	/// y la activa de inmediato.
	async fn generate_active(
		&self,
		cipher: &dyn PrivateKeyCipher,
		algorithm: Algorithm,
	) -> Result<Step, DomainError> {
		let new_key =
			generate_new_key(self.generator.as_ref(), cipher, algorithm, self.clock.now()).await?;
		let mut key = Key::register_active(new_key, Actor::RotationScheduler)?;
		let mut tx = self.uow.begin().await?;
		if tx.keys().find_active(algorithm).await?.is_some() {
			return Ok(Step::LostRace);
		}
		tx.keys().insert(&key).await?;
		append_events(tx.as_mut(), &mut key).await?;
		tx.commit().await?;
		Ok(Step::Done)
	}

	/// FR-009, FR-010: retirada → expirada, material destruido.
	async fn expire(&self, kid: &Kid) -> Result<Step, DomainError> {
		let mut tx = self.uow.begin().await?;
		let Some(mut key) = tx.keys().get(kid).await? else {
			return Ok(Step::LostRace);
		};
		let now = self.clock.now();
		let still_due = key.status() == KeyStatus::Retired
			&& key
				.retired_at()
				.is_some_and(|at| !expiry_due(at).is_after(now));
		if !still_due {
			return Ok(Step::LostRace);
		}
		key.expire(now, Actor::RotationScheduler)?;
		tx.keys().save(&key).await?;
		append_events(tx.as_mut(), &mut key).await?;
		tx.commit().await?;
		Ok(Step::Done)
	}

	// ---- Fallos y reintentos (FR-011) ---------------------------------------

	fn waiting(&self, algorithm: Algorithm, now: Timestamp) -> bool {
		self.failures.lock().is_ok_and(|failures| {
			failures
				.get(&algorithm)
				.is_some_and(|state| state.retry_at.is_after(now))
		})
	}

	fn clear_failures(&self, algorithm: Algorithm) {
		if let Ok(mut failures) = self.failures.lock() {
			failures.remove(&algorithm);
		}
	}

	/// Programa el siguiente intento y guarda el evento de fallo (auditoría y
	/// outbox, juntos) en su propia transacción. Si tampoco se puede guardar (p. ej. la base no responde),
	/// se registra y el reintento sigue su curso.
	async fn record_failure(&self, algorithm: Algorithm, kid: Option<Kid>, now: Timestamp) {
		if let Ok(mut failures) = self.failures.lock() {
			let count = failures
				.get(&algorithm)
				.map_or(1, |state| state.failures.saturating_add(1));
			failures.insert(
				algorithm,
				FailureState {
					failures: count,
					retry_at: now.plus_secs(backoff_secs(count)),
				},
			);
		}
		let Some(kid) = kid else { return };
		if let Err(error) = self.audit_failure(algorithm, kid, now).await {
			eprintln!(
				"programador de rotación: no se pudo guardar el evento de fallo de {}: {error}",
				algorithm.as_str()
			);
		}
	}

	async fn audit_failure(
		&self,
		algorithm: Algorithm,
		kid: Kid,
		at: Timestamp,
	) -> Result<(), DomainError> {
		let mut tx = self.uow.begin().await?;
		// FR-042: el fallo se guarda con su auditoría y su evento del outbox en
		// la misma transacción local.
		record_audit(
			tx.as_mut(),
			AuditEvent::new(
				AuditEventType::RotationFailure,
				kid,
				algorithm,
				at,
				Actor::RotationScheduler,
			),
		)
		.await?;
		tx.commit().await
	}
}

fn activated_at(key: &KeyView) -> Option<Timestamp> {
	key.activated_at
}

/// Qué hacer con el algoritmo según sus claves y la hora, o `None`.
fn plan_for(active: Option<&KeyView>, next: Option<&KeyView>, now: Timestamp) -> Option<Plan> {
	match (active, next) {
		// FR-007, FR-015: la siguiente se activa 24 horas después de publicada.
		(Some(active), Some(next)) => next
			.published_at
			.is_some_and(|at| !activation_due(at).is_after(now))
			.then(|| Plan::Activate {
				active: active.kid.clone(),
				next: next.kid.clone(),
			}),
		// FR-006: faltan 24 horas para los 90 días.
		(Some(active), None) => activated_at(active)
			.is_some_and(|at| !pre_publication_due(at).is_after(now))
			.then(|| Plan::Publish {
				active: active.kid.clone(),
			}),
		// FR-014, decisión 16.
		(None, Some(next)) => Some(Plan::RecoverWithNext {
			next: next.kid.clone(),
		}),
		(None, None) => Some(Plan::GenerateActive),
	}
}

/// La clave a la que se atribuye un fallo de rotación: la activa; si no hay,
/// la siguiente; si no, la más reciente del algoritmo.
fn failure_subject(keys: &[&KeyView]) -> Option<Kid> {
	keys.iter()
		.find(|key| key.status == KeyStatus::Active)
		.or_else(|| keys.iter().find(|key| key.status == KeyStatus::Next))
		.or_else(|| keys.last())
		.map(|key| key.kid.clone())
}

/// Guarda en la auditoría, dentro de la transacción, los eventos pendientes
/// del agregado (FR-037).
async fn append_events(tx: &mut dyn Transaction, key: &mut Key) -> Result<(), DomainError> {
	for event in key.pull_events() {
		record_audit(tx, AuditEvent::from(&event)).await?;
	}
	Ok(())
}

#[cfg(test)]
mod tests {
	use std::sync::Arc;

	use super::*;
	use crate::key_management::application::KeyView;
	use crate::key_management::application::ports::KeyMaterialQueries as _;
	use crate::key_management::application::test_support::{Env, StatusSeed};
	use crate::key_management::domain::{Actor, AuditEvent, AuditEventType, KeyStatus};

	const DAY: i64 = 86_400;
	const HOUR: i64 = 3_600;
	/// Instante inicial del `ManualClock` de `Env`.
	const T0: i64 = 1_800_000_000;
	/// Vida de una retirada: 24 h 15 min.
	const RETIRED: i64 = DAY + 15 * 60;

	fn scheduler(env: &Env) -> RotationScheduler {
		RotationScheduler::new(
			Arc::new(env.store.clone()),
			Arc::new(env.store.clone()),
			env.generator.clone(),
			env.custody.clone(),
			env.clock.clone(),
		)
	}

	fn at(env: &Env, secs_after_t0: i64) {
		env.clock
			.set(Timestamp::from_epoch_secs(T0 + secs_after_t0));
	}

	async fn keys_of(env: &Env, algorithm: Algorithm) -> Vec<KeyView> {
		env.inventory()
			.keys()
			.await
			.unwrap()
			.into_iter()
			.filter(|key| key.algorithm == algorithm)
			.collect()
	}

	async fn with_status(env: &Env, algorithm: Algorithm, status: KeyStatus) -> Vec<KeyView> {
		keys_of(env, algorithm)
			.await
			.into_iter()
			.filter(|key| key.status == status)
			.collect()
	}

	async fn events_of(env: &Env, algorithm: Algorithm, kind: AuditEventType) -> Vec<AuditEvent> {
		env.inventory()
			.audit_events()
			.await
			.unwrap()
			.into_iter()
			.filter(|event| event.algorithm() == algorithm && event.event_type() == kind)
			.collect()
	}

	fn kinds(report: &TickReport, algorithm: Algorithm) -> Vec<RotationActionKind> {
		report
			.actions
			.iter()
			.filter(|action| action.algorithm == algorithm)
			.map(|action| action.kind)
			.collect()
	}

	/// Un entorno con una clave activa de `algorithm` desde T0.
	async fn env_with_active(algorithm: Algorithm) -> (Env, Kid) {
		let env = Env::new();
		env.seed_with_status(algorithm, 201, StatusSeed::Active)
			.await;
		let kid = keys_of(&env, algorithm).await[0].kid.clone();
		(env, kid)
	}

	use crate::key_management::domain::Kid;

	// US-006 / FR-006: pre-publicación 24 horas antes de los 90 días
	#[tokio::test]
	async fn fr006_the_next_key_is_published_24_hours_before_90_days() {
		let (env, active) = env_with_active(Algorithm::Rs256).await;
		let scheduler = scheduler(&env);
		at(&env, 89 * DAY - 1);
		let report = scheduler.tick().await;
		assert!(kinds(&report, Algorithm::Rs256).is_empty());
		assert!(
			with_status(&env, Algorithm::Rs256, KeyStatus::Next)
				.await
				.is_empty()
		);

		at(&env, 89 * DAY);
		let report = scheduler.tick().await;
		assert_eq!(
			kinds(&report, Algorithm::Rs256),
			[RotationActionKind::PrePublished]
		);
		let next = with_status(&env, Algorithm::Rs256, KeyStatus::Next).await;
		assert_eq!(next.len(), 1);
		assert_eq!(
			next[0].published_at,
			Some(Timestamp::from_epoch_secs(T0 + 89 * DAY))
		);
		// la anterior sigue activa
		let current = with_status(&env, Algorithm::Rs256, KeyStatus::Active).await;
		assert_eq!(current.len(), 1);
		assert_eq!(current[0].kid, active);
		// un segundo sondeo no genera otra
		let report = scheduler.tick().await;
		assert!(kinds(&report, Algorithm::Rs256).is_empty());
		assert_eq!(env.generator.calls(), 1);
	}

	// US-006 / FR-007: a los 90 días y con 24 h publicada, activa y retira
	#[tokio::test]
	async fn fr007_at_90_days_the_published_next_key_becomes_active() {
		let (env, old) = env_with_active(Algorithm::Rs256).await;
		let scheduler = scheduler(&env);
		at(&env, 89 * DAY);
		scheduler.tick().await;
		at(&env, 90 * DAY - 1);
		let report = scheduler.tick().await;
		assert!(
			kinds(&report, Algorithm::Rs256).is_empty(),
			"aún no cumple 24 h"
		);

		at(&env, 90 * DAY);
		let report = scheduler.tick().await;
		assert_eq!(
			kinds(&report, Algorithm::Rs256),
			[RotationActionKind::Activated]
		);
		let active = with_status(&env, Algorithm::Rs256, KeyStatus::Active).await;
		assert_eq!(active.len(), 1);
		assert_ne!(active[0].kid, old);
		assert_eq!(
			active[0].activated_at,
			Some(Timestamp::from_epoch_secs(T0 + 90 * DAY))
		);
		let retired = with_status(&env, Algorithm::Rs256, KeyStatus::Retired).await;
		assert_eq!(retired.len(), 1);
		assert_eq!(retired[0].kid, old);
		assert!(
			with_status(&env, Algorithm::Rs256, KeyStatus::Next)
				.await
				.is_empty()
		);
	}

	// US-006 / FR-009, FR-010: la retirada expira a las 24 h 15 min, de firma
	// y de cifrado, y su material se destruye
	#[tokio::test]
	async fn fr009_fr010_a_retired_key_expires_after_24_hours_and_15_minutes() {
		for algorithm in [Algorithm::Rs256, Algorithm::RsaOaep] {
			let env = Env::new();
			env.seed_with_status(algorithm, 210, StatusSeed::Retired)
				.await;
			let retired = keys_of(&env, algorithm).await.remove(0);
			let scheduler = scheduler(&env);
			// con clave activa propia, para no disparar la recuperación
			env.seed_with_status(algorithm, 211, StatusSeed::Active)
				.await;

			at(&env, RETIRED - 1);
			let report = scheduler.tick().await;
			assert!(kinds(&report, algorithm).is_empty(), "{algorithm:?}");
			assert!(
				env.store
					.stored_key(&retired.kid)
					.unwrap()
					.has_private_material()
			);

			at(&env, RETIRED);
			let report = scheduler.tick().await;
			assert_eq!(kinds(&report, algorithm), [RotationActionKind::Expired]);
			let stored = env.store.stored_key(&retired.kid).unwrap();
			assert_eq!(stored.status(), KeyStatus::Expired);
			assert!(!stored.has_private_material());
			assert_eq!(
				events_of(&env, algorithm, AuditEventType::Expiration)
					.await
					.len(),
				1
			);
		}
	}

	// FR-008, FR-010: antes de expirar sigue retirada (publicada)
	#[tokio::test]
	async fn fr008_a_retired_key_stays_retired_until_its_deadline() {
		let (env, old) = env_with_active(Algorithm::RsaOaep).await;
		let scheduler = scheduler(&env);
		at(&env, 89 * DAY);
		scheduler.tick().await;
		at(&env, 90 * DAY);
		scheduler.tick().await;
		at(&env, 90 * DAY + RETIRED - 1);
		scheduler.tick().await;
		let retired = env.store.stored_key(&old).unwrap();
		assert_eq!(retired.status(), KeyStatus::Retired);
		assert!(retired.has_private_material());
		at(&env, 90 * DAY + RETIRED);
		scheduler.tick().await;
		assert_eq!(
			env.store.stored_key(&old).unwrap().status(),
			KeyStatus::Expired
		);
	}

	// FR-037 / US-013: cada transición queda auditada por el programador
	#[tokio::test]
	async fn fr037_every_transition_is_audited_with_the_scheduler_as_actor() {
		let (env, _) = env_with_active(Algorithm::Es256).await;
		let scheduler = scheduler(&env);
		for (secs, _) in [(89 * DAY, ()), (90 * DAY, ()), (90 * DAY + RETIRED, ())] {
			at(&env, secs);
			scheduler.tick().await;
		}
		let events = env.inventory().audit_events().await.unwrap();
		let types: Vec<_> = events.iter().map(AuditEvent::event_type).collect();
		assert_eq!(
			types,
			[
				AuditEventType::Generation, // la sembrada
				AuditEventType::Activation,
				AuditEventType::Generation,
				AuditEventType::Publication,
				AuditEventType::Retirement,
				AuditEventType::Activation,
				AuditEventType::Expiration,
			]
		);
		assert!(
			events
				.iter()
				.all(|e| e.actor() == &Actor::RotationScheduler)
		);
	}

	// NFR-008: con sondeos regulares, cada clave rota exactamente a los 90 días
	#[tokio::test]
	async fn nfr008_polling_rotates_at_exactly_90_days_without_failures() {
		let (env, old) = env_with_active(Algorithm::Rs256).await;
		let scheduler = scheduler(&env);
		for hour in 0..=(100 * 24) {
			at(&env, hour * HOUR);
			scheduler.tick().await;
		}
		let retired = env.store.stored_key(&old).unwrap();
		assert_eq!(
			retired.retired_at(),
			Some(Timestamp::from_epoch_secs(T0 + 90 * DAY))
		);
		// expira en el primer sondeo horario tras las 24 h 15 min
		assert_eq!(
			retired.expired_at(),
			Some(Timestamp::from_epoch_secs(T0 + 90 * DAY + 25 * HOUR))
		);
		let active = with_status(&env, Algorithm::Rs256, KeyStatus::Active).await;
		assert_eq!(active.len(), 1);
		assert_eq!(
			active[0].activated_at,
			Some(Timestamp::from_epoch_secs(T0 + 90 * DAY))
		);
		assert_eq!(env.generator.calls(), 1);
		assert!(
			events_of(&env, Algorithm::Rs256, AuditEventType::RotationFailure)
				.await
				.is_empty()
		);
	}

	// FR-011 / US-007: la generación falla; sigue activa, evento y reintento
	#[tokio::test]
	async fn fr011_a_generation_failure_keeps_the_key_active_and_records_the_failure() {
		let (env, active) = env_with_active(Algorithm::Es256).await;
		let scheduler = scheduler(&env);
		env.generator.fail_on(Algorithm::Es256);
		at(&env, 89 * DAY);
		let report = scheduler.tick().await;
		assert_eq!(
			kinds(&report, Algorithm::Es256),
			[RotationActionKind::Failed]
		);
		let current = with_status(&env, Algorithm::Es256, KeyStatus::Active).await;
		assert_eq!(current[0].kid, active);
		let failures = events_of(&env, Algorithm::Es256, AuditEventType::RotationFailure).await;
		assert_eq!(failures.len(), 1);
		assert_eq!(failures[0].kid(), &active);
		assert_eq!(
			failures[0].occurred_at(),
			Timestamp::from_epoch_secs(T0 + 89 * DAY)
		);
		assert_eq!(failures[0].actor(), &Actor::RotationScheduler);
	}

	// FR-011: el siguiente intento ocurre como pronto 1 minuto después y la
	// espera se duplica hasta 1 hora
	#[tokio::test]
	async fn fr011_retries_wait_for_the_exponential_backoff() {
		let (env, _) = env_with_active(Algorithm::Es256).await;
		let scheduler = scheduler(&env);
		env.generator.fail_on(Algorithm::Es256);
		let failures = |env: &Env| {
			let env_events = env.inventory();
			async move {
				env_events
					.audit_events()
					.await
					.unwrap()
					.iter()
					.filter(|e| e.event_type() == AuditEventType::RotationFailure)
					.count()
			}
		};
		let mut now = 89 * DAY;
		at(&env, now);
		scheduler.tick().await;
		assert_eq!(failures(&env).await, 1);
		// esperas: 60, 120, 240, 480, 960, 1920, 3600, 3600
		for (n, wait) in [60, 120, 240, 480, 960, 1_920, 3_600, 3_600]
			.into_iter()
			.enumerate()
		{
			at(&env, now + wait - 1);
			let report = scheduler.tick().await;
			assert_eq!(
				kinds(&report, Algorithm::Es256),
				[RotationActionKind::BackingOff],
				"intento {n}"
			);
			assert_eq!(failures(&env).await, n + 1);
			now += wait;
			at(&env, now);
			scheduler.tick().await;
			assert_eq!(failures(&env).await, n + 2, "intento {n}");
		}
	}

	// FR-011 / US-007: el reintento tiene éxito antes del límite
	#[tokio::test]
	async fn fr011_a_retry_before_the_limit_publishes_the_next_key() {
		let (env, _) = env_with_active(Algorithm::Es256).await;
		let scheduler = scheduler(&env);
		env.generator.fail_on(Algorithm::Es256);
		at(&env, 89 * DAY);
		scheduler.tick().await;
		env.generator.heal();
		at(&env, 91 * DAY);
		let report = scheduler.tick().await;
		assert_eq!(
			kinds(&report, Algorithm::Es256),
			[RotationActionKind::PrePublished]
		);
		// se activa tras 24 h publicada
		at(&env, 92 * DAY - 1);
		assert!(kinds(&scheduler.tick().await, Algorithm::Es256).is_empty());
		at(&env, 92 * DAY);
		assert_eq!(
			kinds(&scheduler.tick().await, Algorithm::Es256),
			[RotationActionKind::Activated]
		);
		// el éxito reinicia la espera: un fallo posterior vuelve a esperar 1 min
		assert_eq!(
			with_status(&env, Algorithm::Es256, KeyStatus::Active)
				.await
				.len(),
			1
		);
	}

	// FR-011: un fallo al activar (la base no confirma) deja todo como estaba
	#[tokio::test]
	async fn fr011_an_activation_failure_leaves_the_keys_untouched_and_retries() {
		let (env, active) = env_with_active(Algorithm::Rs256).await;
		let scheduler = scheduler(&env);
		at(&env, 89 * DAY);
		scheduler.tick().await;
		at(&env, 90 * DAY);
		env.store.fail_next_commit();
		let report = scheduler.tick().await;
		assert_eq!(
			kinds(&report, Algorithm::Rs256),
			[RotationActionKind::Failed]
		);
		assert_eq!(
			with_status(&env, Algorithm::Rs256, KeyStatus::Active).await[0].kid,
			active
		);
		assert_eq!(
			with_status(&env, Algorithm::Rs256, KeyStatus::Next)
				.await
				.len(),
			1
		);
		// ni retirada ni activación a medias en la auditoría (misma transacción)
		assert!(
			events_of(&env, Algorithm::Rs256, AuditEventType::Retirement)
				.await
				.is_empty()
		);
		assert_eq!(
			events_of(&env, Algorithm::Rs256, AuditEventType::RotationFailure)
				.await
				.len(),
			1
		);
		at(&env, 90 * DAY + 59);
		assert_eq!(
			kinds(&scheduler.tick().await, Algorithm::Rs256),
			[RotationActionKind::BackingOff]
		);
		at(&env, 90 * DAY + 60);
		assert_eq!(
			kinds(&scheduler.tick().await, Algorithm::Rs256),
			[RotationActionKind::Activated]
		);
	}

	// FR-012 / FR-013 / US-007: a los 97 días la activa pasa a retirada con
	// su evento, y la firma se rechaza por el límite
	#[tokio::test]
	async fn fr012_at_97_days_the_active_key_is_retired_and_signing_is_disabled() {
		use crate::key_management::application::KeyOperationError;
		use crate::key_management::application::SignPayload;
		use crate::key_management::application::SignRequest;
		use crate::key_management::infrastructure::crypto::RustCryptoJose;
		let env = Env::new();
		let (active, _, _) = env.seed_real(Algorithm::Es256, StatusSeed::Active).await;
		let scheduler = scheduler(&env);
		env.generator.fail_on(Algorithm::Es256);
		// la rotación falla de forma continua
		for day in [89, 90, 93] {
			at(&env, day * DAY);
			scheduler.tick().await;
		}
		at(&env, 97 * DAY - 1);
		scheduler.tick().await;
		assert_eq!(
			env.store.stored_key(&active).unwrap().status(),
			KeyStatus::Active,
			"a los 97 días menos un segundo sigue activa"
		);

		at(&env, 97 * DAY);
		let report = scheduler.tick().await;
		assert!(kinds(&report, Algorithm::Es256).contains(&RotationActionKind::DisabledByLimit));
		let retired = env.store.stored_key(&active).unwrap();
		assert_eq!(retired.status(), KeyStatus::Retired);
		assert_eq!(
			retired.retired_at(),
			Some(Timestamp::from_epoch_secs(T0 + 97 * DAY))
		);
		let limit = events_of(&env, Algorithm::Es256, AuditEventType::LimitDisable).await;
		assert_eq!(limit.len(), 1);
		assert_eq!(limit[0].kid(), &active);
		assert_eq!(limit[0].actor(), &Actor::RotationScheduler);
		assert!(
			with_status(&env, Algorithm::Es256, KeyStatus::Active)
				.await
				.is_empty()
		);

		let signer = SignPayload::new(
			Arc::new(env.store.clone()),
			Arc::new(env.store.clone()),
			env.custody.clone(),
			Arc::new(RustCryptoJose),
		);
		let request = SignRequest {
			algorithm: "ES256",
			payload: b"{}",
			typ: None,
		};
		assert_eq!(
			signer.sign(request).await.unwrap_err(),
			KeyOperationError::SigningDisabledByLimit
		);

		// FR-014: al completarse la rotación, la nueva firma de inmediato,
		// sin pre-publicación
		env.generator.heal();
		at(&env, 98 * DAY);
		let report = scheduler.tick().await;
		assert_eq!(
			kinds(&report, Algorithm::Es256),
			[RotationActionKind::Recovered]
		);
		let active_now = with_status(&env, Algorithm::Es256, KeyStatus::Active).await;
		assert_eq!(active_now.len(), 1);
		assert_ne!(active_now[0].kid, active);
		assert_eq!(
			active_now[0].activated_at,
			Some(Timestamp::from_epoch_secs(T0 + 98 * DAY))
		);
		assert!(
			with_status(&env, Algorithm::Es256, KeyStatus::Next)
				.await
				.is_empty()
		);
		assert!(
			env.store
				.active_material(Algorithm::Es256)
				.await
				.unwrap()
				.is_some()
		);
		// la recuperada no se pre-publicó: no hay ningún evento de publicación
		assert!(
			events_of(&env, Algorithm::Es256, AuditEventType::Publication)
				.await
				.is_empty()
		);
		assert_eq!(
			events_of(&env, Algorithm::Es256, AuditEventType::Activation)
				.await
				.len(),
			2
		);
	}

	// FR-012: la retirada por el límite también ocurre aunque la clave siguiente
	// esté en espera de reintento, y la activación de la siguiente es inmediata
	#[tokio::test]
	async fn fr014_a_published_next_key_is_activated_immediately_after_the_limit() {
		let (env, active) = env_with_active(Algorithm::Rs256).await;
		let scheduler = scheduler(&env);
		at(&env, 89 * DAY);
		scheduler.tick().await;
		let next = with_status(&env, Algorithm::Rs256, KeyStatus::Next)
			.await
			.remove(0);
		// la base falla en cada intento de activar hasta pasar el límite
		for day in [90, 91, 93, 95] {
			at(&env, day * DAY);
			env.store.fail_next_commit();
			scheduler.tick().await;
		}
		assert_eq!(
			env.store.stored_key(&active).unwrap().status(),
			KeyStatus::Active
		);
		at(&env, 97 * DAY);
		let report = scheduler.tick().await;
		let done = kinds(&report, Algorithm::Rs256);
		assert!(
			done.contains(&RotationActionKind::DisabledByLimit),
			"{done:?}"
		);
		assert!(done.contains(&RotationActionKind::Recovered), "{done:?}");
		let now_active = env.store.stored_key(&next.kid).unwrap();
		assert_eq!(now_active.status(), KeyStatus::Active);
		assert_eq!(
			now_active.activated_at(),
			Some(Timestamp::from_epoch_secs(T0 + 97 * DAY))
		);
	}

	// Decisión 16: un algoritmo con claves pero sin activa lo recupera el
	// programador: usa la siguiente publicada, sin esperar 24 horas
	#[tokio::test]
	async fn decision16_an_algorithm_with_keys_but_no_active_one_is_recovered() {
		let env = Env::new();
		env.seed_with_status(Algorithm::Rs256, 220, StatusSeed::Retired)
			.await;
		env.seed_with_status(Algorithm::Rs256, 221, StatusSeed::Next)
			.await;
		let next = with_status(&env, Algorithm::Rs256, KeyStatus::Next)
			.await
			.remove(0);
		let report = scheduler(&env).tick().await;
		assert_eq!(
			kinds(&report, Algorithm::Rs256),
			[RotationActionKind::Recovered]
		);
		assert_eq!(
			env.store.stored_key(&next.kid).unwrap().status(),
			KeyStatus::Active
		);
		assert_eq!(env.generator.calls(), 0);
	}

	// Decisión 16: sin siguiente, genera una nueva y la activa
	#[tokio::test]
	async fn decision16_without_a_next_key_a_new_active_one_is_generated() {
		let env = Env::new();
		env.seed_with_status(Algorithm::EdDsa, 230, StatusSeed::Expired)
			.await;
		env.seed_with_status(Algorithm::EdDsa, 231, StatusSeed::Revoked)
			.await;
		let report = scheduler(&env).tick().await;
		assert_eq!(
			kinds(&report, Algorithm::EdDsa),
			[RotationActionKind::Recovered]
		);
		assert_eq!(
			with_status(&env, Algorithm::EdDsa, KeyStatus::Active)
				.await
				.len(),
			1
		);
		assert_eq!(env.generator.calls(), 1);
	}

	// La recuperación que falla queda en el programa de reintentos
	#[tokio::test]
	async fn a_failed_recovery_is_recorded_and_retried_with_backoff() {
		let env = Env::new();
		env.seed_with_status(Algorithm::EdDsa, 232, StatusSeed::Expired)
			.await;
		env.generator.fail_on(Algorithm::EdDsa);
		let scheduler = scheduler(&env);
		assert_eq!(
			kinds(&scheduler.tick().await, Algorithm::EdDsa),
			[RotationActionKind::Failed]
		);
		assert_eq!(
			events_of(&env, Algorithm::EdDsa, AuditEventType::RotationFailure)
				.await
				.len(),
			1
		);
		assert_eq!(
			kinds(&scheduler.tick().await, Algorithm::EdDsa),
			[RotationActionKind::BackingOff]
		);
		env.generator.heal();
		at(&env, 60);
		assert_eq!(
			kinds(&scheduler.tick().await, Algorithm::EdDsa),
			[RotationActionKind::Recovered]
		);
	}

	// US-001 / decisión 16: el arranque genera los algoritmos sin claves; el
	// programador no los toca
	#[tokio::test]
	async fn an_algorithm_without_any_key_is_left_to_the_bootstrap() {
		let env = Env::new();
		at(&env, 200 * DAY);
		let report = scheduler(&env).tick().await;
		assert!(report.actions.is_empty());
		assert_eq!(env.generator.calls(), 0);
	}

	// FR-033: en modo degradado no genera, no activa, no rota ni expira
	#[tokio::test]
	async fn fr033_degraded_mode_does_nothing_at_any_deadline() {
		use crate::key_management::application::DegradedReason;
		let mut env = Env::new();
		env.seed_with_status(Algorithm::Rs256, 240, StatusSeed::Active)
			.await;
		env.seed_with_status(Algorithm::Es256, 241, StatusSeed::Retired)
			.await;
		env.seed_with_status(Algorithm::EdDsa, 242, StatusSeed::Expired)
			.await;
		env.custody = Custody::Unavailable(DegradedReason::MasterKeyMissing);
		let before = env.inventory().keys().await.unwrap();
		let events_before = env.inventory().audit_events().await.unwrap().len();
		let scheduler = scheduler(&env);
		for secs in [89 * DAY, 90 * DAY, 97 * DAY, 120 * DAY] {
			at(&env, secs);
			let report = scheduler.tick().await;
			assert!(report.degraded);
			assert!(report.actions.is_empty());
		}
		assert_eq!(env.inventory().keys().await.unwrap(), before);
		assert_eq!(
			env.inventory().audit_events().await.unwrap().len(),
			events_before
		);
		assert_eq!(env.generator.calls(), 0);
	}

	// Cada algoritmo avanza por su cuenta: el fallo de uno no frena al resto
	#[tokio::test]
	async fn algorithms_rotate_independently() {
		let env = Env::new();
		env.seed_with_status(Algorithm::Rs256, 250, StatusSeed::Active)
			.await;
		env.seed_with_status(Algorithm::Es256, 251, StatusSeed::Active)
			.await;
		env.generator.fail_on(Algorithm::Es256);
		at(&env, 89 * DAY);
		let report = scheduler(&env).tick().await;
		assert_eq!(
			kinds(&report, Algorithm::Rs256),
			[RotationActionKind::PrePublished]
		);
		assert_eq!(
			kinds(&report, Algorithm::Es256),
			[RotationActionKind::Failed]
		);
	}

	// NFR-007 / US-006: dos instancias a la vez publican una sola siguiente
	#[tokio::test]
	async fn nfr007_two_instances_publish_a_single_next_key() {
		let (env, _) = env_with_active(Algorithm::Rs256).await;
		at(&env, 89 * DAY);
		let (first, second) = (scheduler(&env), scheduler(&env));
		let (a, b) = tokio::join!(first.tick(), second.tick());
		let mut outcomes: Vec<_> = [a, b]
			.iter()
			.flat_map(|report| kinds(report, Algorithm::Rs256))
			.collect();
		outcomes.sort_by_key(|kind| format!("{kind:?}"));
		assert_eq!(
			outcomes,
			[
				RotationActionKind::LostRace,
				RotationActionKind::PrePublished
			]
		);
		assert_eq!(
			with_status(&env, Algorithm::Rs256, KeyStatus::Next)
				.await
				.len(),
			1
		);
		assert_eq!(
			with_status(&env, Algorithm::Rs256, KeyStatus::Active)
				.await
				.len(),
			1
		);
		// quien pierde no falla ni deja eventos de fallo ni duplica los suyos
		assert!(
			events_of(&env, Algorithm::Rs256, AuditEventType::RotationFailure)
				.await
				.is_empty()
		);
		assert_eq!(
			events_of(&env, Algorithm::Rs256, AuditEventType::Publication)
				.await
				.len(),
			1
		);
	}

	// NFR-007: dos instancias a la vez activan una sola vez
	#[tokio::test]
	async fn nfr007_two_instances_activate_the_next_key_once() {
		let (env, _) = env_with_active(Algorithm::Rs256).await;
		scheduler(&env);
		at(&env, 89 * DAY);
		scheduler(&env).tick().await;
		at(&env, 90 * DAY);
		let (first, second) = (scheduler(&env), scheduler(&env));
		let (a, b) = tokio::join!(first.tick(), second.tick());
		let mut outcomes: Vec<_> = [a, b]
			.iter()
			.flat_map(|report| kinds(report, Algorithm::Rs256))
			.collect();
		outcomes.sort_by_key(|kind| format!("{kind:?}"));
		// Una activa una sola vez; la otra o ya la ve hecha o pierde la carrera
		assert_eq!(
			outcomes
				.iter()
				.filter(|kind| **kind == RotationActionKind::Activated)
				.count(),
			1
		);
		assert!(
			outcomes.iter().all(|kind| matches!(
				kind,
				RotationActionKind::Activated | RotationActionKind::LostRace
			)),
			"{outcomes:?}"
		);
		assert_eq!(
			with_status(&env, Algorithm::Rs256, KeyStatus::Active)
				.await
				.len(),
			1
		);
		assert_eq!(
			with_status(&env, Algorithm::Rs256, KeyStatus::Retired)
				.await
				.len(),
			1
		);
		assert!(
			events_of(&env, Algorithm::Rs256, AuditEventType::RotationFailure)
				.await
				.is_empty()
		);
	}
}
