//! Tarea tokio que sondea el programador de rotación (decisión 6): una por
//! instancia, con sondeo fijo (`POLL_INTERVAL`, 60 s) y el intervalo
//! inyectable para pruebas. No tiene reglas de negocio: solo llama a
//! [`RotationScheduler::tick`] y duerme.

use std::sync::Arc;
use std::time::Duration;

use tokio::sync::watch;
use tokio::task::JoinHandle;

use crate::key_management::application::RotationScheduler;

/// La tarea en marcha. Soltarla sin llamar a [`SchedulerHandle::shutdown`]
/// también la detiene al terminar el sondeo en curso.
#[derive(Debug)]
pub struct SchedulerHandle {
	stop: watch::Sender<bool>,
	task: JoinHandle<()>,
}

impl SchedulerHandle {
	/// Apagado ordenado: el sondeo en curso termina (no se corta una
	/// transacción a medias) y la tarea no vuelve a sondear.
	pub async fn shutdown(self) {
		let _ = self.stop.send(true);
		if let Err(error) = self.task.await {
			eprintln!("programador de rotación: la tarea terminó con un error: {error}");
		}
	}
}

/// Arranca la tarea: sondea de inmediato y luego cada `interval`. Sin
/// custodia (modo degradado, FR-033) no arranca nada y devuelve `None`.
pub fn spawn_rotation_scheduler(
	scheduler: Arc<RotationScheduler>,
	interval: Duration,
) -> Option<SchedulerHandle> {
	if !scheduler.is_operational() {
		return None;
	}
	let (stop, mut stopped) = watch::channel(false);
	let task = tokio::spawn(async move {
		loop {
			if *stopped.borrow() {
				break;
			}
			scheduler.tick().await;
			tokio::select! {
				// Un cambio o el cierre del canal detienen la tarea.
				_ = stopped.changed() => break,
				() = tokio::time::sleep(interval) => {}
			}
		}
	});
	Some(SchedulerHandle { stop, task })
}

#[cfg(test)]
mod tests {
	use std::time::Instant;

	use super::*;
	use crate::key_management::application::test_support::{Env, StatusSeed};
	use crate::key_management::application::{Custody, DegradedReason};
	use crate::key_management::domain::{Algorithm, KeyStatus};
	use crate::shared_kernel::Timestamp;

	const DAY: i64 = 86_400;
	const T0: i64 = 1_800_000_000;

	fn scheduler(env: &Env) -> Arc<RotationScheduler> {
		Arc::new(RotationScheduler::new(
			Arc::new(env.store.clone()),
			Arc::new(env.store.clone()),
			env.generator.clone(),
			env.custody.clone(),
			env.clock.clone(),
		))
	}

	async fn count(env: &Env, status: KeyStatus) -> usize {
		env.inventory()
			.keys()
			.await
			.unwrap()
			.iter()
			.filter(|key| key.status == status)
			.count()
	}

	async fn wait_until(env: &Env, status: KeyStatus, expected: usize) -> bool {
		let deadline = Instant::now() + Duration::from_secs(5);
		while Instant::now() < deadline {
			if count(env, status).await == expected {
				return true;
			}
			tokio::time::sleep(Duration::from_millis(5)).await;
		}
		false
	}

	// Decisión 6: sondea de inmediato y de forma periódica, con intervalo
	// inyectable
	#[tokio::test]
	async fn it_polls_immediately_and_then_periodically() {
		let env = Env::new();
		env.seed_with_status(Algorithm::Rs256, 201, StatusSeed::Active)
			.await;
		env.clock.set(Timestamp::from_epoch_secs(T0 + 89 * DAY));
		let handle = spawn_rotation_scheduler(scheduler(&env), Duration::from_millis(5)).unwrap();
		assert!(wait_until(&env, KeyStatus::Next, 1).await, "sondeo inicial");
		// un sondeo posterior ve el nuevo plazo
		env.clock.set(Timestamp::from_epoch_secs(T0 + 90 * DAY));
		assert!(
			wait_until(&env, KeyStatus::Retired, 1).await,
			"sondeo periódico"
		);
		handle.shutdown().await;
	}

	// Apagado ordenado: tras `shutdown` no hay más sondeos
	#[tokio::test]
	async fn shutdown_stops_the_polling() {
		let env = Env::new();
		env.seed_with_status(Algorithm::Rs256, 201, StatusSeed::Active)
			.await;
		let handle = spawn_rotation_scheduler(scheduler(&env), Duration::from_millis(5)).unwrap();
		tokio::time::sleep(Duration::from_millis(30)).await;
		handle.shutdown().await;
		env.clock.set(Timestamp::from_epoch_secs(T0 + 89 * DAY));
		tokio::time::sleep(Duration::from_millis(60)).await;
		assert_eq!(count(&env, KeyStatus::Next).await, 0);
	}

	// El intervalo largo no retrasa el apagado
	#[tokio::test]
	async fn shutdown_does_not_wait_for_the_interval() {
		let env = Env::new();
		env.seed_with_status(Algorithm::Rs256, 201, StatusSeed::Active)
			.await;
		let handle = spawn_rotation_scheduler(scheduler(&env), Duration::from_secs(3_600)).unwrap();
		let started = Instant::now();
		handle.shutdown().await;
		assert!(started.elapsed() < Duration::from_secs(2));
	}

	// Soltar el handle detiene la tarea
	#[tokio::test]
	async fn dropping_the_handle_stops_the_task() {
		let env = Env::new();
		env.seed_with_status(Algorithm::Rs256, 201, StatusSeed::Active)
			.await;
		let handle = spawn_rotation_scheduler(scheduler(&env), Duration::from_millis(5)).unwrap();
		tokio::time::sleep(Duration::from_millis(30)).await;
		drop(handle);
		tokio::time::sleep(Duration::from_millis(30)).await;
		env.clock.set(Timestamp::from_epoch_secs(T0 + 89 * DAY));
		tokio::time::sleep(Duration::from_millis(60)).await;
		assert_eq!(count(&env, KeyStatus::Next).await, 0);
	}

	// FR-033: sin custodia no se arranca la tarea
	#[tokio::test]
	async fn fr033_in_degraded_mode_no_task_is_started() {
		let env = Env::with_custody(Custody::Unavailable(DegradedReason::MasterKeyMissing));
		assert!(spawn_rotation_scheduler(scheduler(&env), Duration::from_millis(5)).is_none());
	}
}
