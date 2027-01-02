//! US-013 (FR-046 a FR-048, BR-016, BR-019) y US-017 (FR-062, FR-095,
//! FR-104, BR-021): las consultas de lectura por `sub` que usan
//! `authorization` y los contextos con API de administración. Se ejecutan
//! **siempre** contra memoria y, con `TEST_DATABASE_URL`, contra PostgreSQL.

#[allow(dead_code)]
#[path = "identity_storage_contract/backends.rs"]
mod backends;
#[path = "identity_storage_contract/harness.rs"]
mod harness;

use std::time::Duration;

use backends::{MemoryBackend, PgBackend};
use harness::{Harness, PASSWORD, T0};
use identity_provider::identity_and_accounts::domain::{
	Account, AccountId, AccountOrigin, AccountState, AdminRole, AdministratorCheck, Alias,
	AuthenticationLevel, BirthDate, Email, PasswordHash, PersonName, Phone, Profile,
	RestoredAccount, TermsAcceptance,
};
use identity_provider::shared_kernel::Timestamp;

const ANA: &str = "ana@yimall.co";
const PHONE: &str = "+573001234567";

/// Cuenta con teléfono y alias opcional (lo que `account_with` no crea).
fn full_account(state: AccountState, alias: Option<&str>) -> Account {
	Account::restore(RestoredAccount {
		id: AccountId::generate().unwrap(),
		state,
		origin: AccountOrigin::SelfRegistration,
		email_verified: state != AccountState::Pending,
		admin_role: AdminRole::NotGranted,
		profile: Profile::restore(
			Email::parse(ANA).unwrap(),
			PersonName::parse("Ana").unwrap(),
			PersonName::parse("Gómez").unwrap(),
			BirthDate::parse("1990-02-03").unwrap(),
			alias.map(|a| Alias::parse(a).unwrap()),
			Some(Phone::parse(PHONE).unwrap()),
		),
		password_hash: PasswordHash::restore("$argon2id$v=19$m=19456,t=2,p=1$c2FsdA$aGFzaGRlYW5h")
			.unwrap(),
		terms: TermsAcceptance::new("2026-12", Timestamp::from_epoch_secs(T0)),
		deletion: None,
		created_at: Timestamp::from_epoch_secs(T0),
		updated_at: Timestamp::from_epoch_secs(T0 + 77),
		password_changed_at: None,
	})
}

mod flows {
	use super::*;

	// US-013 @FR-046 @BR-019: estado y claims de una cuenta activa
	pub async fn an_active_account_returns_its_state_and_claims(h: Harness) {
		let account = full_account(AccountState::Active, None);
		h.save(&account).await;
		let view = h
			.adapters
			.query_account()
			.execute(account.id())
			.await
			.unwrap()
			.expect("cuenta activa");
		assert_eq!(view.state, AccountState::Active);
		let claims = view.claims;
		assert_eq!(&claims.sub, account.id());
		assert_eq!(claims.email.as_str(), ANA);
		assert!(claims.email_verified);
		assert_eq!(claims.given_name.as_str(), "Ana");
		assert_eq!(claims.family_name.as_str(), "Gómez");
		assert_eq!(claims.name(), "Ana Gómez");
		assert_eq!(claims.birthdate.date().to_iso(), "1990-02-03");
		assert_eq!(claims.updated_at, Timestamp::from_epoch_secs(T0 + 77));
		// sin alias, no hay `preferred_username`
		assert!(claims.preferred_username.is_none());
	}

	// US-013 @FR-046: con alias, `preferred_username`
	pub async fn the_alias_is_returned_as_preferred_username(h: Harness) {
		let account = full_account(AccountState::Active, Some("Ana.Gomez"));
		h.save(&account).await;
		let view = h
			.adapters
			.query_account()
			.execute(account.id())
			.await
			.unwrap()
			.unwrap();
		assert_eq!(
			view.claims.preferred_username.unwrap().as_str(),
			"Ana.Gomez"
		);
	}

