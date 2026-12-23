//! Adapter of the second-factor ACL towards `identity-and-accounts` (BR-001,
//! FR-029, FR-035 to FR-037, FR-041 to FR-044, FR-089, ADR-002). It uses only
//! the public application API of that context (`ListSecondFactors`,
//! `VerifyTotp`, `UseBackupCode`, `EnrollTotp`, `ConfirmTotp`,
//! `StoreEmailFactor`, `GenerateBackupCodes`) and translates its answers into
//! the own types of this one. `identity-and-accounts` already audits and
//! publishes the factor events (decision 3): nothing is republished here.

use async_trait::async_trait;

use super::identity_acl::identity_context;
use crate::authentication::application::ports::{
	CodeVerdict, FactorKind, FactorsError, SecondFactorGateway, TotpEnrollment,
};
use crate::authentication::domain::{RequestContext, SecretText, Subject};
use crate::identity_and_accounts::application::{
	CodeOutcome, ConfirmTotp, EnrollTotp, FactorsError as IdentityFactorsError,
	GenerateBackupCodes, ListSecondFactors, StoreEmailFactor, UseBackupCode, VerifyTotp,
};
use crate::identity_and_accounts::domain as identity;

#[derive(Clone)]
pub struct IdentitySecondFactorsAcl {
	list: ListSecondFactors,
	verify_totp: VerifyTotp,
	use_backup_code: UseBackupCode,
	enroll_totp: EnrollTotp,
	confirm_totp: ConfirmTotp,
	store_email: StoreEmailFactor,
	generate_backup_codes: GenerateBackupCodes,
}

/// The use cases of `identity-and-accounts` the ACL wraps.
pub struct IdentityFactorUseCases {
	pub list: ListSecondFactors,
	pub verify_totp: VerifyTotp,
	pub use_backup_code: UseBackupCode,
	pub enroll_totp: EnrollTotp,
	pub confirm_totp: ConfirmTotp,
	pub store_email: StoreEmailFactor,
	pub generate_backup_codes: GenerateBackupCodes,
}

impl IdentitySecondFactorsAcl {
	pub fn new(use_cases: IdentityFactorUseCases) -> Self {
		Self {
			list: use_cases.list,
			verify_totp: use_cases.verify_totp,
			use_backup_code: use_cases.use_backup_code,
			enroll_totp: use_cases.enroll_totp,
			confirm_totp: use_cases.confirm_totp,
			store_email: use_cases.store_email,
			generate_backup_codes: use_cases.generate_backup_codes,
		}
	}
}

fn account(sub: &Subject) -> Result<identity::AccountId, FactorsError> {
	// A `sub` that is not a UUID v4 breaks the contract (OQ-001): fail closed.
	identity::AccountId::restore(sub.as_str()).map_err(|_| FactorsError::Unavailable)
}

fn secret(text: &SecretText) -> identity::SecretText {
	identity::SecretText::new(text.expose())
}

fn translate(error: IdentityFactorsError) -> FactorsError {
	match error {
		IdentityFactorsError::AccountNotActive => FactorsError::AccountNotActive,
		IdentityFactorsError::AlreadyEnrolled => FactorsError::AlreadyEnrolled,
		IdentityFactorsError::NoPendingEnrollment => FactorsError::NoPendingEnrollment,
		// No key, a bad secret or a storage failure: this context cannot go on.
		IdentityFactorsError::NotConfigured
		| IdentityFactorsError::InvalidSecret
		| IdentityFactorsError::Unavailable(_) => FactorsError::Unavailable,
	}
}

fn verdict(outcome: CodeOutcome) -> CodeVerdict {
	match outcome {
		CodeOutcome::Accepted => CodeVerdict::Accepted,
		CodeOutcome::Rejected => CodeVerdict::Rejected,
	}
}

#[async_trait]
impl SecondFactorGateway for IdentitySecondFactorsAcl {
	async fn enrolled(&self, sub: &Subject) -> Result<Vec<FactorKind>, FactorsError> {
		let kinds = self.list.execute(&account(sub)?).await.map_err(translate)?;
		Ok(kinds
			.into_iter()
			.map(|kind| match kind {
				identity::FactorKind::Totp => FactorKind::Totp,
				identity::FactorKind::Email => FactorKind::Email,
			})
			.collect())
	}

	async fn verify_totp(
		&self,
		sub: &Subject,
		code: &SecretText,
		context: &RequestContext,
	) -> Result<CodeVerdict, FactorsError> {
		self.verify_totp
			.execute_with_context(&account(sub)?, &secret(code), &identity_context(context))
			.await
			.map(verdict)
			.map_err(translate)
	}

	async fn use_backup_code(
		&self,
		sub: &Subject,
		code: &SecretText,
		context: &RequestContext,
	) -> Result<CodeVerdict, FactorsError> {
		self.use_backup_code
			.execute_with_context(&account(sub)?, &secret(code), &identity_context(context))
			.await
			.map(verdict)
			.map_err(translate)
	}

	async fn begin_totp_enrollment(&self, sub: &Subject) -> Result<TotpEnrollment, FactorsError> {
		let enrollment = self
			.enroll_totp
			.execute(&account(sub)?)
			.await
			.map_err(translate)?;
		Ok(TotpEnrollment {
			secret: SecretText::new(enrollment.secret.expose()),
			provisioning_uri: SecretText::new(enrollment.provisioning_uri.expose()),
		})
	}

	async fn confirm_totp(
		&self,
		sub: &Subject,
		code: &SecretText,
		context: &RequestContext,
	) -> Result<CodeVerdict, FactorsError> {
		self.confirm_totp
			.execute_with_context(&account(sub)?, &secret(code), &identity_context(context))
			.await
			.map(verdict)
			.map_err(translate)
	}

	async fn store_email_factor(
		&self,
		sub: &Subject,
		context: &RequestContext,
	) -> Result<(), FactorsError> {
		self.store_email
			.execute_with_context(&account(sub)?, &identity_context(context))
			.await
			.map_err(translate)
	}

	async fn generate_backup_codes(
		&self,
		sub: &Subject,
		context: &RequestContext,
	) -> Result<Vec<SecretText>, FactorsError> {
		let codes = self
			.generate_backup_codes
			.execute_with_context(&account(sub)?, &identity_context(context))
			.await
			.map_err(translate)?;
		Ok(codes
			.iter()
			.map(|code| SecretText::new(code.expose()))
			.collect())
	}
}
