//! Agregado `Account` (FR-002, FR-011, BR-003, BR-005, BR-017).
//!
//! Nace `pendiente` por autorregistro, un alta nueva la reemplaza (BR-005) y la
//! verificación del correo la pasa a `activa`. Desde ahí se desactiva, se
//! reactiva, se borra con 30 días de gracia y se cancela ese borrado (BR-014,
//! BR-024). Una `borrada` ya no es este agregado: es una [`ErasedAccount`].

use std::fmt;

use thiserror::Error;

use super::account_id::AccountId;
use super::admin_role::AdminRole;
use super::administrator::AdministratorStanding;
use super::email::Email;
use super::erased_account::ErasedAccount;
use super::password::PasswordHash;
use super::profile::Profile;
use super::token::TokenHash;
use crate::shared_kernel::Timestamp;

/// Días entre el borrado y la eliminación de los datos (BR-014).
pub const DELETION_GRACE_SECS: i64 = 30 * 86_400;

/// El borrado en curso de una cuenta `en borrado` (BR-014).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScheduledDeletion {
	/// Cuándo termina la gracia y se eliminan los datos.
	pub due_at: Timestamp,
	/// A qué estado vuelve si se cancela (FR-078).
	pub previous: AccountState,
	/// El enlace con el que la propia persona lo cancela (FR-031). Sin él, el
	/// borrado es de un administrador y solo un administrador lo cancela
	/// (BR-014).
	pub cancel_link: Option<TokenHash>,
}

/// Cambio de estado que registra un [`AccountEvent::StateChanged`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StateChange {
	/// FR-075.
	Deactivated,
	/// FR-076.
	Reactivated,
	/// FR-077.
	DeletionRequested,
	/// FR-078: a qué estado volvió.
	DeletionCanceled { back_to: AccountState },
	/// FR-034, FR-094: los datos se eliminaron.
	Deleted,
}

/// Estado de la cuenta (sección 12 de la SPEC).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AccountState {
	Pending,
	Active,
	Deactivated,
	PendingDeletion,
	Deleted,
}

impl AccountState {
	pub fn as_str(self) -> &'static str {
		match self {
			Self::Pending => "pending",
			Self::Active => "active",
			Self::Deactivated => "deactivated",
			Self::PendingDeletion => "pending_deletion",
			Self::Deleted => "deleted",
		}
	}

	/// ¿Una contraseña correcta de una cuenta en este estado se acepta?
	/// BR-003: la pendiente responde «credenciales incorrectas» (FR-037). La
	/// desactivada y la `en borrado` se aceptan y el estado viaja en la
	/// respuesta para que `authentication` decida qué mostrar (US-011). La
	/// `borrada` ya no tiene credenciales (FR-034): se trata como inexistente
	/// (decisión menor de T-03, anotada como duda de la SPEC).
	pub fn can_authenticate(self) -> bool {
		matches!(
			self,
			Self::Active | Self::Deactivated | Self::PendingDeletion
		)
	}

	/// ¿La cuenta existe para `authorization` (FR-046, FR-048)? La pendiente
	/// aún no es una cuenta usable y la borrada «no existe».
	pub fn is_visible_to_authorization(self) -> bool {
		self.can_authenticate()
	}

	/// ¿Se puede guardar una contraseña nueva en una cuenta en este estado
	/// (recuperación de contraseña, FR-039, FR-059)? Solo la `activa`: es la
	/// única a la que `authentication` envía un código de recuperación. La
	/// SPEC no dice qué pasa con la desactivada o la `en borrado` al guardar
	/// (decisión provisional que falla cerrada, anotada como duda).
	pub fn can_recover_password(self) -> bool {
		self == Self::Active
	}

	pub fn parse(raw: &str) -> Option<Self> {
		Some(match raw {
			"pending" => Self::Pending,
			"active" => Self::Active,
			"deactivated" => Self::Deactivated,
			"pending_deletion" => Self::PendingDeletion,
			"deleted" => Self::Deleted,
			_ => return None,
		})
	}
}

/// Origen del alta (BR-001): decide si una pendiente se puede reemplazar.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AccountOrigin {
	SelfRegistration,
	AdminCreated,
	Invitation,
}