	// US-013 @FR-047 @BR-016 y NFR-008: nada sensible en la respuesta
	pub async fn the_phone_the_hash_and_the_role_are_never_delivered(h: Harness) {
		let account = full_account(AccountState::Active, None);
		h.save(&account).await;
		let view = h
			.adapters
			.query_account()
			.execute(account.id())
			.await
			.unwrap()
			.unwrap();
		let rendered = format!("{view:?}");
		for secret in [PHONE, "argon2id", "aGFzaGRlYW5h", "admin", "phone"] {
			assert!(!rendered.contains(secret), "{secret}");
		}
	}

	// US-013 @FR-046: desactivada y en borrado devuelven su estado
	pub async fn deactivated_and_pending_deletion_accounts_return_their_state(h: Harness) {
		for state in [AccountState::Deactivated, AccountState::PendingDeletion] {
			let account = h
				.seed_credentials(
					&format!("{}@yimall.co", state.as_str().replace('_', "-")),
					PASSWORD,
					state,
					AdminRole::NotGranted,
				)
				.await;
			let view = h
				.adapters
				.query_account()
				.execute(account.id())
				.await
				.unwrap()
				.expect("existe");
			assert_eq!(view.state, state);
			assert_eq!(&view.claims.sub, account.id());
		}
	}

	// US-013 @FR-048: sin cuenta activa, sin claims
	pub async fn an_unknown_deleted_or_pending_account_has_no_claims(h: Harness) {
		let deleted = h
			.seed_credentials(
				"borrada@yimall.co",
				PASSWORD,
				AccountState::Deleted,
				AdminRole::NotGranted,
			)
			.await;
		let pending = h
			.seed_credentials(
				"pendiente@yimall.co",
				PASSWORD,
				AccountState::Pending,
				AdminRole::NotGranted,
			)
			.await;
		let query = h.adapters.query_account();
		for sub in [deleted.id(), pending.id(), &AccountId::generate().unwrap()] {
			assert!(query.execute(sub).await.unwrap().is_none());
		}
	}

	// ADR-002 CQRS-lite: la lectura no espera a una escritura en curso y
	// solo ve lo confirmado
	pub async fn a_query_neither_waits_for_writers_nor_sees_uncommitted_data(h: Harness) {
		let account = full_account(AccountState::Active, None);
		let mut tx = h.unit_of_work.begin().await.unwrap();
		tx.accounts().save(&account).await.unwrap();
		let query = h.adapters.query_account();
		let during = tokio::time::timeout(Duration::from_secs(2), query.execute(account.id()))
			.await
			.expect("no debe esperar a la transacción abierta")
			.unwrap();
		assert!(during.is_none(), "lo no confirmado no se ve");
		tx.commit().await.unwrap();
		assert!(query.execute(account.id()).await.unwrap().is_some());
	}

	// US-017 @FR-062 @FR-095 @FR-104 @BR-021
	pub async fn the_administrator_check_follows_state_role_and_authentication_level(h: Harness) {
		use AdminRole::{Granted, NotGranted};
		use AuthenticationLevel::{MultiFactor, Password};
		let check = h.adapters.check_administrator();
		let cases = [
			// (estado, rol, mfa, solo contraseña)
			(
				AccountState::Active,
				Granted,
				AdministratorCheck::Administrator,
				AdministratorCheck::MfaRequired,
			),
			(
				AccountState::Active,
				NotGranted,
				AdministratorCheck::NotAdministrator,
				AdministratorCheck::NotAdministrator,
			),
			(
				AccountState::Deactivated,
				Granted,
				AdministratorCheck::NotAdministrator,
				AdministratorCheck::NotAdministrator,
			),
			(
				AccountState::PendingDeletion,
				Granted,
				AdministratorCheck::NotAdministrator,
				AdministratorCheck::NotAdministrator,
			),
			(
				AccountState::Deleted,
				Granted,
				AdministratorCheck::NotAdministrator,
				AdministratorCheck::NotAdministrator,
			),
		];
		for (index, (state, role, with_mfa, with_password)) in cases.into_iter().enumerate() {
			// el estado `pending` con rol no puede guardarse (FR-103)
			let account = h
				.seed_credentials(&format!("admin{index}@yimall.co"), PASSWORD, state, role)
				.await;
			assert_eq!(
				check.execute(account.id(), MultiFactor).await.unwrap(),
				with_mfa,
				"{state:?} {role:?} mfa"
			);
			assert_eq!(
				check.execute(account.id(), Password).await.unwrap(),
				with_password,
				"{state:?} {role:?} pwd"
			);
		}
		// sub desconocido
		assert_eq!(
			check
				.execute(&AccountId::generate().unwrap(), MultiFactor)
				.await
				.unwrap(),
			AdministratorCheck::NotAdministrator
		);
	}

