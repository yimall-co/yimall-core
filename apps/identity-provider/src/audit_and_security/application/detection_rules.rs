//! Clasificación de los eventos de entrada para las detecciones (BR-004).
//!
//! La SPEC define las detecciones sobre eventos de contextos que todavía no
//! publican («fallo de credenciales o de factor» de `authentication`,
//! «reuso de código» y «reuso de refresh token» de `authorization`), así que
//! sus nombres literales **no se inventan**: se inyectan por configuración
//! y, mientras ningún contexto los publique, la lista documentada de esos
//! dos orígenes está vacía (mapeo de BR-001 del ODD). Solo los de
//! `key-management` están documentados en el código.

use crate::audit_and_security::application::ports::EventSelector;
use crate::audit_and_security::domain::{
	CentralEvent, EventType, InvalidValue, OperationalFailureKind, OriginContext,
};

/// Qué papel juega un evento en las detecciones.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EventClass {
	/// Inicio de sesión fallido (FR-009, FR-011).
	FailedLogin,
	/// Rechazo por reuso de código o de refresh token (FR-012).
	CredentialReuse,
	/// Fallo de rotación o deshabilitación por límite (FR-013).
	OperationalFailure(OperationalFailureKind),
	/// No alimenta ninguna detección.
	Other,
}

/// Lista de tipos de evento por detección. Cada lista va atada a su contexto
/// de origen: un tipo con el mismo nombre en otro contexto no cuenta.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DetectionRules {
	failed_login: EventSelector,
	credential_reuse: EventSelector,
	operational: Vec<(EventType, OperationalFailureKind)>,
}

impl DetectionRules {
	/// Reglas con los tipos literales de cada origen. Un nombre mal formado
	/// es un error de configuración.
	pub fn new<'a>(
		failed_login_types: impl IntoIterator<Item = &'a str>,
		credential_reuse_types: impl IntoIterator<Item = &'a str>,
		operational: impl IntoIterator<Item = (&'a str, OperationalFailureKind)>,
	) -> Result<Self, InvalidValue> {
		Ok(Self {
			failed_login: selector(OriginContext::Authentication, failed_login_types)?,
			credential_reuse: selector(OriginContext::Authorization, credential_reuse_types)?,
			operational: operational
				.into_iter()
				.map(|(name, kind)| EventType::parse(name).map(|name| (name, kind)))
				.collect::<Result<_, _>>()?,
		})
	}

	/// Lo documentado hoy: `rotation_failed` y `disabled_by_limit` de
	/// `key-management`, los inicios fallidos de `identity-and-accounts` y
	/// los reusos de `authorization`. (`documented_event_types` de `key-management`
	/// también lista `key_revoked`, que no es un fallo operativo.)
	pub fn documented() -> Self {
		Self {
			// Contraseña y TOTP rechazados los publica `identity-and-accounts`
			// (decisión 13); el selector admite un solo origen.
			failed_login: EventSelector {
				origin: OriginContext::IdentityAndAccounts,
				types: ["credentials_rejected", "totp_rejected"]
					.into_iter()
					.filter_map(|name| EventType::parse(name).ok())
					.collect(),
			},
			// FR-012: the reuse rejections `authorization` publishes.
			credential_reuse: EventSelector {
				origin: OriginContext::Authorization,
				types: ["code_reuse", "refresh_reuse"]
					.into_iter()
					.filter_map(|name| EventType::parse(name).ok())
					.collect(),
			},
			operational: [
				("rotation_failed", OperationalFailureKind::RotationFailure),
				("disabled_by_limit", OperationalFailureKind::LimitDisable),
			]
			.into_iter()
			.filter_map(|(name, kind)| EventType::parse(name).ok().map(|name| (name, kind)))
			.collect(),
		}
	}

	/// Selector de los inicios de sesión fallidos.
	pub fn failed_login(&self) -> &EventSelector {
		&self.failed_login
	}

	pub fn classify(&self, event: &CentralEvent) -> EventClass {
		let (origin, kind) = (event.origin(), event.event_type());
		if origin == self.failed_login.origin && self.failed_login.types.contains(kind) {
			EventClass::FailedLogin
		} else if origin == self.credential_reuse.origin
			&& self.credential_reuse.types.contains(kind)
		{
			EventClass::CredentialReuse
		} else if origin == OriginContext::KeyManagement {
			self.operational
				.iter()
				.find(|(name, _)| name == kind)
				.map_or(EventClass::Other, |(_, kind)| {
					EventClass::OperationalFailure(*kind)
				})
		} else {
			EventClass::Other
		}
	}

