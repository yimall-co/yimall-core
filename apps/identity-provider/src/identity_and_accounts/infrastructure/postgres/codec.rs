//! Conversión entre el dominio y las entidades SeaORM.
//!
//! El esquema de persistencia vive solo aquí, en `entity/` y en `migration/`.
//! Los instantes se guardan como `timestamptz` y se leen como segundos desde
//! la época. Una fila que no se puede interpretar es un fallo de
//! almacenamiento (`Unavailable`), no un error del llamante.

use sea_orm::ActiveValue::{NotSet, Set};
use sea_orm::prelude::{Date, DateTimeUtc};

use super::entity::{
	account, audit_event, backup_code, erased_account, outbox_failed_event, outbox_message,
	registration_verification, second_factor,
};
use super::error::corrupt;
use crate::identity_and_accounts::domain::{
	Account, AccountAuditEvent, AccountId, AccountOrigin, AccountState, AdminRole, Alias,
	AuditActor, AuditKind, BackupCodeEntry, BackupCodeSet, BirthDate, Email, EncryptedSecret,
	ErasedAccount, FactorKind, FactorStatus, PasswordHash, PersonName, Phone, Profile,
	RegistrationVerification, RestoredAccount, RestoredAuditEvent, RestoredFactor,
	RestoredVerification, ScheduledDeletion, SecondFactor, SourceIp, TermsAcceptance, TokenHash,
	UserAgent,
};
use crate::outbox::{EventId, FailedEvent, OutboxMessage};
use crate::shared_kernel::{DomainError, Timestamp};

use super::entity::email_change;
use crate::identity_and_accounts::domain::{EmailChange, RestoredEmailChange};

/// Formato ISO 8601 de las fechas sin hora.
const ISO_DATE: &str = "%Y-%m-%d";

/// Segundos desde la época -> instante de la columna `timestamptz`.
pub(super) fn to_datetime(at: Timestamp) -> Result<DateTimeUtc, DomainError> {
	DateTimeUtc::from_timestamp(at.epoch_secs(), 0)
		.ok_or_else(|| DomainError::unavailable("instante fuera del rango del almacenamiento"))
}

/// Instante de la columna `timestamptz` -> [`Timestamp`].
pub(super) fn to_timestamp(at: DateTimeUtc) -> Timestamp {
	Timestamp::from_epoch_secs(at.timestamp())
}

fn optional_datetime(at: Option<Timestamp>) -> Result<Option<DateTimeUtc>, DomainError> {
	at.map(to_datetime).transpose()
}

pub(super) fn birth_date_from(date: Date) -> Result<BirthDate, DomainError> {
	BirthDate::parse(&date.format(ISO_DATE).to_string()).map_err(|_| corrupt())
}

// ---- Cuentas ---------------------------------------------------------------

pub(super) fn account_to_active(account: &Account) -> Result<account::ActiveModel, DomainError> {
	let profile = account.profile();
	Ok(account::ActiveModel {
		sub: Set(account.id().as_str().to_owned()),
		state: Set(account.state().as_str().to_owned()),
		origin: Set(account.origin().as_str().to_owned()),
		email: Set(profile.email().as_str().to_owned()),
		email_verified: Set(account.email_verified()),
		admin_role: Set(account.admin_role().is_granted()),
		given_name: Set(profile.given_name().as_str().to_owned()),
		family_name: Set(profile.family_name().as_str().to_owned()),
		birth_date: Set(
			Date::parse_from_str(&profile.birth_date().date().to_iso(), ISO_DATE).map_err(
				|_| DomainError::unavailable("fecha fuera del rango del almacenamiento"),
			)?,
		),
		alias: Set(profile.alias().map(|a| a.as_str().to_owned())),
		alias_key: Set(profile.alias().map(Alias::uniqueness_key)),
		phone: Set(profile.phone().map(|p| p.as_str().to_owned())),
		password_hash: Set(account.password_hash().as_phc().to_owned()),
		password_changed_at: Set(optional_datetime(account.password_changed_at())?),
		terms_version: Set(account.terms().version().to_owned()),
		terms_accepted_at: Set(to_datetime(account.terms().accepted_at())?),
		deletion_due_at: Set(optional_datetime(account.deletion().map(|d| d.due_at))?),
		state_before_deletion: Set(account.deletion().map(|d| d.previous.as_str().to_owned())),
		cancel_link_hash: Set(account
			.deletion()
			.and_then(|d| d.cancel_link.as_ref())
			.map(|link| link.as_str().to_owned())),
		created_at: Set(to_datetime(account.created_at())?),
		updated_at: Set(to_datetime(account.updated_at())?),
	})
}