impl AccountOrigin {
	pub fn as_str(self) -> &'static str {
		match self {
			Self::SelfRegistration => "self_registration",
			Self::AdminCreated => "admin_created",
			Self::Invitation => "invitation",
		}
	}

	pub fn parse(raw: &str) -> Option<Self> {
		Some(match raw {
			"self_registration" => Self::SelfRegistration,
			"admin_created" => Self::AdminCreated,
			"invitation" => Self::Invitation,
			_ => return None,
		})
	}
}

/// Aceptación de términos y política de datos (BR-015): versión e instante.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TermsAcceptance {
	version: String,
	accepted_at: Timestamp,
}

impl TermsAcceptance {
	pub fn new(version: impl Into<String>, accepted_at: Timestamp) -> Self {
		Self {
			version: version.into(),
			accepted_at,
		}
	}

	pub fn version(&self) -> &str {
		&self.version
	}

	pub fn accepted_at(&self) -> Timestamp {
		self.accepted_at
	}
}

/// Eventos de dominio de la cuenta. En T-02 solo se acumulan (`pull_events`);
/// publicarlos en el outbox es T-05. No llevan datos personales.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AccountEvent {
	Registered {
		account_id: AccountId,
		at: Timestamp,
	},
	RegistrationReplaced {
		account_id: AccountId,
		at: Timestamp,
	},
	EmailVerified {
		account_id: AccountId,
		at: Timestamp,
	},
	/// La contraseña se reemplazó por una nueva ya validada (FR-039).
	PasswordReset {
		account_id: AccountId,
		at: Timestamp,
	},
	/// La cuenta recibió el rol `admin` (FR-066).
	AdminRoleGranted {
		account_id: AccountId,
		at: Timestamp,
	},
	/// A la cuenta se le retiró el rol `admin` (FR-066).
	AdminRoleRevoked {
		account_id: AccountId,
		at: Timestamp,
	},
	/// La persona cambió datos de su perfil (FR-022).
	ProfileUpdated {
		account_id: AccountId,
		at: Timestamp,
	},
	/// El correo verificado de la cuenta es otro (FR-025).
	EmailChanged {
		account_id: AccountId,
		at: Timestamp,
	},
	/// La persona cambió su contraseña (FR-027).
	PasswordChanged {
		account_id: AccountId,
		at: Timestamp,
	},
	/// La cuenta cambió de estado (FR-073).
	StateChanged {
		account_id: AccountId,
		change: StateChange,
		at: Timestamp,
	},
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum AccountError {
	/// Solo una cuenta pendiente creada por autorregistro se reemplaza.
	#[error("la cuenta no es una pendiente de autorregistro")]
	NotReplaceable,
	/// El reemplazo debe conservar el correo de la cuenta.
	#[error("el reemplazo debe conservar el correo de la cuenta")]
	EmailMismatch,
	#[error("la cuenta no está pendiente de verificación")]
	NotPending,
	/// Solo una cuenta `activa` admite una contraseña nueva por recuperación
	/// o un cambio de rol.
	#[error("la cuenta no está activa")]
	NotActive,
	/// El estado de la cuenta no permite el cambio (FR-093).
	#[error("el estado de la cuenta no permite este cambio")]
	InvalidTransition,
}

/// Datos con los que se rehidrata una cuenta guardada.
pub struct RestoredAccount {
	pub id: AccountId,
	pub state: AccountState,
	pub origin: AccountOrigin,
	pub email_verified: bool,
	pub admin_role: AdminRole,
	pub profile: Profile,
	pub password_hash: PasswordHash,
	pub terms: TermsAcceptance,
	/// El último cambio o restablecimiento; `None` si no hubo.
	pub password_changed_at: Option<Timestamp>,
	/// Solo en una cuenta `en borrado`.
	pub deletion: Option<ScheduledDeletion>,
	pub created_at: Timestamp,
	pub updated_at: Timestamp,
}

#[derive(Clone)]
pub struct Account {
	id: AccountId,
	state: AccountState,
	origin: AccountOrigin,
	email_verified: bool,
	admin_role: AdminRole,
	profile: Profile,
	password_hash: PasswordHash,
	password_changed_at: Option<Timestamp>,
	terms: TermsAcceptance,
	deletion: Option<ScheduledDeletion>,
	created_at: Timestamp,
	updated_at: Timestamp,
	events: Vec<AccountEvent>,
}

