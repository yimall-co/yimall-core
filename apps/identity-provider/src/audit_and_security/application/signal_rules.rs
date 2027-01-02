//! Clasificación de los eventos de entrada que generan señales (BR-016,
//! BR-022, BR-023).
//!
//! Igual que [`DetectionRules`](super::DetectionRules): cada tipo va atado a
//! su contexto de origen; [`SignalRules::documented`] usa los literales que
//! publican `identity-and-accounts` y `authorization`. Un tipo con el mismo nombre en otro contexto no
//! cuenta; en particular los eventos de `authentication` jamás generan
//! `credential-change` (FR-077).

use crate::audit_and_security::domain::{
	CentralEvent, ChangeType, CredentialType, EventType, InvalidValue, OriginContext,
};

/// Qué significa un evento de entrada para las señales.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SignalSource {
	/// Revocación de `authorization` con causa cierre de sesión, expiración
	/// de la sesión, administrador, revocación de concesión, reuso de código
	/// o reuso de refresh token (FR-052).
	SessionRevocation,
	/// Revocación de `authorization` con causa «cambio de contraseña»: no
	/// genera señal propia, sus `client_id` se suman a `credential-change`
	/// (FR-053).
	PasswordChangeRevocation,
	/// Revocación de `authorization` con causa «baja de la cuenta»
	/// (FR-054, FR-055, FR-080).
	AccountRemoval,
	/// Cambio de contraseña o de factor de `identity-and-accounts`
	/// (FR-053, FR-078).
	CredentialChange(CredentialType, ChangeType),
	/// Reactivación de la cuenta o cancelación de su borrado, de
	/// `identity-and-accounts` (FR-056, FR-081).
	AccountReactivation,
	/// Eliminación de los datos de la cuenta, de `identity-and-accounts`
	/// (FR-087).
	AccountErasure,
}

/// Tipos de evento por significado, cada lista atada a su origen.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SignalRules {
	session_revocation: Vec<EventType>,
	password_change_revocation: Vec<EventType>,
	account_removal: Vec<EventType>,
	credential_changes: Vec<(EventType, CredentialType, ChangeType)>,
	account_reactivation: Vec<EventType>,
	account_erasure: Vec<EventType>,
}

fn documented_types(names: &[&str]) -> Vec<EventType> {
	names
		.iter()
		.filter_map(|name| EventType::parse(name).ok())
		.collect()
}

fn parse_all<'a>(names: impl IntoIterator<Item = &'a str>) -> Result<Vec<EventType>, InvalidValue> {
	names.into_iter().map(EventType::parse).collect()
}

impl SignalRules {
	/// Sin ningún tipo: no se genera ninguna señal por eventos de entrada
	/// (el valor por omisión mientras ningún contexto publique).
	pub fn none() -> Self {
		Self::default()
	}

	/// Reglas con los literales documentados de `identity-and-accounts`
	/// (decisión 13): el alta de factores y la regeneración de códigos de
	/// respaldo son cambios de credencial (FR-078). `CredentialType` no
	/// distingue el factor por correo ni los códigos de respaldo: se
	/// aproximan a `Totp` (duda abierta).
	pub fn documented() -> Self {
		let mut rules = Self::none();
		// `authorization`, one type per cause (FR-052 to FR-055, FR-080).
		// Client request, client suspension and password recovery raise no
		// signal of their own (BR-016).
		rules.session_revocation = documented_types(&[
			"tokens_revoked_logout",
			"tokens_revoked_session_expiration",
			"tokens_revoked_administrator",
			"tokens_revoked_grant_revocation",
			"tokens_revoked_code_reuse",
			"tokens_revoked_refresh_token_reuse",
		]);
		rules.password_change_revocation = documented_types(&["tokens_revoked_password_change"]);
		rules.account_removal = documented_types(&["tokens_revoked_account_deactivation"]);
		// FR-056, FR-081: vuelve a estar activa, o deja de estar en borrado.
		rules.account_reactivation =
			documented_types(&["account_reactivated", "account_deletion_canceled"]);
		rules.account_erasure = documented_types(&["account_deleted"]);
		rules
			.with_credential_changes([
				(
					"second_factor_enrolled",
					CredentialType::Totp,
					ChangeType::Create,
				),
				(
					"second_factor_confirmed",
					CredentialType::Totp,
					ChangeType::Create,
				),
				(
					"backup_codes_generated",
					CredentialType::Totp,
					ChangeType::Update,
				),
				// Recuperación de contraseña (FR-078, BR-022): cambio de
				// contraseña, solo desde `identity-and-accounts`.
				(
					"password_reset",
					CredentialType::Password,
					ChangeType::Update,
				),
				// La persona la cambió desde «Mi cuenta» (FR-027 de
				// `identity-and-accounts`; FR-053).
				(
					"password_changed",
					CredentialType::Password,
					ChangeType::Update,
				),
			])
			.unwrap_or_default()
	}