pub(super) fn account_from_model(row: account::Model) -> Result<Account, DomainError> {
	let profile = Profile::restore(
		Email::parse(&row.email).map_err(|_| corrupt())?,
		PersonName::parse(&row.given_name).map_err(|_| corrupt())?,
		PersonName::parse(&row.family_name).map_err(|_| corrupt())?,
		birth_date_from(row.birth_date)?,
		row.alias
			.map(|alias| Alias::parse(&alias))
			.transpose()
			.map_err(|_| corrupt())?,
		row.phone
			.map(|phone| Phone::parse(&phone))
			.transpose()
			.map_err(|_| corrupt())?,
	);
	let deletion = match (row.deletion_due_at, row.state_before_deletion) {
		(Some(due_at), Some(previous)) => Some(ScheduledDeletion {
			due_at: to_timestamp(due_at),
			previous: AccountState::parse(&previous).ok_or_else(corrupt)?,
			cancel_link: row
				.cancel_link_hash
				.map(|hash| TokenHash::restore(&hash))
				.transpose()
				.map_err(|_| corrupt())?,
		}),
		(None, None) => None,
		_ => return Err(corrupt()),
	};
	Ok(Account::restore(RestoredAccount {
		id: AccountId::restore(&row.sub).map_err(|_| corrupt())?,
		state: AccountState::parse(&row.state).ok_or_else(corrupt)?,
		origin: AccountOrigin::parse(&row.origin).ok_or_else(corrupt)?,
		email_verified: row.email_verified,
		admin_role: AdminRole::from_flag(row.admin_role),
		profile,
		password_hash: PasswordHash::restore(&row.password_hash).map_err(|_| corrupt())?,
		password_changed_at: row.password_changed_at.map(to_timestamp),
		terms: TermsAcceptance::new(row.terms_version, to_timestamp(row.terms_accepted_at)),
		deletion,
		created_at: to_timestamp(row.created_at),
		updated_at: to_timestamp(row.updated_at),
	}))
}

pub(super) fn erased_to_active(
	erased: &ErasedAccount,
) -> Result<erased_account::ActiveModel, DomainError> {
	Ok(erased_account::ActiveModel {
		sub: Set(erased.id().as_str().to_owned()),
		terms_version: Set(erased.terms().version().to_owned()),
		terms_accepted_at: Set(to_datetime(erased.terms().accepted_at())?),
		erased_at: Set(to_datetime(erased.erased_at())?),
	})
}

pub(super) fn erased_from_model(row: erased_account::Model) -> Result<ErasedAccount, DomainError> {
	Ok(ErasedAccount::new(
		AccountId::restore(&row.sub).map_err(|_| corrupt())?,
		TermsAcceptance::new(row.terms_version, to_timestamp(row.terms_accepted_at)),
		to_timestamp(row.erased_at),
	))
}

pub(super) fn email_change_to_active(
	change: &EmailChange,
) -> Result<email_change::ActiveModel, DomainError> {
	Ok(email_change::ActiveModel {
		account_id: Set(change.account_id().as_str().to_owned()),
		new_email: Set(change.new_email().as_str().to_owned()),
		code_hash: Set(change.code_hash().as_phc().to_owned()),
		issued_at: Set(to_datetime(change.issued_at())?),
		expires_at: Set(to_datetime(change.expires_at())?),
		failed_attempts: Set(i32::try_from(change.failed_attempts()).unwrap_or(i32::MAX)),
	})
}