impl Account {
	/// Alta por autorregistro: nace `pendiente` con el correo sin verificar
	/// (FR-002, BR-003). Exige datos ya validados (`Profile`).
	pub fn register(
		id: AccountId,
		profile: Profile,
		password_hash: PasswordHash,
		terms: TermsAcceptance,
		now: Timestamp,
	) -> Self {
		Self {
			events: vec![AccountEvent::Registered {
				account_id: id.clone(),
				at: now,
			}],
			id,
			state: AccountState::Pending,
			origin: AccountOrigin::SelfRegistration,
			email_verified: false,
			admin_role: AdminRole::NotGranted,
			profile,
			password_hash,
			password_changed_at: None,
			terms,
			deletion: None,
			created_at: now,
			updated_at: now,
		}
	}

	/// Rehidrata una cuenta guardada sin volver a aplicar políticas vigentes.
	pub fn restore(restored: RestoredAccount) -> Self {
		Self {
			id: restored.id,
			state: restored.state,
			origin: restored.origin,
			email_verified: restored.email_verified,
			admin_role: restored.admin_role,
			profile: restored.profile,
			password_hash: restored.password_hash,
			password_changed_at: restored.password_changed_at,
			terms: restored.terms,
			deletion: restored.deletion,
			created_at: restored.created_at,
			updated_at: restored.updated_at,
			events: Vec::new(),
		}
	}

	/// ¿Un alta nueva con su correo la reemplaza (BR-005)? Solo la pendiente
	/// creada por autorregistro; la del administrador es una cuenta existente
	/// (BR-006).
	pub fn is_replaceable_pending(&self) -> bool {
		self.state == AccountState::Pending && self.origin == AccountOrigin::SelfRegistration
	}

	/// Reemplaza datos, contraseña, alias y aceptación por los del alta
	/// nueva (FR-011). Conserva el `sub` y la fecha de creación.
	pub fn replace_registration(
		&mut self,
		profile: Profile,
		password_hash: PasswordHash,
		terms: TermsAcceptance,
		now: Timestamp,
	) -> Result<(), AccountError> {
		if !self.is_replaceable_pending() {
			return Err(AccountError::NotReplaceable);
		}
		if profile.email() != self.profile.email() {
			return Err(AccountError::EmailMismatch);
		}
		self.profile = profile;
		self.password_hash = password_hash;
		self.terms = terms;
		self.updated_at = now;
		self.events.push(AccountEvent::RegistrationReplaced {
			account_id: self.id.clone(),
			at: now,
		});
		Ok(())
	}

	/// Verificación del correo: `pendiente` pasa a `activa` con
	/// `email_verified` verdadero (FR-004).
	pub fn verify_email(&mut self, now: Timestamp) -> Result<(), AccountError> {
		if self.state != AccountState::Pending {
			return Err(AccountError::NotPending);
		}
		self.state = AccountState::Active;
		self.email_verified = true;
		self.updated_at = now;
		self.events.push(AccountEvent::EmailVerified {
			account_id: self.id.clone(),
			at: now,
		});
		Ok(())
	}

	/// Cambia el hash guardado por otro de la **misma** contraseña calculado
	/// con parámetros vigentes (rehash transparente, BR-026). No es un
	/// cambio de perfil: no toca `updated_at` (claim `updated_at`) ni emite
	/// evento; el cambio de contraseña del usuario es otra operación
	/// (US-008).
	pub fn rehash_password(&mut self, upgraded: PasswordHash) {
		self.password_hash = upgraded;
	}

	/// Reemplaza la contraseña por una nueva **ya validada** (política y
	/// filtradas) y hasheada (FR-039, BR-013). Solo una cuenta que
	/// [`AccountState::can_recover_password`]. No toca `updated_at` (claim
	/// del perfil, como el rehash) y registra [`AccountEvent::PasswordReset`].
	pub fn reset_password(
		&mut self,
		new_hash: PasswordHash,
		now: Timestamp,
	) -> Result<(), AccountError> {
		if !self.state.can_recover_password() {
			return Err(AccountError::NotActive);
		}
		self.password_hash = new_hash;
		self.password_changed_at = Some(now);
		self.events.push(AccountEvent::PasswordReset {
			account_id: self.id.clone(),
			at: now,
		});
		Ok(())
	}

	/// Otorga el rol `admin` (FR-066). Solo a una cuenta `activa` (FR-103).
	/// Si ya lo tiene no cambia nada ni registra evento. Como el rol no es
	/// un claim, no toca `updated_at`.
	pub fn grant_admin_role(&mut self, now: Timestamp) -> Result<(), AccountError> {
		self.change_admin_role(AdminRole::Granted, now)
	}

