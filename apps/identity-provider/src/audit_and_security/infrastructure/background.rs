//! Tareas periódicas de `audit-and-security`, con apagado ordenado (mismo
//! patrón que el programador de rotación y el relay del outbox).
//!
//! Los casos de uso exponen `run_once`; aquí solo se les da un temporizador.
//! Cada tarea corre de inmediato al arrancar y luego cada intervalo; un error
//! se registra **sin datos** (solo el nombre de la tarea) y no la detiene: la
//! siguiente pasada reintenta.
//!
//! Solo corren las tareas cuya dependencia está configurada:
//!
//! | Tarea | Corre si |
//! | --- | --- |
//! | entrega de alertas al webhook | hay webhook configurado |
//! | firma de SETs pendientes, entrega push y barrido poll de 7 días | hay metadatos del transmisor (`IDP_ISSUER`): sin ellos no se generan SETs |
//! | purga de la copia central a 90 días | siempre |
//! | cierre de bloqueos de IP expirados | siempre |

use std::future::Future;
use std::sync::Arc;
use std::time::Duration;

use tokio::sync::watch;
use tokio::task::JoinHandle;

use super::adapters::AuditAdapters;
use crate::shared_kernel::DomainError;

/// Intervalos de las tareas y tamaño de lote.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BackgroundIntervals {
	/// Entrega de alertas al webhook, firma de SETs y envío push.
	pub delivery: Duration,
	/// Cierre de bloqueos de IP expirados.
	pub block_expiry: Duration,
	/// Purga de la copia central y barrido de SETs poll.
	pub maintenance: Duration,
	/// Entregas o SETs por pasada.
	pub batch: u32,
}

impl Default for BackgroundIntervals {
	fn default() -> Self {
		Self {
			delivery: Duration::from_secs(5),
			block_expiry: Duration::from_secs(30),
			maintenance: Duration::from_secs(3600),
			batch: 50,
		}
	}
}

/// Una tarea periódica en marcha.
#[derive(Debug)]
pub struct PeriodicTask {
	name: &'static str,
	stop: watch::Sender<bool>,
	task: JoinHandle<()>,
}

impl PeriodicTask {
	pub fn name(&self) -> &'static str {
		self.name
	}

	/// Apagado ordenado: la pasada en curso termina (no se corta un envío a
	/// medias) y la tarea no vuelve a correr.
	pub async fn shutdown(self) {
		let _ = self.stop.send(true);
		if self.task.await.is_err() {
			eprintln!(
				"audit-and-security: la tarea {} terminó con un error",
				self.name
			);
		}
	}
}

/// Arranca `job` de inmediato y luego cada `interval`.
pub fn spawn_periodic<F, Fut>(name: &'static str, interval: Duration, job: F) -> PeriodicTask
where
	F: Fn() -> Fut + Send + Sync + 'static,
	Fut: Future<Output = Result<(), DomainError>> + Send + 'static,
{
	let (stop, mut stopped) = watch::channel(false);
	let task = tokio::spawn(async move {
		loop {
			if *stopped.borrow() {
				break;
			}
			if job().await.is_err() {
				eprintln!("audit-and-security: la tarea {name} falló; se reintenta");
			}
			tokio::select! {
				_ = stopped.changed() => break,
				() = tokio::time::sleep(interval) => {}
			}
		}
	});
	PeriodicTask { name, stop, task }
}

/// El conjunto de tareas de una instancia.
#[derive(Debug, Default)]
pub struct AuditBackground {
	tasks: Vec<PeriodicTask>,
}

impl AuditBackground {
	/// Nombres de las tareas en marcha.
	pub fn task_names(&self) -> Vec<&'static str> {
		self.tasks.iter().map(PeriodicTask::name).collect()
	}

	/// Apaga todas: avisa a todas y espera a que cada una termine.
	pub async fn shutdown(self) {
		for task in &self.tasks {
			let _ = task.stop.send(true);
		}
		for task in self.tasks {
			task.shutdown().await;
		}
	}
}

impl AuditAdapters {
	/// Arranca las tareas periódicas cuyas dependencias están configuradas
	/// (ver el módulo). Hay que llamar a [`AuditBackground::shutdown`] al
	/// apagar.
	pub fn spawn_background(&self, intervals: BackgroundIntervals) -> AuditBackground {
		let batch = intervals.batch;
		let mut tasks = Vec::new();
		if let Some(webhooks) = self.deliver_pending_webhooks() {
			let webhooks = Arc::new(webhooks);
			tasks.push(spawn_periodic("webhook", intervals.delivery, move || {
				let webhooks = webhooks.clone();
				async move { webhooks.run_once(batch).await.map(drop) }
			}));
		}
		if self.transmitter.is_some() {
			let signing = self.set_signing();
			tasks.push(spawn_periodic(
				"set-signing",
				intervals.delivery,
				move || {
					let signing = signing.clone();
					async move { signing.run_once().await.map(drop) }
				},
			));
			let push = Arc::new(self.deliver_pending_sets());
			tasks.push(spawn_periodic("set-push", intervals.delivery, move || {
				let push = push.clone();
				async move { push.run_once(batch).await.map(drop) }
			}));
			let poll = Arc::new(self.expire_poll_sets());
			tasks.push(spawn_periodic(
				"set-poll-expiry",
				intervals.maintenance,
				move || {
					let poll = poll.clone();
					async move { poll.run_once().await.map(drop) }
				},
			));
		}
		let purge = Arc::new(self.purge_expired_events());
		tasks.push(spawn_periodic(
			"central-copy-purge",
			intervals.maintenance,
			move || {
				let purge = purge.clone();
				async move { purge.run().await.map(drop) }
			},
		));
		let expiry = Arc::new(self.expire_ip_blocks());
		tasks.push(spawn_periodic(
			"ip-block-expiry",
			intervals.block_expiry,
			move || {
				let expiry = expiry.clone();
				async move { expiry.run_once(batch).await.map(drop) }
			},
		));
		AuditBackground { tasks }
	}
}