	/// Tipos de `origin` que alimentan alguna detección. Hay que aprobarlos
	/// en el suscriptor de ese origen para que la copia los guarde y la
	/// detección los vea.
	pub fn types_for(&self, origin: OriginContext) -> Vec<&str> {
		let mut types: Vec<&str> = Vec::new();
		if origin == self.failed_login.origin {
			types.extend(self.failed_login.types.iter().map(EventType::as_str));
		}
		if origin == self.credential_reuse.origin {
			types.extend(self.credential_reuse.types.iter().map(EventType::as_str));
		}
		if origin == OriginContext::KeyManagement {
			types.extend(self.operational.iter().map(|(name, _)| name.as_str()));
		}
		types.sort_unstable();
		types.dedup();
		types
	}
}

fn selector<'a>(
	origin: OriginContext,
	types: impl IntoIterator<Item = &'a str>,
) -> Result<EventSelector, InvalidValue> {
	Ok(EventSelector {
		origin,
		types: types
			.into_iter()
			.map(EventType::parse)
			.collect::<Result<_, _>>()?,
	})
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

	// el mapeo documentado solo conoce los literales de key-management
	#[test]
	fn the_documented_rules_know_only_the_key_management_failures() {
		let rules = DetectionRules::documented();
		assert_eq!(
			rules.classify(&event(OriginContext::KeyManagement, "rotation_failed")),
			EventClass::OperationalFailure(OperationalFailureKind::RotationFailure)
		);
		assert_eq!(
			rules.classify(&event(OriginContext::KeyManagement, "disabled_by_limit")),
			EventClass::OperationalFailure(OperationalFailureKind::LimitDisable)
		);
		// una revocación se copia pero no es un fallo operativo
		assert_eq!(
			rules.classify(&event(OriginContext::KeyManagement, "key_revoked")),
			EventClass::Other
		);
		// T-05: los rechazos de contraseña y TOTP los publica identity.
		assert_eq!(
			rules.failed_login().origin,
			OriginContext::IdentityAndAccounts
		);
		for kind in ["credentials_rejected", "totp_rejected"] {
			assert_eq!(
				rules.classify(&event(OriginContext::IdentityAndAccounts, kind)),
				EventClass::FailedLogin
			);
		}
		assert_eq!(
			rules.classify(&event(
				OriginContext::IdentityAndAccounts,
				"credentials_verified"
			)),
			EventClass::Other
		);
		assert_eq!(
			rules.classify(&event(OriginContext::Authentication, "login_failed")),
			EventClass::Other
		);
	}

	// T-13, FR-012: los rechazos por reuso de `authorization`
	#[test]
	fn the_documented_rules_know_the_reuse_rejections_of_authorization() {
		let rules = DetectionRules::documented();
		for kind in ["code_reuse", "refresh_reuse"] {
			assert_eq!(
				rules.classify(&event(OriginContext::Authorization, kind)),
				EventClass::CredentialReuse
			);
		}
		for kind in ["pkce_failed", "token_rate_limited"] {
			assert_eq!(
				rules.classify(&event(OriginContext::Authorization, kind)),
				EventClass::Other
			);
		}
	}

	// la clasificación es por contexto Y tipo
	#[test]
	fn the_injected_types_are_bound_to_their_origin() {
		let rules = DetectionRules::new(
			["login_failed"],
			["code_reuse", "refresh_reuse"],
			[("rotation_failed", OperationalFailureKind::RotationFailure)],
		)
		.unwrap();
		assert_eq!(
			rules.classify(&event(OriginContext::Authentication, "login_failed")),
			EventClass::FailedLogin
		);
		assert_eq!(
			rules.classify(&event(OriginContext::Authorization, "login_failed")),
			EventClass::Other
		);
		assert_eq!(
			rules.classify(&event(OriginContext::Authorization, "refresh_reuse")),
			EventClass::CredentialReuse
		);
		assert_eq!(
			rules.classify(&event(OriginContext::Authentication, "refresh_reuse")),
			EventClass::Other
		);
		assert_eq!(
			rules.types_for(OriginContext::Authorization),
			["code_reuse", "refresh_reuse"]
		);
		assert_eq!(
			rules.types_for(OriginContext::KeyManagement),
			["rotation_failed"]
		);
		assert!(rules.types_for(OriginContext::ClientRegistry).is_empty());
	}

	#[test]
	fn a_malformed_type_name_is_a_configuration_error() {
		assert!(DetectionRules::new(["con espacio"], [], []).is_err());
	}
}