	/// Retira el rol `admin` (FR-066). Una cuenta que no está `activa` lo
	/// conserva (FR-104). Que quede otro administrador lo comprueba la
	/// aplicación: es una regla entre cuentas (FR-067).
	pub fn revoke_admin_role(&mut self, now: Timestamp) -> Result<(), AccountError> {
		self.change_admin_role(AdminRole::NotGranted, now)
	}

	fn change_admin_role(&mut self, role: AdminRole, now: Timestamp) -> Result<(), AccountError> {
		if self.state != AccountState::Active {
			return Err(AccountError::NotActive);
		}
		if self.admin_role == role {
			return Ok(());
		}
		self.admin_role = role;
		let (account_id, at) = (self.id.clone(), now);
		self.events.push(match role {
			AdminRole::Granted => AccountEvent::AdminRoleGranted { account_id, at },
			AdminRole::NotGranted => AccountEvent::AdminRoleRevoked { account_id, at },
		});
		Ok(())
	}

	/// `activa` → `desactivada` (FR-075). Como los demás cambios de estado,
	/// no toca `updated_at` (claim del perfil) ni el rol (FR-104).
	pub fn deactivate(&mut self, now: Timestamp) -> Result<(), AccountError> {
		if self.state != AccountState::Active {
			return Err(AccountError::InvalidTransition);
		}
		self.move_to(AccountState::Deactivated, StateChange::Deactivated, now);
		Ok(())
	}

	/// `desactivada` → `activa` (FR-076).
	pub fn reactivate(&mut self, now: Timestamp) -> Result<(), AccountError> {
		if self.state != AccountState::Deactivated {
			return Err(AccountError::InvalidTransition);
		}
		self.move_to(AccountState::Active, StateChange::Reactivated, now);
		Ok(())
	}

	/// Cambia el perfil de una cuenta `activa` (FR-022). El correo no se
	/// cambia aquí: necesita verificarse (BR-012). Sin cambios no hay evento.
	pub fn update_profile(&mut self, profile: Profile, now: Timestamp) -> Result<(), AccountError> {
		if self.state != AccountState::Active {
			return Err(AccountError::NotActive);
		}
		if profile.email() != self.profile.email() {
			return Err(AccountError::EmailMismatch);
		}
		if profile == self.profile {
			return Ok(());
		}
		self.profile = profile;
		self.updated_at = now;
		self.events.push(AccountEvent::ProfileUpdated {
			account_id: self.id.clone(),
			at: now,
		});
		Ok(())
	}

	/// Aplica un correo nuevo **ya verificado** (FR-025, BR-012).
	pub fn change_email(&mut self, email: Email, now: Timestamp) -> Result<(), AccountError> {
		if self.state != AccountState::Active {
			return Err(AccountError::NotActive);
		}
		self.profile = self.profile.with_email(email);
		self.email_verified = true;
		self.updated_at = now;
		self.events.push(AccountEvent::EmailChanged {
			account_id: self.id.clone(),
			at: now,
		});
		Ok(())
	}

	/// La persona cambia su contraseña por otra ya validada y hasheada
	/// (FR-027). Cierra sus sesiones quien reacciona al evento (FR-028).
	pub fn change_password(
		&mut self,
		hash: PasswordHash,
		now: Timestamp,
	) -> Result<(), AccountError> {
		if self.state != AccountState::Active {
			return Err(AccountError::NotActive);
		}
		self.password_hash = hash;
		self.password_changed_at = Some(now);
		self.events.push(AccountEvent::PasswordChanged {
			account_id: self.id.clone(),
			at: now,
		});
		Ok(())
	}

	/// `activa` o `desactivada` → `en borrado`, con la gracia (FR-077). Con
	/// `cancel_link` lo pidió la propia persona (FR-030, FR-031).
	pub fn request_deletion(
		&mut self,
		cancel_link: Option<TokenHash>,
		now: Timestamp,
	) -> Result<(), AccountError> {
		if !matches!(self.state, AccountState::Active | AccountState::Deactivated) {
			return Err(AccountError::InvalidTransition);
		}
		self.deletion = Some(ScheduledDeletion {
			due_at: now.plus_secs(DELETION_GRACE_SECS),
			previous: self.state,
			cancel_link,
		});
		self.move_to(
			AccountState::PendingDeletion,
			StateChange::DeletionRequested,
			now,
		);
		Ok(())
	}

