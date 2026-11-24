//! Catálogo de scopes y política por nivel de confianza (BR-006, BR-017, BR-021).

use super::{Scope, ScopeSet, TrustLevel};
use crate::shared_kernel::DomainError;

/// Configuración de scopes del Identity Provider (cambiarla requiere un
/// despliegue, BR-017).
///
/// - Nivel tercero: solo los scopes base.
/// - Nivel propio: todos los scopes del catálogo.
/// - Un scope fuera del catálogo no está permitido para ningún nivel.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScopeCatalog {
	scopes: ScopeSet,
	base_scopes: ScopeSet,
}

impl ScopeCatalog {
	/// Falla si algún scope base no pertenece al catálogo.
	pub fn new(scopes: ScopeSet, base_scopes: ScopeSet) -> Result<Self, DomainError> {
		if let Some(missing) = base_scopes.iter().find(|scope| !scopes.contains(scope)) {
			return Err(DomainError::invalid_client_metadata(format!(
				"el scope base {missing:?} no está en el catálogo"
			)));
		}
		Ok(Self {
			scopes,
			base_scopes,
		})
	}

	/// Catálogo del MVP: solo `openid`, `profile` y `email`, que también son
	/// los scopes base (BR-021).
	pub fn default_mvp() -> Self {
		let base = ScopeSet::new(
			["openid", "profile", "email"]
				.into_iter()
				.filter_map(|raw| Scope::parse(raw).ok()),
		);
		Self {
			scopes: base.clone(),
			base_scopes: base,
		}
	}

	pub fn base_scopes(&self) -> &ScopeSet {
		&self.base_scopes
	}

	pub fn scopes(&self) -> &ScopeSet {
		&self.scopes
	}

	pub fn contains(&self, scope: &Scope) -> bool {
		self.scopes.contains(scope)
	}

	/// Scopes permitidos para un nivel de confianza (BR-021).
	pub fn allowed_for(&self, trust_level: TrustLevel) -> ScopeSet {
		match trust_level {
			TrustLevel::ThirdParty => self.base_scopes.clone(),
			TrustLevel::FirstParty => self.scopes.clone(),
		}
	}

	/// Recorte (BR-006): conserva solo los scopes pedidos que el nivel permite.
	/// Nunca rechaza; el resultado puede quedar vacío (D-7).
	pub fn trim(&self, requested: &ScopeSet, trust_level: TrustLevel) -> ScopeSet {
		requested.intersect(&self.allowed_for(trust_level))
	}

	/// Scopes efectivos de un registro: si no se pidió ninguno (`None`) se
	/// parte de los scopes base (FR-039); en ambos casos se recorta al nivel
	/// de confianza (FR-037). Un conjunto pedido pero vacío sigue vacío.
	pub fn effective_scopes(
		&self,
		requested: Option<&ScopeSet>,
		trust_level: TrustLevel,
	) -> ScopeSet {
		match requested {
			Some(requested) => self.trim(requested, trust_level),
			None => self.trim(&self.base_scopes, trust_level),
		}
	}
}

#[cfg(test)]
mod tests {
	use super::*;
	use crate::shared_kernel::ArgumentKind;

	fn set(raw: &str) -> ScopeSet {
		ScopeSet::parse(raw).unwrap()
	}

	fn catalog() -> ScopeCatalog {
		ScopeCatalog::new(
			set("openid profile email orders:read orders:write"),
			set("openid profile email"),
		)
		.unwrap()
	}

	// BR-021
	#[test]
	fn default_mvp_has_only_the_base_scopes() {
		let catalog = ScopeCatalog::default_mvp();
		assert_eq!(catalog.base_scopes(), &set("openid profile email"));
		assert_eq!(
			catalog.allowed_for(TrustLevel::ThirdParty),
			set("openid profile email")
		);
		assert_eq!(
			catalog.allowed_for(TrustLevel::FirstParty),
			set("openid profile email")
		);
	}

	// BR-021: tercero → solo base; propio → todo el catálogo.
	#[test]
	fn third_party_gets_base_scopes_and_first_party_the_whole_catalog() {
		let catalog = catalog();
		assert_eq!(
			catalog.allowed_for(TrustLevel::ThirdParty),
			set("openid profile email")
		);
		assert_eq!(
			catalog.allowed_for(TrustLevel::FirstParty),
			set("openid profile email orders:read orders:write")
		);
	}

	// BR-021, FR-037, BR-006: recorte, no rechazo.
	#[test]
	fn trims_requested_scopes_to_the_trust_level() {
		let catalog = catalog();
		let requested = set("openid orders:read email unknown");
		assert_eq!(
			catalog.trim(&requested, TrustLevel::ThirdParty),
			set("openid email")
		);
		assert_eq!(
			catalog.trim(&requested, TrustLevel::FirstParty),
			set("openid orders:read email")
		);
	}

	// BR-021: un scope fuera del catálogo no está permitido para ningún nivel.
	#[test]
	fn a_scope_outside_the_catalog_is_never_allowed() {
		let catalog = catalog();
		let requested = set("ghost");
		assert!(catalog.trim(&requested, TrustLevel::FirstParty).is_empty());
		assert!(catalog.trim(&requested, TrustLevel::ThirdParty).is_empty());
	}

	// FR-039
	#[test]
	fn without_requested_scopes_the_base_scopes_are_assigned_and_trimmed() {
		let catalog = catalog();
		assert_eq!(
			catalog.effective_scopes(None, TrustLevel::ThirdParty),
			set("openid profile email")
		);
		assert_eq!(
			catalog.effective_scopes(None, TrustLevel::FirstParty),
			set("openid profile email")
		);
	}

	#[test]
	fn requested_empty_set_stays_empty() {
		let catalog = catalog();
		assert!(
			catalog
				.effective_scopes(Some(&ScopeSet::empty()), TrustLevel::ThirdParty)
				.is_empty()
		);
	}

	#[test]
	fn requested_scopes_are_trimmed_when_present() {
		let catalog = catalog();
		let requested = set("profile orders:write");
		assert_eq!(
			catalog.effective_scopes(Some(&requested), TrustLevel::ThirdParty),
			set("profile")
		);
	}

	// D-7: si se recortan todos, el resultado queda vacío (el adaptador omite `scope`).
	#[test]
	fn trimming_everything_yields_an_empty_set() {
		let catalog = catalog();
		assert!(
			catalog
				.trim(&set("orders:read"), TrustLevel::ThirdParty)
				.is_empty()
		);
	}

	#[test]
	fn rejects_base_scopes_missing_from_the_catalog() {
		let error = ScopeCatalog::new(set("openid"), set("openid email"))
			.expect_err("email no está en el catálogo");
		assert_eq!(
			error.argument_kind(),
			Some(ArgumentKind::InvalidClientMetadata)
		);
	}

	#[test]
	fn exposes_the_catalog_scopes() {
		let catalog = catalog();
		assert!(catalog.contains(&Scope::parse("orders:read").unwrap()));
		assert!(!catalog.contains(&Scope::parse("ghost").unwrap()));
	}
}
