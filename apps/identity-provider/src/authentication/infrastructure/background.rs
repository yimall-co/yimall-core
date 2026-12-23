//! Periodic task of the context: the session maintenance (FR-051, FR-053),
//! which closes the expired sessions, delivers the pending notices to
//! `authorization` and deletes the expired transient state (section 12).
//!
//! Same mechanics as the tasks of the other contexts: it runs at once and then
//! every interval; the shutdown lets the current run finish.

use std::time::Duration;

use tokio::sync::watch;
use tokio::task::JoinHandle;

use crate::authentication::application::{CLEANUP_BATCH, LoginFlow};

/// The running task.
#[derive(Debug)]
pub struct AuthnBackground {
	stop: watch::Sender<bool>,
	task: JoinHandle<()>,
}

impl AuthnBackground {
	/// Names of the running tasks.
	pub fn task_names(&self) -> Vec<&'static str> {
		vec!["session-maintenance"]
	}

	/// Ordered shutdown: the current run ends and no other starts.
	pub async fn shutdown(self) {
		let _ = self.stop.send(true);
		if self.task.await.is_err() {
			eprintln!("authentication: the session maintenance ended with an error");
		}
	}
}

/// Starts the periodic session maintenance. A failed run is logged without data
/// and retried at the next interval.
pub fn spawn_session_maintenance(flow: LoginFlow, interval: Duration) -> AuthnBackground {
	let (stop, mut stopped) = watch::channel(false);
	let task = tokio::spawn(async move {
		loop {
			if *stopped.borrow() {
				break;
			}
			if flow.clean_up_sessions(CLEANUP_BATCH).await.is_err() {
				eprintln!("authentication: the session maintenance failed; it will retry");
			}
			if flow.purge_expired_state(CLEANUP_BATCH).await.is_err() {
				eprintln!("authentication: the purge of expired state failed; it will retry");
			}
			tokio::select! {
				_ = stopped.changed() => break,
				() = tokio::time::sleep(interval) => {}
			}
		}
	});
	AuthnBackground { stop, task }
}
