//! Issue and check of the one-time codes sent by email (BR-008, BR-029,
//! FR-030 to FR-034, FR-039). Shared by the second factor, the enrollment and
//! the password recovery: the limit of 3 sends per 15 minutes is one per
//! account for every purpose, and there is at most one live code per account.

use std::sync::Arc;
use std::time::Duration;

use super::flow::LoginFlow;
use super::ports::{
	Clock, CodeHasher, CodeVerdict, EmailContent, EmailMessage, EmailSender, Transaction,
	UnitOfWork,
};
use crate::authentication::domain::{
	CodePurpose, EmailAddress, EmailCode, OneTimeCode, SecretText, SendLimit, Subject,
};
use crate::shared_kernel::{DomainError, Timestamp};

/// Why a code was not issued.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum IssueError {
	/// 3 sends in 15 minutes (FR-032): when another can be asked.
	Limited {
		retry_at: Timestamp,
		retry_after_secs: u64,
	},
	/// The email provider did not accept the code (FR-039): it was discarded.
	NotSent,
	/// The storage, the randomness or the hasher failed.
	Unavailable,
}

/// A code already stored, with its value until it is mailed.
pub(super) struct IssuedCode {
	code: EmailCode,
	purpose: CodePurpose,
	raw: SecretText,
}

/// The storage or the hasher failed while checking a code.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct CodesUnavailable;

fn storage(_: DomainError) -> IssueError {
	IssueError::Unavailable
}

fn check_storage(_: DomainError) -> CodesUnavailable {
	CodesUnavailable
}

#[derive(Clone)]
pub(super) struct EmailCodes {
	unit_of_work: Arc<dyn UnitOfWork>,
	clock: Arc<dyn Clock>,
	mailer: Arc<dyn EmailSender>,
	hasher: Arc<dyn CodeHasher>,
	timeout: Duration,
}

impl EmailCodes {
	pub(super) fn new(
		base: &LoginFlow,
		mailer: Arc<dyn EmailSender>,
		hasher: Arc<dyn CodeHasher>,
	) -> Self {
		Self {
			unit_of_work: Arc::clone(&base.unit_of_work),
			clock: Arc::clone(&base.clock),
			mailer,
			hasher,
			timeout: base.timeout,
		}
	}

	/// When can a new code be sent to the account, if not now (FR-032)?
	async fn send_retry_at(
		tx: &mut dyn Transaction,
		sub: &Subject,
		now: Timestamp,
	) -> Result<Option<Timestamp>, IssueError> {
		let sends = tx
			.email_codes()
			.sends_after(sub, SendLimit::window_start(now))
			.await
			.map_err(storage)?;
		Ok(SendLimit::retry_at(&sends))
	}

	fn limited(retry_at: Timestamp, now: Timestamp) -> IssueError {
		IssueError::Limited {
			retry_at,
			retry_after_secs: u64::try_from(now.secs_until(retry_at)).unwrap_or(0),
		}
	}

	/// Pays what issuing a code costs (a random code and its hash) without
	/// storing or sending anything. The recovery of an account that cannot
	/// recover does it so its answer takes the shape of the one of an account
	/// that can (FR-059, BR-012, NFR-006).
	pub(super) async fn spend_issue_cost(&self) {
		if let Ok(code) = OneTimeCode::generate() {
			let _ = self.hasher.hash(code.secret()).await;
		}
	}

	/// FR-030, FR-031, FR-032, FR-039: generates a code, stores only its hash
	/// (replacing the previous one), counts the send and mails it. If the
	/// provider does not accept it the code is discarded; the send stays
	/// counted. Returns when the code expires.
	pub(super) async fn issue_and_send(
		&self,
		sub: &Subject,
		recipient: &EmailAddress,
		purpose: CodePurpose,
	) -> Result<Timestamp, IssueError> {
		let issued = self.issue(sub, purpose).await?;
		self.deliver(&issued, recipient).await?;
		Ok(issued.code.expires_at())
	}

