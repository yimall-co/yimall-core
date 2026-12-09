//! Tarea tokio del relay: una por instancia, con intervalo inyectable y
//! apagado ordenado (mismo patrón que el programador de rotación).

use std::sync::Arc;
use std::time::Duration;

use tokio::sync::watch;
use tokio::task::JoinHandle;

use super::relay::OutboxRelay;

/// Intervalo de sondeo por defecto cuando no hay nada que entregar.
pub const DEFAULT_POLL_INTERVAL: Duration = Duration::from_secs(1);

/// La tarea en marcha. Soltarla sin `shutdown` también la detiene al
/// terminar el sondeo en curso.
#[derive(Debug)]
pub struct RelayHandle {
	stop: watch::Sender<bool>,
	task: JoinHandle<()>,
}

impl RelayHandle {
	/// Apagado ordenado: el sondeo en curso termina (no se corta una entrega
	/// ni su confirmación a medias) y la tarea no vuelve a sondear.
	pub async fn shutdown(self) {
		let _ = self.stop.send(true);
		if let Err(error) = self.task.await {
			eprintln!("outbox: la tarea del relay terminó con un error: {error}");
		}
	}
}

/// Arranca la tarea: sondea de inmediato; si avanzó algo vuelve a sondear
/// sin esperar (aparece la siguiente cabeza de cada agregado); si no,
/// duerme `interval`.
pub fn spawn_relay(relay: Arc<OutboxRelay>, interval: Duration) -> RelayHandle {
	let (stop, mut stopped) = watch::channel(false);
	let task = tokio::spawn(async move {
		loop {
			if *stopped.borrow() {
				break;
			}
			let progressed = match relay.poll_once().await {
				Ok(report) => report.progress(),
				Err(error) => {
					eprintln!("outbox: fallo del sondeo del relay: {error}");
					false
				}
			};
			if progressed {
				tokio::task::yield_now().await;
				continue;
			}
			tokio::select! {
				_ = stopped.changed() => break,
				() = tokio::time::sleep(interval) => {}
			}
		}
	});
	RelayHandle { stop, task }
}

#[cfg(test)]
mod tests {
	use std::sync::Mutex;
	use std::time::Instant;

	use async_trait::async_trait;
	use serde_json::json;

	use super::*;
	use crate::outbox::{
		EventId, MemoryOutbox, NewOutboxMessage, OutboxMessage, OutboxStore, OutboxSubscriber,
		SubscriberError, SubscriberRegistry,
	};
	use crate::shared_kernel::Timestamp;

	struct Count(Mutex<usize>);

	#[async_trait]
	impl OutboxSubscriber for Count {
		fn name(&self) -> &str {
			"count"
		}
		async fn handle(&self, _: &OutboxMessage) -> Result<(), SubscriberError> {
			*self.0.lock().unwrap() += 1;
			Ok(())
		}
	}

	fn push(outbox: &MemoryOutbox, n: i64) {
		outbox
			.append(
				EventId::generate().unwrap(),
				NewOutboxMessage {
					schema_version: 1,
					event_type: "t".to_owned(),
					aggregate_type: "key".to_owned(),
					aggregate_id: "a".to_owned(),
					payload: json!({"n": n}),
					occurred_at: Timestamp::from_epoch_secs(0),
				},
			)
			.unwrap();
	}

	fn relay(outbox: &MemoryOutbox, sub: Arc<Count>) -> Arc<OutboxRelay> {
		Arc::new(OutboxRelay::new(
			Arc::new(outbox.clone()),
			SubscriberRegistry::new().subscribe("t", sub),
			Arc::new(|| Timestamp::from_epoch_secs(0)),
		))
	}

	async fn wait_empty(outbox: &MemoryOutbox) -> bool {
		let deadline = Instant::now() + Duration::from_secs(5);
		while Instant::now() < deadline {
			if outbox.pending().await.unwrap().is_empty() {
				return true;
			}
			tokio::time::sleep(Duration::from_millis(5)).await;
		}
		false
	}

	// Con progreso no espera el intervalo: una cadena de eventos de un
	// agregado se drena aunque el intervalo sea de una hora
	#[tokio::test]
	async fn it_drains_an_aggregate_chain_without_waiting_for_the_interval() {
		let outbox = MemoryOutbox::new();
		for n in 1..=5 {
			push(&outbox, n);
		}
		let sub = Arc::new(Count(Mutex::new(0)));
		let handle = spawn_relay(relay(&outbox, sub.clone()), Duration::from_secs(3_600));
		assert!(wait_empty(&outbox).await);
		assert_eq!(*sub.0.lock().unwrap(), 5);
		handle.shutdown().await;
	}

	// Sondeo periódico: entrega lo que llega después
	#[tokio::test]
	async fn it_polls_periodically() {
		let outbox = MemoryOutbox::new();
		let sub = Arc::new(Count(Mutex::new(0)));
		let handle = spawn_relay(relay(&outbox, sub.clone()), Duration::from_millis(5));
		tokio::time::sleep(Duration::from_millis(20)).await;
		push(&outbox, 1);
		assert!(wait_empty(&outbox).await);
		handle.shutdown().await;
	}

	// Apagado ordenado: no espera el intervalo y no vuelve a sondear
	#[tokio::test]
	async fn shutdown_is_prompt_and_stops_polling() {
		let outbox = MemoryOutbox::new();
		let sub = Arc::new(Count(Mutex::new(0)));
		let handle = spawn_relay(relay(&outbox, sub.clone()), Duration::from_secs(3_600));
		tokio::time::sleep(Duration::from_millis(20)).await;
		let started = Instant::now();
		handle.shutdown().await;
		assert!(started.elapsed() < Duration::from_secs(2));
		push(&outbox, 1);
		tokio::time::sleep(Duration::from_millis(50)).await;
		assert_eq!(*sub.0.lock().unwrap(), 0);
	}

	// Soltar el handle detiene la tarea
	#[tokio::test]
	async fn dropping_the_handle_stops_the_task() {
		let outbox = MemoryOutbox::new();
		let sub = Arc::new(Count(Mutex::new(0)));
		let handle = spawn_relay(relay(&outbox, sub.clone()), Duration::from_millis(5));
		tokio::time::sleep(Duration::from_millis(30)).await;
		drop(handle);
		tokio::time::sleep(Duration::from_millis(30)).await;
		push(&outbox, 1);
		tokio::time::sleep(Duration::from_millis(60)).await;
		assert_eq!(*sub.0.lock().unwrap(), 0);
	}
}