pub(super) fn email_change_from_model(
	row: email_change::Model,
) -> Result<EmailChange, DomainError> {
	Ok(EmailChange::restore(RestoredEmailChange {
		account_id: AccountId::restore(&row.account_id).map_err(|_| corrupt())?,
		new_email: Email::parse(&row.new_email).map_err(|_| corrupt())?,
		code_hash: PasswordHash::restore(&row.code_hash).map_err(|_| corrupt())?,
		issued_at: to_timestamp(row.issued_at),
		expires_at: to_timestamp(row.expires_at),
		failed_attempts: u32::try_from(row.failed_attempts).map_err(|_| corrupt())?,
	}))
}

// ---- Verificaciones --------------------------------------------------------

pub(super) fn verification_to_active(
	verification: &RegistrationVerification,
) -> Result<registration_verification::ActiveModel, DomainError> {
	Ok(registration_verification::ActiveModel {
		account_id: Set(verification.account_id().as_str().to_owned()),
		email: Set(verification.email().as_str().to_owned()),
		code_hash: Set(verification.code_hash().as_phc().to_owned()),
		browser_token_hash: Set(verification.browser_token_hash().as_str().to_owned()),
		issued_at: Set(to_datetime(verification.issued_at())?),
		expires_at: Set(to_datetime(verification.expires_at())?),
		failed_attempts: Set(i32::try_from(verification.failed_attempts()).unwrap_or(i32::MAX)),
		consumed_at: Set(optional_datetime(verification.consumed_at())?),
	})
}

pub(super) fn verification_from_model(
	row: registration_verification::Model,
) -> Result<RegistrationVerification, DomainError> {
	Ok(RegistrationVerification::restore(RestoredVerification {
		account_id: AccountId::restore(&row.account_id).map_err(|_| corrupt())?,
		email: Email::parse(&row.email).map_err(|_| corrupt())?,
		code_hash: PasswordHash::restore(&row.code_hash).map_err(|_| corrupt())?,
		browser_token_hash: TokenHash::restore(&row.browser_token_hash).map_err(|_| corrupt())?,
		issued_at: to_timestamp(row.issued_at),
		expires_at: to_timestamp(row.expires_at),
		failed_attempts: u32::try_from(row.failed_attempts).map_err(|_| corrupt())?,
		consumed_at: row.consumed_at.map(to_timestamp),
	}))
}

// ---- Segundos factores y códigos de respaldo -------------------------------

pub(super) fn factor_to_active(
	factor: &SecondFactor,
) -> Result<second_factor::ActiveModel, DomainError> {
	Ok(second_factor::ActiveModel {
		account_id: Set(factor.account_id().as_str().to_owned()),
		kind: Set(factor.kind().as_str().to_owned()),
		status: Set(factor.status().as_str().to_owned()),
		secret_encrypted: Set(factor.secret().map(|s| s.as_bytes().to_vec())),
		last_accepted_step: Set(factor.last_accepted_step()),
		created_at: Set(to_datetime(factor.created_at())?),
		confirmed_at: Set(optional_datetime(factor.confirmed_at())?),
	})
}

pub(super) fn factor_from_model(row: second_factor::Model) -> Result<SecondFactor, DomainError> {
	Ok(SecondFactor::restore(RestoredFactor {
		account_id: AccountId::restore(&row.account_id).map_err(|_| corrupt())?,
		kind: FactorKind::parse(&row.kind).ok_or_else(corrupt)?,
		status: FactorStatus::parse(&row.status).ok_or_else(corrupt)?,
		secret: row
			.secret_encrypted
			.map(EncryptedSecret::restore)
			.transpose()
			.map_err(|_| corrupt())?,
		last_accepted_step: row.last_accepted_step,
		created_at: to_timestamp(row.created_at),
		confirmed_at: row.confirmed_at.map(to_timestamp),
	}))
}

/// Una fila por código, en la posición que ocupa en el conjunto.
pub(super) fn backup_codes_to_active(
	set: &BackupCodeSet,
) -> Result<Vec<backup_code::ActiveModel>, DomainError> {
	set.entries()
		.iter()
		.enumerate()
		.map(|(slot, entry)| {
			Ok(backup_code::ActiveModel {
				account_id: Set(set.account_id().as_str().to_owned()),
				slot: Set(i16::try_from(slot).map_err(|_| corrupt())?),
				code_hash: Set(entry.hash().as_phc().to_owned()),
				issued_at: Set(to_datetime(set.issued_at())?),
				used_at: Set(optional_datetime(entry.used_at())?),
			})
		})
		.collect()
}

