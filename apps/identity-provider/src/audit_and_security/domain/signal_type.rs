//! Tipos de señal que este transmisor puede entregar (BR-016, FR-046).

/// Las seis señales de BR-016: CAEP `session-revoked` y `credential-change`,
/// RISC `account-disabled`, `account-purged`, `account-enabled` y
/// `credential-compromise`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum SignalType {
	SessionRevoked,
	CredentialChange,
	AccountDisabled,
	AccountPurged,
	AccountEnabled,
	CredentialCompromise,
}

impl SignalType {
	/// Todas las señales soportadas (`events_supported`).
	pub const ALL: [SignalType; 6] = [
		Self::SessionRevoked,
		Self::CredentialChange,
		Self::AccountDisabled,
		Self::AccountPurged,
		Self::AccountEnabled,
		Self::CredentialCompromise,
	];

	/// Nombre corto, como lo escribe la SPEC.
	pub fn short_name(&self) -> &'static str {
		match self {
			Self::SessionRevoked => "session-revoked",
			Self::CredentialChange => "credential-change",
			Self::AccountDisabled => "account-disabled",
			Self::AccountPurged => "account-purged",
			Self::AccountEnabled => "account-enabled",
			Self::CredentialCompromise => "credential-compromise",
		}
	}

	/// URI del tipo de evento (CAEP 1.0 y RISC 1.0), la forma que usa SSF en
	/// `events_requested` y `events_delivered`.
	pub fn uri(&self) -> &'static str {
		match self {
			Self::SessionRevoked => {
				"https://schemas.openid.net/secevent/caep/event-type/session-revoked"
			}
			Self::CredentialChange => {
				"https://schemas.openid.net/secevent/caep/event-type/credential-change"
			}
			Self::AccountDisabled => {
				"https://schemas.openid.net/secevent/risc/event-type/account-disabled"
			}
			Self::AccountPurged => {
				"https://schemas.openid.net/secevent/risc/event-type/account-purged"
			}
			Self::AccountEnabled => {
				"https://schemas.openid.net/secevent/risc/event-type/account-enabled"
			}
			Self::CredentialCompromise => {
				"https://schemas.openid.net/secevent/risc/event-type/credential-compromise"
			}
		}
	}

	/// Reconoce una señal por su URI o por su nombre corto.
	pub fn recognize(raw: &str) -> Option<Self> {
		Self::ALL
			.into_iter()
			.find(|signal| signal.uri() == raw || signal.short_name() == raw)
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	// BR-016: seis señales, cada una reconocible por URI y por nombre corto
	#[test]
	fn the_six_signals_are_recognized_by_uri_and_short_name() {
		assert_eq!(SignalType::ALL.len(), 6);
		for signal in SignalType::ALL {
			assert_eq!(SignalType::recognize(signal.uri()), Some(signal));
			assert_eq!(SignalType::recognize(signal.short_name()), Some(signal));
			assert!(signal.uri().ends_with(signal.short_name()));
		}
	}

	#[test]
	fn anything_else_is_not_a_signal() {
		for other in [
			"",
			"session_revoked",
			"https://example.com/event/x",
			"Session-Revoked",
		] {
			assert_eq!(SignalType::recognize(other), None, "{other:?}");
		}
	}
}
