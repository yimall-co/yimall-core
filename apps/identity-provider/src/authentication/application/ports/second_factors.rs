//! Anti-Corruption Layer towards the second factors of `identity-and-accounts`
//! (BR-001, FR-029, FR-035 to FR-037, FR-041 to FR-044, FR-089, ADR-002). Own
//! types: nothing of that context leaks into this one. This context never
//! stores a factor, a secret or a backup code; it only asks.

use async_trait::async_trait;
use thiserror::Error;

use crate::authentication::domain::{RequestContext, SecretText, Subject};

/// A kind of second factor an account can have enrolled (FR-029). The backup
/// codes are not a kind: they replace the factor if it is lost.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum FactorKind {
	Totp,
	Email,
}

/// The answer to a presented code. Uniform: it never says why a code was
/// rejected.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CodeVerdict {
	Accepted,
	Rejected,
}

/// A TOTP enrollment started in `identity-and-accounts`: shown once, as the
/// text key and as the `otpauth://` URI of the QR code (FR-041). `Debug` is
/// redacted.
#[derive(Debug, Clone)]
pub struct TotpEnrollment {
	pub secret: SecretText,
	pub provisioning_uri: SecretText,
}

/// Why an operation on the factors did not complete (not a rejected code).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum FactorsError {
	/// `identity-and-accounts` did not answer or failed (FR-089): fail closed.
	#[error("identity-and-accounts is unavailable")]
	Unavailable,
	/// The account is not active any more.
	#[error("the account is not active")]
	AccountNotActive,
	/// The account already has an active TOTP.
	#[error("the account already has a TOTP factor")]
	AlreadyEnrolled,
	/// There is no TOTP enrollment waiting for its confirmation.
	#[error("there is no pending TOTP enrollment")]
	NoPendingEnrollment,
}

#[async_trait]
pub trait SecondFactorGateway: Send + Sync {
	/// Active factors of the account (FR-029); empty if it has none.
	async fn enrolled(&self, sub: &Subject) -> Result<Vec<FactorKind>, FactorsError>;

	/// FR-035, FR-036: is this TOTP code valid? Reuse in the same step is
	/// rejected by `identity-and-accounts`.
	async fn verify_totp(
		&self,
		sub: &Subject,
		code: &SecretText,
		context: &RequestContext,
	) -> Result<CodeVerdict, FactorsError>;

	/// FR-037: presents a backup code; an accepted one is marked as used by
	/// `identity-and-accounts`.
	async fn use_backup_code(
		&self,
		sub: &Subject,
		code: &SecretText,
		context: &RequestContext,
	) -> Result<CodeVerdict, FactorsError>;

	/// FR-041: starts a TOTP enrollment (a pending factor stored there).
	async fn begin_totp_enrollment(&self, sub: &Subject) -> Result<TotpEnrollment, FactorsError>;

	/// FR-042: confirms the enrollment with a code of the new secret; if valid,
	/// the factor is stored.
	async fn confirm_totp(
		&self,
		sub: &Subject,
		code: &SecretText,
		context: &RequestContext,
	) -> Result<CodeVerdict, FactorsError>;

	/// FR-043: stores the email-code factor (idempotent).
	async fn store_email_factor(
		&self,
		sub: &Subject,
		context: &RequestContext,
	) -> Result<(), FactorsError>;

	/// FR-044: generates and stores 10 backup codes; they are returned in clear
	/// only this once.
	async fn generate_backup_codes(
		&self,
		sub: &Subject,
		context: &RequestContext,
	) -> Result<Vec<SecretText>, FactorsError>;
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn the_port_is_object_safe_and_thread_safe() {
		fn assert_send_sync<T: Send + Sync + ?Sized>() {}
		assert_send_sync::<dyn SecondFactorGateway>();
	}

	#[test]
	fn an_enrollment_never_prints_its_secret() {
		let enrollment = TotpEnrollment {
			secret: SecretText::new("JBSWY3DPEHPK3PXP"),
			provisioning_uri: SecretText::new("otpauth://totp/Yimall:ana?secret=JBSWY3DPEHPK3PXP"),
		};
		let shown = format!("{enrollment:?}");
		assert!(!shown.contains("JBSWY3DPEHPK3PXP") && !shown.contains("otpauth"));
	}
}