	/// Cancela un borrado en gracia: vuelve al estado anterior (FR-078). Con
	/// la gracia terminada ya no se puede, aunque los datos sigan ahí.
	pub fn cancel_deletion(&mut self, now: Timestamp) -> Result<(), AccountError> {
		let back_to = self
			.deletion
			.as_ref()
			.filter(|scheduled| now.is_before(scheduled.due_at))
			.map(|scheduled| scheduled.previous)
			.ok_or(AccountError::InvalidTransition)?;
		self.deletion = None;
		self.move_to(back_to, StateChange::DeletionCanceled { back_to }, now);
		Ok(())
	}

	/// Lo único que queda al eliminar los datos (FR-034), con su evento. Solo
	/// de una `pendiente` (FR-094) o de una cuya gracia terminó.
	pub fn erase(&self, now: Timestamp) -> Result<(ErasedAccount, AccountEvent), AccountError> {
		let grace_over = self
			.deletion
			.as_ref()
			.is_some_and(|scheduled| !now.is_before(scheduled.due_at));
		if self.state != AccountState::Pending && !grace_over {
			return Err(AccountError::InvalidTransition);
		}
		let event = AccountEvent::StateChanged {
			account_id: self.id.clone(),
			change: StateChange::Deleted,
			at: now,
		};
		Ok((
			ErasedAccount::new(self.id.clone(), self.terms.clone(), now),
			event,
		))
	}

	fn move_to(&mut self, state: AccountState, change: StateChange, now: Timestamp) {
		self.state = state;
		self.events.push(AccountEvent::StateChanged {
			account_id: self.id.clone(),
			change,
			at: now,
		});
	}

	/// El borrado en curso, si lo hay.
	pub fn deletion(&self) -> Option<&ScheduledDeletion> {
		self.deletion.as_ref()
	}

	/// Rol `admin` y estado, tal como los necesita la comprobación de
	/// administrador (FR-062).
	pub fn administrator_standing(&self) -> AdministratorStanding {
		AdministratorStanding {
			state: self.state,
			role: self.admin_role,
		}
	}

	/// Extrae los eventos acumulados (la capa de aplicación los publica).
	pub fn pull_events(&mut self) -> Vec<AccountEvent> {
		std::mem::take(&mut self.events)
	}

	pub fn id(&self) -> &AccountId {
		&self.id
	}

	pub fn state(&self) -> AccountState {
		self.state
	}

	pub fn origin(&self) -> AccountOrigin {
		self.origin
	}

	pub fn email_verified(&self) -> bool {
		self.email_verified
	}

	pub fn admin_role(&self) -> AdminRole {
		self.admin_role
	}

	pub fn email(&self) -> &Email {
		self.profile.email()
	}

	pub fn profile(&self) -> &Profile {
		&self.profile
	}

	pub fn password_changed_at(&self) -> Option<Timestamp> {
		self.password_changed_at
	}

	pub fn password_hash(&self) -> &PasswordHash {
		&self.password_hash
	}

	pub fn terms(&self) -> &TermsAcceptance {
		&self.terms
	}

	pub fn created_at(&self) -> Timestamp {
		self.created_at
	}

	pub fn updated_at(&self) -> Timestamp {
		self.updated_at
	}
}

impl fmt::Debug for Account {
	fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
		f.debug_struct("Account")
			.field("id", &self.id)
			.field("state", &self.state)
			.field("origin", &self.origin)
			.finish_non_exhaustive()
	}
}

#[cfg(test)]
mod tests {
	use super::*;
	use crate::identity_and_accounts::domain::{CalendarDate, RawProfile};

	fn at(secs: i64) -> Timestamp {
		Timestamp::from_epoch_secs(secs)
	}

	fn profile(alias: Option<&str>) -> Profile {
		Profile::validate(
			&RawProfile {
				email: "ana@yimall.co".into(),
				given_name: "Ana".into(),
				family_name: "Gómez".into(),
				birth_date: "1990-01-01".into(),
				alias: alias.map(str::to_owned),
				phone: None,
			},
			CalendarDate::parse("2026-12-10").unwrap(),
		)
		.unwrap()
	}

	fn hash(tag: &str) -> PasswordHash {
		PasswordHash::restore(&format!("$argon2id$v=19$m=19456,t=2,p=1$c2FsdA${tag}")).unwrap()
	}

