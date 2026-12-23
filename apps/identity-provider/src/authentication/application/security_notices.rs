//! Security notices by email (US-011: FR-072, FR-073, FR-075, FR-076, BR-016,
//! BR-017): new browser, lockout, password change and factor enrollment.
//!
//! A notice is informative and never breaks the flow it comes from: a send that
//! fails or takes more than the dependency timeout is **not retried** and the
//! flow goes on (FR-076, BR-017). The SPEC also asks to record the failure in
//! the audit trail; the audit is T-07, so the result of the send is returned
//! ([`NoticeDelivery`]) for the caller that will record it. Nothing is logged
//! here: the message carries no secret and the content of a notice has no
//! code, link, hash, token or IP (the SPEC defines none, US-011).

use std::sync::Arc;
use std::time::Duration;

use super::flow::DEPENDENCY_TIMEOUT;
use super::ports::{
	AccountDirectory, EmailContent, EmailMessage, EmailSender, RecoveryDirectory, RecoveryLookup,
	SecurityNotice,
};
use crate::authentication::domain::EmailAddress;

/// What happened to a notice.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NoticeDelivery {
	/// The provider accepted it.
	Sent,
	/// The provider refused it or did not answer in time: not retried (FR-076).
	Failed,
}

#[derive(Clone)]
pub struct SecurityNotices {
	mailer: Arc<dyn EmailSender>,
	recovery: Arc<dyn RecoveryDirectory>,
	accounts: Arc<dyn AccountDirectory>,
	timeout: Duration,
}

impl SecurityNotices {
	pub fn new(
		mailer: Arc<dyn EmailSender>,
		recovery: Arc<dyn RecoveryDirectory>,
		accounts: Arc<dyn AccountDirectory>,
	) -> Self {
		Self {
			mailer,
			recovery,
			accounts,
			timeout: DEPENDENCY_TIMEOUT,
		}
	}

	/// Another timeout (tests use a short one).
	pub fn with_timeout(mut self, timeout: Duration) -> Self {
		self.timeout = timeout;
		self
	}

	/// FR-076: one attempt, bounded in time, whose failure the caller ignores.
	pub async fn send(&self, recipient: &EmailAddress, notice: SecurityNotice) -> NoticeDelivery {
		let message = EmailMessage {
			recipient: recipient.clone(),
			content: EmailContent::SecurityNotice(notice),
		};
		match tokio::time::timeout(self.timeout, self.mailer.send(message)).await {
			Ok(Ok(())) => NoticeDelivery::Sent,
			Ok(Err(_)) | Err(_) => NoticeDelivery::Failed,
		}
	}

	/// FR-072: a pair whose identifier corresponds to an account was blocked.
	/// `None` if the identifier does not correspond to an account that can be
	/// told (unknown or not active, decision 18) or a dependency did not
	/// answer: then there is nobody to tell.
	pub async fn lockout_of(&self, identifier: &str) -> Option<NoticeDelivery> {
		let sub = match tokio::time::timeout(self.timeout, self.recovery.find(identifier)).await {
			Ok(RecoveryLookup::Recoverable { sub }) => sub,
			Ok(_) | Err(_) => return None,
		};
		let account = tokio::time::timeout(self.timeout, self.accounts.find(&sub))
			.await
			.ok()?
			.ok()??;
		Some(self.send(&account.email, SecurityNotice::Lockout).await)
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn the_service_is_cheap_to_clone_and_thread_safe() {
		fn assert_send_sync<T: Send + Sync + Clone>() {}
		assert_send_sync::<SecurityNotices>();
	}
}