	/// The first half of [`Self::issue_and_send`]: the code is stored and the
	/// send counted, but nothing was mailed yet.
	pub(super) async fn issue(
		&self,
		sub: &Subject,
		purpose: CodePurpose,
	) -> Result<IssuedCode, IssueError> {
		// Cheap early exit before paying for a hash.
		{
			let now = self.clock.now();
			let mut tx = self.unit_of_work.begin().await.map_err(storage)?;
			if let Some(retry_at) = Self::send_retry_at(tx.as_mut(), sub, now).await? {
				return Err(Self::limited(retry_at, now));
			}
		}
		let code = OneTimeCode::generate().map_err(|_| IssueError::Unavailable)?;
		let hash = self
			.hasher
			.hash(code.secret())
			.await
			.map_err(|_| IssueError::Unavailable)?;

		let now = self.clock.now();
		let mut tx = self.unit_of_work.begin().await.map_err(storage)?;
		tx.email_codes().lock_account(sub).await.map_err(storage)?;
		if let Some(retry_at) = Self::send_retry_at(tx.as_mut(), sub, now).await? {
			return Err(Self::limited(retry_at, now));
		}
		let issued = EmailCode::issue(sub.clone(), purpose, hash, now);
		tx.email_codes().save(&issued).await.map_err(storage)?;
		tx.email_codes()
			.record_send(sub, now)
			.await
			.map_err(storage)?;
		tx.commit().await.map_err(storage)?;
		Ok(IssuedCode {
			code: issued,
			purpose,
			raw: code.secret().clone(),
		})
	}

	/// The second half: mails the code, and discards it if it was not accepted
	/// in time.
	pub(super) async fn deliver(
		&self,
		issued: &IssuedCode,
		recipient: &EmailAddress,
	) -> Result<(), IssueError> {
		let message = EmailMessage {
			recipient: recipient.clone(),
			content: EmailContent::OneTimeCode {
				purpose: issued.purpose,
				code: issued.raw.clone(),
			},
		};
		match tokio::time::timeout(self.timeout, self.mailer.send(message)).await {
			Ok(Ok(())) => Ok(()),
			Ok(Err(_)) | Err(_) => {
				self.discard(&issued.code).await;
				Err(IssueError::NotSent)
			}
		}
	}

	/// Best effort: a code that never reached the user is not left valid. Only
	/// the very code that failed to send is removed.
	async fn discard(&self, issued: &EmailCode) {
		let Ok(mut tx) = self.unit_of_work.begin().await else {
			return;
		};
		let sub = issued.sub();
		if tx.email_codes().lock_account(sub).await.is_err() {
			return;
		}
		if let Ok(Some(stored)) = tx.email_codes().find(sub).await
			&& stored.hash() == issued.hash()
			&& tx.email_codes().delete(sub).await.is_ok()
		{
			let _ = tx.commit().await;
		}
	}

	/// FR-033, FR-034: checks a code presented for `purpose`. A wrong code
	/// counts as an attempt and the fifth kills the code; a good one is used up.
	pub(super) async fn check(
		&self,
		sub: &Subject,
		purpose: CodePurpose,
		presented: &SecretText,
	) -> Result<CodeVerdict, CodesUnavailable> {
		let now = self.clock.now();
		let mut tx = self.unit_of_work.begin().await.map_err(check_storage)?;
		tx.email_codes()
			.lock_account(sub)
			.await
			.map_err(check_storage)?;
		let Some(mut stored) = tx.email_codes().find(sub).await.map_err(check_storage)? else {
			return Ok(CodeVerdict::Rejected);
		};
		if stored.is_dead_at(now) {
			// Section 12: dead codes are deleted.
			tx.email_codes().delete(sub).await.map_err(check_storage)?;
			tx.commit().await.map_err(check_storage)?;
			return Ok(CodeVerdict::Rejected);
		}
		if !stored.is_usable_at(purpose, now) {
			return Ok(CodeVerdict::Rejected);
		}
		let matches = OneTimeCode::is_well_formed(presented.expose())
			&& self
				.hasher
				.verify(presented, stored.hash())
				.await
				.map_err(|_| CodesUnavailable)?;
		if matches {
			tx.email_codes().delete(sub).await.map_err(check_storage)?;
			tx.commit().await.map_err(check_storage)?;
			return Ok(CodeVerdict::Accepted);
		}
		stored.record_failure();
		if stored.is_dead_at(now) {
			tx.email_codes().delete(sub).await.map_err(check_storage)?;
		} else {
			tx.email_codes()
				.save(&stored)
				.await
				.map_err(check_storage)?;
		}
		tx.commit().await.map_err(check_storage)?;
		Ok(CodeVerdict::Rejected)
	}
}