#[cfg(test)]
mod tests {
	use std::sync::atomic::{AtomicU32, Ordering};
	use std::time::Instant;

	use super::*;

	async fn wait_for(mut condition: impl FnMut() -> bool) {
		let started = Instant::now();
		while !condition() {
			assert!(started.elapsed() < Duration::from_secs(5), "tiempo agotado");
			tokio::time::sleep(Duration::from_millis(5)).await;
		}
	}

	// corre de inmediato y luego cada intervalo
	#[tokio::test]
	async fn a_task_runs_at_once_and_then_every_interval() {
		let runs = Arc::new(AtomicU32::new(0));
		let counter = runs.clone();
		let task = spawn_periodic("prueba", Duration::from_millis(20), move || {
			let counter = counter.clone();
			async move {
				counter.fetch_add(1, Ordering::SeqCst);
				Ok(())
			}
		});
		wait_for(|| runs.load(Ordering::SeqCst) >= 3).await;
		task.shutdown().await;
	}

	// un error no detiene la tarea
	#[tokio::test]
	async fn an_error_does_not_stop_the_task() {
		let runs = Arc::new(AtomicU32::new(0));
		let counter = runs.clone();
		let task = spawn_periodic("prueba", Duration::from_millis(10), move || {
			let counter = counter.clone();
			async move {
				counter.fetch_add(1, Ordering::SeqCst);
				Err(DomainError::unavailable("caído"))
			}
		});
		wait_for(|| runs.load(Ordering::SeqCst) >= 3).await;
		task.shutdown().await;
	}

	// apagado: termina sin esperar el intervalo y no vuelve a correr
	#[tokio::test]
	async fn shutdown_stops_the_task_without_waiting_for_the_interval() {
		let runs = Arc::new(AtomicU32::new(0));
		let counter = runs.clone();
		let task = spawn_periodic("prueba", Duration::from_secs(3600), move || {
			let counter = counter.clone();
			async move {
				counter.fetch_add(1, Ordering::SeqCst);
				Ok(())
			}
		});
		wait_for(|| runs.load(Ordering::SeqCst) == 1).await;
		let started = Instant::now();
		task.shutdown().await;
		assert!(started.elapsed() < Duration::from_secs(2));
		assert_eq!(runs.load(Ordering::SeqCst), 1);
	}

	// una pasada en curso termina antes de apagar
	#[tokio::test]
	async fn shutdown_lets_the_running_pass_finish() {
		let started = Arc::new(AtomicU32::new(0));
		let finished = Arc::new(AtomicU32::new(0));
		let (s, f) = (started.clone(), finished.clone());
		let task = spawn_periodic("prueba", Duration::from_secs(3600), move || {
			let (s, f) = (s.clone(), f.clone());
			async move {
				s.fetch_add(1, Ordering::SeqCst);
				tokio::time::sleep(Duration::from_millis(100)).await;
				f.fetch_add(1, Ordering::SeqCst);
				Ok(())
			}
		});
		wait_for(|| started.load(Ordering::SeqCst) == 1).await;
		task.shutdown().await;
		assert_eq!(finished.load(Ordering::SeqCst), 1);
	}

	// Los bucles solo corren si su dependencia está configurada
	#[tokio::test]
	async fn only_the_configured_loops_are_spawned() {
		use crate::audit_and_security::application::TransmitterMetadata;
		use crate::audit_and_security::infrastructure::WebhookConfig;
		let intervals = BackgroundIntervals {
			delivery: Duration::from_secs(3600),
			block_expiry: Duration::from_secs(3600),
			maintenance: Duration::from_secs(3600),
			batch: 10,
		};
		let bare = AuditAdapters::in_memory().spawn_background(intervals);
		assert_eq!(bare.task_names(), ["central-copy-purge", "ip-block-expiry"]);
		bare.shutdown().await;

		let with_transmitter = AuditAdapters::in_memory()
			.with_transmitter(TransmitterMetadata::from_issuer(
				"https://idp.example.com",
				"https://idp.example.com/jwks.json",
			))
			.spawn_background(intervals);
		assert_eq!(
			with_transmitter.task_names(),
			[
				"set-signing",
				"set-push",
				"set-poll-expiry",
				"central-copy-purge",
				"ip-block-expiry"
			]
		);
		with_transmitter.shutdown().await;

		let with_webhook = AuditAdapters::in_memory()
			.with_webhook(WebhookConfig::new("https://hooks.example.com/a", "s").unwrap())
			.spawn_background(intervals);
		assert_eq!(
			with_webhook.task_names(),
			["webhook", "central-copy-purge", "ip-block-expiry"]
		);
		with_webhook.shutdown().await;
	}
}