	/// Tipos de `authorization` con causa de revocación de sesión (FR-052).
	pub fn with_session_revocation<'a>(
		mut self,
		types: impl IntoIterator<Item = &'a str>,
	) -> Result<Self, InvalidValue> {
		self.session_revocation = parse_all(types)?;
		Ok(self)
	}

	/// Tipos de `authorization` con causa «cambio de contraseña» (FR-053).
	pub fn with_password_change_revocation<'a>(
		mut self,
		types: impl IntoIterator<Item = &'a str>,
	) -> Result<Self, InvalidValue> {
		self.password_change_revocation = parse_all(types)?;
		Ok(self)
	}

	/// Tipos de `authorization` con causa «baja de la cuenta» (FR-054,
	/// FR-055, FR-080).
	pub fn with_account_removal<'a>(
		mut self,
		types: impl IntoIterator<Item = &'a str>,
	) -> Result<Self, InvalidValue> {
		self.account_removal = parse_all(types)?;
		Ok(self)
	}

	/// Tipos de `identity-and-accounts` de cambio de credencial con su
	/// `credential_type` y `change_type` (FR-078).
	pub fn with_credential_changes<'a>(
		mut self,
		changes: impl IntoIterator<Item = (&'a str, CredentialType, ChangeType)>,
	) -> Result<Self, InvalidValue> {
		self.credential_changes = changes
			.into_iter()
			.map(|(name, credential, change)| {
				EventType::parse(name).map(|name| (name, credential, change))
			})
			.collect::<Result<_, _>>()?;
		Ok(self)
	}

	/// Tipos de `identity-and-accounts` de reactivación de cuenta o
	/// cancelación del borrado (FR-056, FR-081).
	pub fn with_account_reactivation<'a>(
		mut self,
		types: impl IntoIterator<Item = &'a str>,
	) -> Result<Self, InvalidValue> {
		self.account_reactivation = parse_all(types)?;
		Ok(self)
	}

	/// Qué significa `event`, si algo. Solo cuenta el origen de cada lista.
	pub fn classify(&self, event: &CentralEvent) -> Option<SignalSource> {
		let kind = event.event_type();
		match event.origin() {
			OriginContext::Authorization => {
				if self.session_revocation.contains(kind) {
					Some(SignalSource::SessionRevocation)
				} else if self.password_change_revocation.contains(kind) {
					Some(SignalSource::PasswordChangeRevocation)
				} else if self.account_removal.contains(kind) {
					Some(SignalSource::AccountRemoval)
				} else {
					None
				}
			}
			OriginContext::IdentityAndAccounts => self
				.credential_changes
				.iter()
				.find(|(name, _, _)| name == kind)
				.map(|(_, credential, change)| SignalSource::CredentialChange(*credential, *change))
				.or_else(|| {
					self.account_reactivation
						.contains(kind)
						.then_some(SignalSource::AccountReactivation)
				})
				.or_else(|| {
					self.account_erasure
						.contains(kind)
						.then_some(SignalSource::AccountErasure)
				}),
			_ => None,
		}
	}

	/// Tipos de `authorization` de la revocación por cambio de contraseña.
	pub fn password_change_revocation_types(&self) -> &[EventType] {
		&self.password_change_revocation
	}

	/// Tipos de `origin` que alimentan alguna señal. Hay que aprobarlos en
	/// el suscriptor de ese origen para que la copia los guarde.
	pub fn types_for(&self, origin: OriginContext) -> Vec<&str> {
		let mut types: Vec<&str> = match origin {
			OriginContext::Authorization => self
				.session_revocation
				.iter()
				.chain(&self.password_change_revocation)
				.chain(&self.account_removal)
				.map(EventType::as_str)
				.collect(),
			OriginContext::IdentityAndAccounts => self
				.credential_changes
				.iter()
				.map(|(name, _, _)| name.as_str())
				.chain(self.account_reactivation.iter().map(EventType::as_str))
				.chain(self.account_erasure.iter().map(EventType::as_str))
				.collect(),
			_ => Vec::new(),
		};
		types.sort_unstable();
		types.dedup();
		types
	}
}

#[cfg(test)]
mod tests {
	use serde_json::json;

	use super::*;
	use crate::audit_and_security::domain::NewCentralEvent;
	use crate::outbox::EventId;
	use crate::shared_kernel::Timestamp;

	fn event(origin: OriginContext, kind: &str) -> CentralEvent {
		CentralEvent::register(
			NewCentralEvent {
				source_event_id: EventId::generate().unwrap(),
				origin,
				event_type: EventType::parse(kind).unwrap(),
				subject: None,
				client_id: None,
				ip: None,
				occurred_at: Timestamp::from_epoch_secs(1),
				payload: json!({}),
			},
			Timestamp::from_epoch_secs(1),
		)
	}

