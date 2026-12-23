//! SeaORM entities: they mirror the tables of the `idp_authentication` schema
//! and never leave `infrastructure`. The domain does not see them: `codec.rs`
//! translates them from and to the domain types.

/// `Debug` of a model that holds hashes or personal data: it prints no field.
macro_rules! redacted_debug {
	($model:ident) => {
		impl std::fmt::Debug for $model {
			fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
				f.debug_struct(stringify!($model)).finish_non_exhaustive()
			}
		}
	};
}
pub(super) use redacted_debug;

pub mod audit_event;
pub mod email_code;
pub mod email_code_send;
pub mod known_browser;
pub mod login_block;
pub mod login_failure;
pub mod outbox_confirmation;
pub mod outbox_failed_event;
pub mod outbox_message;
pub mod password_recovery;
pub mod pending_login;
pub mod session;