	fn terms(version: &str) -> TermsAcceptance {
		TermsAcceptance::new(version, at(0))
	}

	fn pending() -> Account {
		Account::register(
			AccountId::generate().unwrap(),
			profile(Some("intruso")),
			hash("a"),
			terms("2026-12"),
			at(10),
		)
	}

	// US-001 @FR-002 @BR-003 @BR-017
	#[test]
	fn a_new_registration_is_a_pending_self_registered_account_with_a_v4_sub() {
		let account = pending();
		assert_eq!(account.state(), AccountState::Pending);
		assert_eq!(account.origin(), AccountOrigin::SelfRegistration);
		assert!(!account.email_verified());
		assert_eq!(account.id().as_str().as_bytes()[14], b'4');
		assert!(account.is_replaceable_pending());
	}

	#[test]
	fn registering_records_a_registered_event_once() {
		let mut account = pending();
		let events = account.pull_events();
		assert!(matches!(
			events.as_slice(),
			[AccountEvent::Registered { .. }]
		));
		assert!(account.pull_events().is_empty());
	}

	// US-003 @FR-011: datos, contraseña, alias y aceptación nuevos
	#[test]
	fn replacing_swaps_data_password_alias_and_terms() {
		let mut account = pending();
		let id = account.id().clone();
		account.pull_events();
		account
			.replace_registration(
				profile(Some("ana.gomez")),
				hash("b"),
				terms("2027-01"),
				at(20),
			)
			.unwrap();
		assert_eq!(account.profile().alias().unwrap().as_str(), "ana.gomez");
		assert_eq!(account.password_hash(), &hash("b"));
		assert_eq!(account.terms().version(), "2027-01");
		assert_eq!(account.id(), &id);
		assert_eq!(account.created_at(), at(10));
		assert_eq!(account.updated_at(), at(20));
		assert!(matches!(
			account.pull_events().as_slice(),
			[AccountEvent::RegistrationReplaced { .. }]
		));
	}

	// BR-005/BR-006: la del administrador o una activa no se reemplazan
	#[test]
	fn only_a_pending_self_registered_account_is_replaceable() {
		for (state, origin) in [
			(AccountState::Pending, AccountOrigin::AdminCreated),
			(AccountState::Pending, AccountOrigin::Invitation),
			(AccountState::Active, AccountOrigin::SelfRegistration),
			(AccountState::Deactivated, AccountOrigin::SelfRegistration),
			(
				AccountState::PendingDeletion,
				AccountOrigin::SelfRegistration,
			),
			(AccountState::Deleted, AccountOrigin::SelfRegistration),
		] {
			let mut account = Account::restore(RestoredAccount {
				id: AccountId::generate().unwrap(),
				state,
				origin,
				email_verified: false,
				admin_role: AdminRole::NotGranted,
				profile: profile(None),
				password_hash: hash("a"),
				terms: terms("2026-12"),
				deletion: None,
				created_at: at(0),
				updated_at: at(0),
				password_changed_at: None,
			});
			assert!(!account.is_replaceable_pending(), "{state:?} {origin:?}");
			assert_eq!(
				account.replace_registration(profile(None), hash("b"), terms("x"), at(5)),
				Err(AccountError::NotReplaceable)
			);
		}
	}

	#[test]
	fn a_replacement_with_another_email_is_refused() {
		let mut account = pending();
		let other = Profile::validate(
			&RawProfile {
				email: "otra@yimall.co".into(),
				given_name: "Ana".into(),
				family_name: "Gómez".into(),
				birth_date: "1990-01-01".into(),
				alias: None,
				phone: None,
			},
			CalendarDate::parse("2026-12-10").unwrap(),
		)
		.unwrap();
		assert_eq!(
			account.replace_registration(other, hash("b"), terms("x"), at(5)),
			Err(AccountError::EmailMismatch)
		);
	}

	// US-002 @FR-004
	#[test]
	fn verifying_the_email_activates_the_account_once() {
		let mut account = pending();
		account.pull_events();
		account.verify_email(at(30)).unwrap();
		assert_eq!(account.state(), AccountState::Active);
		assert!(account.email_verified());
		assert!(matches!(
			account.pull_events().as_slice(),
			[AccountEvent::EmailVerified { .. }]
		));
		assert_eq!(account.verify_email(at(31)), Err(AccountError::NotPending));
	}