	fn rules() -> SignalRules {
		SignalRules::none()
			.with_session_revocation(["s_rev"])
			.unwrap()
			.with_password_change_revocation(["p_rev"])
			.unwrap()
			.with_account_removal(["a_rem"])
			.unwrap()
			.with_credential_changes([
				("pwd", CredentialType::Password, ChangeType::Update),
				("fac_add", CredentialType::Totp, ChangeType::Create),
			])
			.unwrap()
			.with_account_reactivation(["react"])
			.unwrap()
	}

	#[test]
	fn nothing_is_classified_by_default() {
		let rules = SignalRules::none();
		for origin in OriginContext::ALL {
			assert_eq!(rules.classify(&event(origin, "cualquiera")), None);
			assert!(rules.types_for(origin).is_empty());
		}
	}

	#[test]
	fn each_type_means_what_it_was_configured_to_mean() {
		let rules = rules();
		let a = OriginContext::Authorization;
		let i = OriginContext::IdentityAndAccounts;
		assert_eq!(
			rules.classify(&event(a, "s_rev")),
			Some(SignalSource::SessionRevocation)
		);
		assert_eq!(
			rules.classify(&event(a, "p_rev")),
			Some(SignalSource::PasswordChangeRevocation)
		);
		assert_eq!(
			rules.classify(&event(a, "a_rem")),
			Some(SignalSource::AccountRemoval)
		);
		assert_eq!(
			rules.classify(&event(i, "pwd")),
			Some(SignalSource::CredentialChange(
				CredentialType::Password,
				ChangeType::Update
			))
		);
		assert_eq!(
			rules.classify(&event(i, "fac_add")),
			Some(SignalSource::CredentialChange(
				CredentialType::Totp,
				ChangeType::Create
			))
		);
		assert_eq!(
			rules.classify(&event(i, "react")),
			Some(SignalSource::AccountReactivation)
		);
		assert_eq!(rules.classify(&event(a, "otro")), None);
	}

	// FR-077: los eventos de `authentication` no generan credential-change
	#[test]
	fn fr077_the_same_name_in_another_origin_does_not_count() {
		let rules = rules();
		for kind in ["pwd", "fac_add", "react", "s_rev", "a_rem", "p_rev"] {
			assert_eq!(
				rules.classify(&event(OriginContext::Authentication, kind)),
				None,
				"{kind}"
			);
			assert_eq!(
				rules.classify(&event(OriginContext::KeyManagement, kind)),
				None
			);
		}
		assert_eq!(
			rules.classify(&event(OriginContext::IdentityAndAccounts, "s_rev")),
			None
		);
		assert_eq!(
			rules.classify(&event(OriginContext::Authorization, "pwd")),
			None
		);
	}

	// T-05, decisión 13: los tres literales de factores de identidad son
	// cambios de credencial y el resto de literales publicados no generan señal
	#[test]
	fn the_documented_rules_map_the_identity_factor_events() {
		let rules = SignalRules::documented();
		let mut types = rules.types_for(OriginContext::IdentityAndAccounts);
		types.sort_unstable();
		assert_eq!(
			types,
			[
				"account_deleted",
				"account_deletion_canceled",
				"account_reactivated",
				"backup_codes_generated",
				"password_changed",
				"password_reset",
				"second_factor_confirmed",
				"second_factor_enrolled"
			]
		);
	}

	// T-13, FR-052 a FR-055: las causas de revocación de `authorization`
	#[test]
	fn the_documented_rules_map_the_authorization_revocations() {
		let rules = SignalRules::documented();
		let classify = |cause: &str| {
			rules.classify(&event(
				OriginContext::Authorization,
				&format!("tokens_revoked_{cause}"),
			))
		};
		for cause in [
			"logout",
			"session_expiration",
			"administrator",
			"grant_revocation",
			"code_reuse",
			"refresh_token_reuse",
		] {
			assert_eq!(
				classify(cause),
				Some(SignalSource::SessionRevocation),
				"{cause}"
			);
		}
		assert_eq!(
			classify("password_change"),
			Some(SignalSource::PasswordChangeRevocation)
		);
		assert_eq!(
			classify("account_deactivation"),
			Some(SignalSource::AccountRemoval)
		);
		for cause in ["client_request", "client_suspension", "password_recovery"] {
			assert_eq!(classify(cause), None, "{cause}");
		}
	}

	#[test]
	fn types_for_lists_the_types_to_approve_per_origin() {
		let rules = rules();
		assert_eq!(
			rules.types_for(OriginContext::Authorization),
			["a_rem", "p_rev", "s_rev"]
		);
		assert_eq!(
			rules.types_for(OriginContext::IdentityAndAccounts),
			["fac_add", "pwd", "react"]
		);
		assert!(rules.types_for(OriginContext::Authentication).is_empty());
	}

	#[test]
	fn a_malformed_type_name_is_a_configuration_error() {
		assert!(
			SignalRules::none()
				.with_account_removal(["mal nombre"])
				.is_err()
		);
	}
}