	// US-017 @FR-062: retirar el rol surte efecto en la siguiente consulta
	pub async fn removing_the_role_takes_effect_on_the_next_check(h: Harness) {
		let account = h
			.seed_credentials(
				"admin@yimall.co",
				PASSWORD,
				AccountState::Active,
				AdminRole::Granted,
			)
			.await;
		let check = h.adapters.check_administrator();
		assert_eq!(
			check
				.execute(account.id(), AuthenticationLevel::MultiFactor)
				.await
				.unwrap(),
			AdministratorCheck::Administrator
		);
		let revoked = Account::restore(RestoredAccount {
			id: account.id().clone(),
			state: account.state(),
			origin: account.origin(),
			email_verified: true,
			admin_role: AdminRole::NotGranted,
			profile: account.profile().clone(),
			password_hash: account.password_hash().clone(),
			terms: account.terms().clone(),
			deletion: None,
			created_at: account.created_at(),
			updated_at: account.updated_at(),
			password_changed_at: None,
		});
		h.save(&revoked).await;
		assert_eq!(
			check
				.execute(account.id(), AuthenticationLevel::MultiFactor)
				.await
				.unwrap(),
			AdministratorCheck::NotAdministrator
		);
	}

	// Un `IdentityAdapters` sin consultas falla de forma explícita, no
	// contesta «no existe»
	pub async fn adapters_without_queries_report_unavailable(h: Harness) {
		let bare = identity_provider::identity_and_accounts::infrastructure::IdentityAdapters::with_unit_of_work(
			h.unit_of_work.clone(),
		);
		let sub = AccountId::generate().unwrap();
		assert!(bare.query_account().execute(&sub).await.is_err());
		assert!(
			bare.check_administrator()
				.execute(&sub, AuthenticationLevel::MultiFactor)
				.await
				.is_err()
		);
	}
}

macro_rules! flow_tests {
	($($name:ident),+ $(,)?) => {
		mod memory {
			use super::*;
			$(
				#[tokio::test(flavor = "multi_thread")]
				async fn $name() {
					let backend = MemoryBackend::new();
					flows::$name(Harness::with_queries(backend.uow(), backend.queries())).await;
				}
			)+
		}

		mod postgres {
			use super::*;
			$(
				#[tokio::test(flavor = "multi_thread")]
				async fn $name() {
					let Some(backend) = PgBackend::connect_or_skip(stringify!($name)).await else {
						return;
					};
					flows::$name(Harness::with_queries(backend.uow(), backend.queries())).await;
				}
			)+
		}
	};
}

flow_tests!(
	an_active_account_returns_its_state_and_claims,
	the_alias_is_returned_as_preferred_username,
	the_phone_the_hash_and_the_role_are_never_delivered,
	deactivated_and_pending_deletion_accounts_return_their_state,
	an_unknown_deleted_or_pending_account_has_no_claims,
	a_query_neither_waits_for_writers_nor_sees_uncommitted_data,
	the_administrator_check_follows_state_role_and_authentication_level,
	removing_the_role_takes_effect_on_the_next_check,
	adapters_without_queries_report_unavailable,
);