	#[test]
	fn states_and_origins_round_trip_through_their_codes() {
		for state in [
			AccountState::Pending,
			AccountState::Active,
			AccountState::Deactivated,
			AccountState::PendingDeletion,
			AccountState::Deleted,
		] {
			assert_eq!(AccountState::parse(state.as_str()), Some(state));
		}
		for origin in [
			AccountOrigin::SelfRegistration,
			AccountOrigin::AdminCreated,
			AccountOrigin::Invitation,
		] {
			assert_eq!(AccountOrigin::parse(origin.as_str()), Some(origin));
		}
		assert_eq!(AccountState::parse("otro"), None);
		assert_eq!(AccountOrigin::parse("otro"), None);
	}

	// US-011 @FR-036 @FR-037 @BR-003
	#[test]
	fn only_active_deactivated_and_pending_deletion_accounts_can_authenticate() {
		assert!(AccountState::Active.can_authenticate());
		assert!(AccountState::Deactivated.can_authenticate());
		assert!(AccountState::PendingDeletion.can_authenticate());
		assert!(!AccountState::Pending.can_authenticate());
		assert!(!AccountState::Deleted.can_authenticate());
	}

	// US-013 @FR-048
	#[test]
	fn pending_and_deleted_accounts_are_invisible_to_authorization() {
		assert!(AccountState::Active.is_visible_to_authorization());
		assert!(AccountState::Deactivated.is_visible_to_authorization());
		assert!(AccountState::PendingDeletion.is_visible_to_authorization());
		assert!(!AccountState::Pending.is_visible_to_authorization());
		assert!(!AccountState::Deleted.is_visible_to_authorization());
	}

	#[test]
	fn rehashing_swaps_only_the_hash() {
		let mut account = pending();
		account.pull_events();
		account.rehash_password(hash("nuevo"));
		assert_eq!(account.password_hash(), &hash("nuevo"));
		assert_eq!(account.updated_at(), at(10));
		assert!(account.pull_events().is_empty());
	}

	// US-011 @FR-039 @FR-059: solo una cuenta activa admite una contraseña
	// nueva por recuperación
	#[test]
	fn only_an_active_account_can_recover_its_password() {
		assert!(AccountState::Active.can_recover_password());
		for state in [
			AccountState::Pending,
			AccountState::Deactivated,
			AccountState::PendingDeletion,
			AccountState::Deleted,
		] {
			assert!(!state.can_recover_password(), "{state:?}");
		}
	}

	#[test]
	fn resetting_the_password_swaps_the_hash_and_records_the_event() {
		let mut account = pending();
		account.verify_email(at(30)).unwrap();
		account.pull_events();
		account.reset_password(hash("nuevo"), at(40)).unwrap();
		assert_eq!(account.password_hash(), &hash("nuevo"));
		assert_eq!(account.state(), AccountState::Active);
		// el claim `updated_at` es del perfil
		assert_eq!(account.updated_at(), at(30));
		assert_eq!(
			account.pull_events(),
			vec![AccountEvent::PasswordReset {
				account_id: account.id().clone(),
				at: at(40),
			}]
		);
	}

	#[test]
	fn a_non_active_account_refuses_a_password_reset_and_keeps_its_hash() {
		for state in [
			AccountState::Pending,
			AccountState::Deactivated,
			AccountState::PendingDeletion,
			AccountState::Deleted,
		] {
			let mut account = Account::restore(RestoredAccount {
				id: AccountId::generate().unwrap(),
				state,
				origin: AccountOrigin::SelfRegistration,
				email_verified: false,
				admin_role: AdminRole::NotGranted,
				profile: profile(None),
				password_hash: hash("a"),
				terms: terms("2026-12"),
				deletion: None,
				created_at: at(0),
				updated_at: at(0),
				password_changed_at: None,
			});
			assert_eq!(
				account.reset_password(hash("b"), at(5)),
				Err(AccountError::NotActive),
				"{state:?}"
			);
			assert_eq!(account.password_hash(), &hash("a"));
			assert!(account.pull_events().is_empty());
		}
	}

	#[test]
	fn a_new_account_has_no_admin_role() {
		assert_eq!(pending().admin_role(), AdminRole::NotGranted);
	}

	#[test]
	fn debug_never_shows_personal_data_or_the_hash() {
		let rendered = format!("{:?}", pending());
		assert!(!rendered.contains("ana@yimall.co"));
		assert!(!rendered.contains("argon2id"));
	}
}
