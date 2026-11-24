//! ACL hacia `identity-and-accounts` para autenticar al administrador.

use crate::shared_kernel::DomainError;

/// Autentica al administrador de la API de administración (FR-070).
///
/// Recibe el valor crudo del header `Authorization` (o `None` si falta) y
/// deja que `identity-and-accounts` decida: sin credencial o inválida →
/// `Unauthenticated`; autenticada pero que no es administrador →
/// `Forbidden`. La aplicación rechaza la operación sin ejecutarla si el
/// resultado es un error.
pub trait AdminAuthenticator: Send + Sync {
	fn authenticate(&self, authorization: Option<&str>) -> Result<(), DomainError>;
}

#[cfg(test)]
mod tests {
	use super::*;
	use crate::shared_kernel::DomainError;

	struct Static;

	impl AdminAuthenticator for Static {
		fn authenticate(&self, authorization: Option<&str>) -> Result<(), DomainError> {
			match authorization {
				Some("Bearer admin") => Ok(()),
				Some(_) => Err(DomainError::forbidden("no es administrador")),
				None => Err(DomainError::unauthenticated("falta la credencial")),
			}
		}
	}

	// FR-070: la ACL recibe el valor del header `Authorization` tal cual
	#[test]
	fn fr070_the_port_takes_the_raw_authorization_header_value() {
		let acl: &dyn AdminAuthenticator = &Static;
		assert!(acl.authenticate(Some("Bearer admin")).is_ok());
		assert!(matches!(
			acl.authenticate(None),
			Err(DomainError::Unauthenticated { .. })
		));
		assert!(matches!(
			acl.authenticate(Some("Bearer otro")),
			Err(DomainError::Forbidden { .. })
		));
	}
}
