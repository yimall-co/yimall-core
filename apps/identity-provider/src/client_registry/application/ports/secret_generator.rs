//! Puerto de generación de identificadores, secretos y tokens.

use std::fmt;

use crate::client_registry::domain::{ClientId, InitialAccessTokenId};
use crate::shared_kernel::DomainError;

/// Define un valor secreto en claro: tipo opaco, sin `Clone` ni `Display`,
/// con `Debug` redactado (NFR-003). El valor solo se obtiene con `expose`,
/// al entregarlo una única vez al destinatario o al hashearlo.
macro_rules! opaque_secret {
	($(#[$meta:meta])* $name:ident) => {
		$(#[$meta])*
		pub struct $name(String);

		impl $name {
			pub fn new(value: String) -> Self {
				Self(value)
			}

			/// El valor en claro. Úsalo solo para entregarlo o hashearlo.
			pub fn expose(&self) -> &str {
				&self.0
			}
		}

		impl fmt::Debug for $name {
			fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
				f.write_str(concat!(stringify!($name), "(<redacted>)"))
			}
		}
	};
}

opaque_secret!(
	/// `client_secret` en claro, recién generado.
	ClientSecret
);
opaque_secret!(
	/// Registration access token en claro, recién generado.
	RegistrationAccessToken
);
opaque_secret!(
	/// Valor en claro de un initial access token, recién generado.
	InitialAccessTokenValue
);

/// Genera, con aleatoriedad criptográfica, todo lo que el registro entrega
/// o asigna. Un fallo de la fuente de entropía es `DomainError::Unavailable`.
pub trait SecretGenerator: Send + Sync {
	/// `client_id` alfanumérico de 30 a 36 caracteres (NFR-007).
	fn client_id(&self) -> Result<ClientId, DomainError>;
	fn client_secret(&self) -> Result<ClientSecret, DomainError>;
	fn registration_access_token(&self) -> Result<RegistrationAccessToken, DomainError>;
	fn initial_access_token(&self) -> Result<InitialAccessTokenValue, DomainError>;
	/// Identificador del initial access token (distinto de su valor).
	fn initial_access_token_id(&self) -> Result<InitialAccessTokenId, DomainError>;
}

#[cfg(test)]
mod tests {
	use super::*;

	// NFR-003: los valores en claro no se imprimen ni siquiera en `Debug`
	#[test]
	fn nfr003_plaintext_values_never_show_up_in_debug_output() {
		let secret = ClientSecret::new("s3cr3t-valor".to_owned());
		let registration = RegistrationAccessToken::new("rat-valor".to_owned());
		let initial = InitialAccessTokenValue::new("iat-valor".to_owned());
		let rendered = format!("{secret:?} {registration:?} {initial:?}");
		for plain in ["s3cr3t-valor", "rat-valor", "iat-valor"] {
			assert!(!rendered.contains(plain), "{rendered}");
		}
		assert!(rendered.contains("redacted"), "{rendered}");
	}

	#[test]
	fn the_value_is_only_available_through_expose() {
		assert_eq!(ClientSecret::new("abc".to_owned()).expose(), "abc");
		assert_eq!(
			RegistrationAccessToken::new("def".to_owned()).expose(),
			"def"
		);
		assert_eq!(
			InitialAccessTokenValue::new("ghi".to_owned()).expose(),
			"ghi"
		);
	}

	struct Fake;

	impl SecretGenerator for Fake {
		fn client_id(&self) -> Result<ClientId, DomainError> {
			ClientId::parse(&"a".repeat(32))
		}
		fn client_secret(&self) -> Result<ClientSecret, DomainError> {
			Ok(ClientSecret::new("s".to_owned()))
		}
		fn registration_access_token(&self) -> Result<RegistrationAccessToken, DomainError> {
			Ok(RegistrationAccessToken::new("r".to_owned()))
		}
		fn initial_access_token(&self) -> Result<InitialAccessTokenValue, DomainError> {
			Ok(InitialAccessTokenValue::new("i".to_owned()))
		}
		fn initial_access_token_id(&self) -> Result<InitialAccessTokenId, DomainError> {
			InitialAccessTokenId::parse("iat-1")
		}
	}

	#[test]
	fn the_port_is_object_safe_and_thread_safe() {
		fn assert_send_sync<T: Send + Sync + ?Sized>(_: &T) {}
		let generator: &dyn SecretGenerator = &Fake;
		assert_send_sync(generator);
		assert_eq!(generator.client_id().unwrap().as_str().len(), 32);
	}
}
