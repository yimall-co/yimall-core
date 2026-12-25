//! The periodic work of this context: the suspension sweep (decision D-05)
//! and the purge of expired transient records.

use std::sync::Arc;
use std::time::Duration;

use tokio::sync::watch;
use tokio::task::JoinHandle;

use crate::authorization::application::SuspensionSweep;
use crate::authorization::application::ports::{Clock, HousekeepingStore};

/// The running task; [`Self::shutdown`] stops it between two runs.
pub struct AuthorizationBackground {
	stop: watch::Sender<bool>,
	task: JoinHandle<()>,
}

impl AuthorizationBackground {
	pub async fn shutdown(self) {
		let _ = self.stop.send(true);
		let _ = self.task.await;
	}
}

/// Runs now and then every `interval`. A failed run is retried by the next.
pub fn spawn_authorization_maintenance(
	sweep: SuspensionSweep,
	housekeeping: Arc<dyn HousekeepingStore>,
	clock: Arc<dyn Clock>,
	interval: Duration,
) -> AuthorizationBackground {
	let (stop, mut stopped) = watch::channel(false);
	let task = tokio::spawn(async move {
		while !*stopped.borrow() {
			match sweep.run().await {
				Ok(report) if report.failed == 0 => {}
				_ => eprintln!("authorization: the suspension sweep failed; it will retry"),
			}
			if housekeeping.purge_expired(clock.now()).await.is_err() {
				eprintln!("authorization: the purge of expired records failed; it will retry");
			}
			tokio::select! {
				_ = stopped.changed() => break,
				() = tokio::time::sleep(interval) => {}
			}
		}
	});
	AuthorizationBackground { stop, task }
}
