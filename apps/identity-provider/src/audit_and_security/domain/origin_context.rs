//! Contexto de origen de un evento de la copia central (BR-001).

use super::InvalidValue;

/// Los seis contextos que publican eventos de seguridad (BR-001). Los
/// nombres son los de la SPEC, también en la API y en la persistencia.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum OriginContext {
	ClientRegistry,
	IdentityAndAccounts,
	Authentication,
	Authorization,
	ConsentAndGrants,
	KeyManagement,
}

impl OriginContext {
	pub const ALL: [OriginContext; 6] = [
		Self::ClientRegistry,
		Self::IdentityAndAccounts,
		Self::Authentication,
		Self::Authorization,
		Self::ConsentAndGrants,
		Self::KeyManagement,
	];

	/// Nombre estable para la API y la persistencia.
	pub fn as_str(&self) -> &'static str {
		match self {
			Self::ClientRegistry => "client-registry",
			Self::IdentityAndAccounts => "identity-and-accounts",
			Self::Authentication => "authentication",
			Self::Authorization => "authorization",
			Self::ConsentAndGrants => "consent-and-grants",
			Self::KeyManagement => "key-management",
		}
	}

	pub fn parse(raw: &str) -> Result<Self, InvalidValue> {
		Self::ALL
			.into_iter()
			.find(|context| context.as_str() == raw)
			.ok_or_else(|| InvalidValue::new("source_context"))
	}

	/// Tipos de evento aprobados (BR-001) con el nombre literal con que el
	/// origen los publica en su outbox (decisión 5).
	pub fn documented_event_types(&self) -> &'static [&'static str] {
		match self {
			// Literales que `client-registry` publica por su outbox (BR-023 de
			// ese contexto).
			Self::ClientRegistry => &[
				"client_suspended",
				"client_reactivated",
				"client_revoked",
				"client_promoted",
				"client_demoted",
				"client_deleted",
				"client_secret_rotated",
			],
			Self::KeyManagement => &["key_revoked", "rotation_failed", "disabled_by_limit"],
			// Literales que `identity-and-accounts` publica por su outbox
			// (decisión 13 del ODD; FR-107).
			Self::IdentityAndAccounts => &[
				"account_registered",
				"email_verified",
				"registration_code_sent",
				"registration_code_failed",
				"second_factor_enrolled",
				"second_factor_confirmed",
				"backup_codes_generated",
				"backup_code_used",
				"totp_verified",
				"totp_rejected",
				"credentials_verified",
				"credentials_rejected",
				"account_queried",
				// Cambio de contraseña por recuperación (FR-078, BR-022;
				// decisión 5 de `authentication`).
				"password_reset",
				// Cambio de rol (FR-066, BR-033 de ese contexto).
				"admin_role_granted",
				"admin_role_revoked",
				// Cambios de estado (FR-073, FR-107 de ese contexto).
				"account_deactivated",
				"account_reactivated",
				"account_deletion_requested",
				"account_deletion_canceled",
				"account_deleted",
				"email_changed",
				"password_changed",
			],
			// Literales que `authentication` publica por su outbox (FR-106,
			// BR-034; T-07a). Solo documentados: ninguno es cambio de
			// credencial (FR-077, BR-022) ni selector de inicios fallidos
			// (su único origen es `identity-and-accounts`).
			Self::Authentication => &[
				"login_succeeded",
				"login_blocked",
				"email_code_rejected",
				"backup_code_rejected",
				"factor_enrolled",
				"backup_codes_issued",
				"password_changed",
				"session_closed",
			],
			// BR-001: the revocations with any of the 11 causes of FR-116 of
			// `authorization` and its rejections of FR-117 (FR-138).
			Self::Authorization => &[
				"tokens_revoked_client_request",
				"tokens_revoked_administrator",
				"tokens_revoked_client_suspension",
				"tokens_revoked_account_deactivation",
				"tokens_revoked_logout",
				"tokens_revoked_password_recovery",
				"tokens_revoked_password_change",
				"tokens_revoked_session_expiration",
				"tokens_revoked_grant_revocation",
				"tokens_revoked_code_reuse",
				"tokens_revoked_refresh_token_reuse",
				"code_reuse",
				"refresh_reuse",
				"pkce_failed",
				"client_authentication_failed",
				"token_rate_limited",
			],
			// BR-001: concesión revocada, recortada y eliminada (FR-054 de
			// `consent-and-grants`).
			Self::ConsentAndGrants => &["grant_revoked", "grant_trimmed", "grant_deleted"],
		}
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn names_round_trip_for_the_six_contexts() {
		assert_eq!(OriginContext::ALL.len(), 6);
		for context in OriginContext::ALL {
			assert_eq!(OriginContext::parse(context.as_str()), Ok(context));
		}
	}

	#[test]
	fn unknown_names_are_rejected() {
		for bad in ["", "key_management", "Authentication", "audit-and-security"] {
			assert!(OriginContext::parse(bad).is_err(), "{bad}");
		}
	}

	#[test]
	fn each_publishing_origin_documents_its_types() {
		assert_eq!(
			OriginContext::ClientRegistry.documented_event_types(),
			[
				"client_suspended",
				"client_reactivated",
				"client_revoked",
				"client_promoted",
				"client_demoted",
				"client_deleted",
				"client_secret_rotated",
			]
		);
		assert_eq!(
			OriginContext::IdentityAndAccounts.documented_event_types(),
			[
				"account_registered",
				"email_verified",
				"registration_code_sent",
				"registration_code_failed",
				"second_factor_enrolled",
				"second_factor_confirmed",
				"backup_codes_generated",
				"backup_code_used",
				"totp_verified",
				"totp_rejected",
				"credentials_verified",
				"credentials_rejected",
				"account_queried",
				"password_reset",
				"admin_role_granted",
				"admin_role_revoked",
				"account_deactivated",
				"account_reactivated",
				"account_deletion_requested",
				"account_deletion_canceled",
				"account_deleted",
				"email_changed",
				"password_changed",
			]
		);
		assert_eq!(
			OriginContext::KeyManagement.documented_event_types(),
			["key_revoked", "rotation_failed", "disabled_by_limit"]
		);
		assert_eq!(
			OriginContext::ConsentAndGrants.documented_event_types(),
			["grant_revoked", "grant_trimmed", "grant_deleted"]
		);
		assert_eq!(
			OriginContext::Authentication.documented_event_types(),
			[
				"login_succeeded",
				"login_blocked",
				"email_code_rejected",
				"backup_code_rejected",
				"factor_enrolled",
				"backup_codes_issued",
				"password_changed",
				"session_closed",
			]
		);
		// T-13, BR-001: las 11 causas de revocación y los 5 rechazos.
		assert_eq!(
			OriginContext::Authorization.documented_event_types().len(),
			16
		);
	}
}