/// `rows` son las filas de una cuenta, ordenadas por posición.
pub(super) fn backup_codes_from_models(
	account: &AccountId,
	rows: Vec<backup_code::Model>,
) -> Result<Option<BackupCodeSet>, DomainError> {
	let Some(issued_at) = rows.last().map(|row| to_timestamp(row.issued_at)) else {
		return Ok(None);
	};
	let entries = rows
		.into_iter()
		.map(|row| {
			Ok(BackupCodeEntry::restore(
				PasswordHash::restore(&row.code_hash).map_err(|_| corrupt())?,
				row.used_at.map(to_timestamp),
			))
		})
		.collect::<Result<Vec<_>, DomainError>>()?;
	BackupCodeSet::restore(account.clone(), issued_at, entries)
		.map(Some)
		.map_err(|_| corrupt())
}

// ---- Auditoría -------------------------------------------------------------

pub(super) fn audit_to_active(
	event: &AccountAuditEvent,
) -> Result<audit_event::ActiveModel, DomainError> {
	Ok(audit_event::ActiveModel {
		id: NotSet,
		event_type: Set(event.kind().as_str().to_owned()),
		subject: Set(event.subject().map(|sub| sub.as_str().to_owned())),
		actor_kind: Set(event.actor().kind_name().to_owned()),
		actor_value: Set(event.actor().value().map(str::to_owned)),
		ip: Set(event.ip().map(|ip| ip.to_string())),
		user_agent: Set(event.user_agent().map(|ua| ua.as_str().to_owned())),
		occurred_at: Set(to_datetime(event.occurred_at())?),
		source_event_id: Set(event.source_event_id().map(str::to_owned)),
	})
}

pub(super) fn audit_from_model(row: audit_event::Model) -> Result<AccountAuditEvent, DomainError> {
	Ok(AccountAuditEvent::restore(RestoredAuditEvent {
		kind: AuditKind::parse(&row.event_type).ok_or_else(corrupt)?,
		subject: row
			.subject
			.map(|raw| AccountId::restore(&raw))
			.transpose()
			.map_err(|_| corrupt())?,
		actor: AuditActor::restore(&row.actor_kind, row.actor_value.as_deref())
			.ok_or_else(corrupt)?,
		ip: row
			.ip
			.map(|raw| raw.parse::<std::net::IpAddr>().map(SourceIp::new))
			.transpose()
			.map_err(|_| corrupt())?,
		user_agent: row
			.user_agent
			.map(|raw| UserAgent::restore(&raw).ok_or_else(corrupt))
			.transpose()?,
		occurred_at: to_timestamp(row.occurred_at),
		source_event_id: row.source_event_id,
	}))
}

// ---- Outbox ----------------------------------------------------------------

pub(super) fn message_from_model(row: outbox_message::Model) -> Result<OutboxMessage, DomainError> {
	Ok(OutboxMessage {
		seq: row.seq,
		event_id: EventId::parse(&row.event_id)?,
		schema_version: u16::try_from(row.schema_version).map_err(|_| corrupt())?,
		event_type: row.event_type,
		aggregate_type: row.aggregate_type,
		aggregate_id: row.aggregate_id,
		payload: row.payload,
		occurred_at: to_timestamp(row.occurred_at),
	})
}

pub(super) fn failed_from_model(
	row: outbox_failed_event::Model,
) -> Result<FailedEvent, DomainError> {
	Ok(FailedEvent {
		event_id: EventId::parse(&row.event_id)?,
		subscriber: row.subscriber,
		schema_version: u16::try_from(row.schema_version).map_err(|_| corrupt())?,
		event_type: row.event_type,
		aggregate_type: row.aggregate_type,
		aggregate_id: row.aggregate_id,
		payload: row.payload,
		occurred_at: to_timestamp(row.occurred_at),
		reason: row.reason,
		failed_at: to_timestamp(row.failed_at),
	})
}
