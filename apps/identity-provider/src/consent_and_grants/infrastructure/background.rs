//! The periodic work of this context: the purge of the results whose request
//! expired (SPEC, section 12).

use std::sync::Arc;
use std::time::Duration;

use tokio::sync::watch;
use tokio::task::JoinHandle;

use crate::consent_and_grants::application::ports::{Clock, HousekeepingStore};

/// An expired result is never read: this only frees space.
pub const PURGE_INTERVAL: Duration = Duration::from_secs(300);

/// The running task; [`Self::shutdown`] stops it between two runs.
pub struct ConsentBackground {
	stop: watch::Sender<bool>,
	task: JoinHandle<()>,
}

impl ConsentBackground {
	pub async fn shutdown(self) {
		let _ = self.stop.send(true);
		let _ = self.task.await;
	}
}

/// Runs now and then every `interval`. A failed run is retried by the next.
pub fn spawn_consent_maintenance(
	housekeeping: Arc<dyn HousekeepingStore>,
	clock: Arc<dyn Clock>,
	interval: Duration,
) -> ConsentBackground {
	let (stop, mut stopped) = watch::channel(false);
	let task = tokio::spawn(async move {
		while !*stopped.borrow() {
			if housekeeping.purge_expired(clock.now()).await.is_err() {
				eprintln!("consent-and-grants: the purge of expired results failed; it will retry");
			}
			tokio::select! {
				_ = stopped.changed() => break,
				() = tokio::time::sleep(interval) => {}
			}
		}
	});
	ConsentBackground { stop, task }
}
