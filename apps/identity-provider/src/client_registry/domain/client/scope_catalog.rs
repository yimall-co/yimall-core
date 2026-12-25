//! Catálogo de scopes y política por nivel de confianza (BR-006, BR-017, BR-021).

use super::{Scope, ScopeSet, TokenEndpointAuthMethod, TrustLevel};
use crate::shared_kernel::DomainError;

/// Scope con el que un cliente confidencial gestiona su stream de señales de
/// seguridad (BR-021, excepción; FR-100).
pub const SSF_MANAGE: &str = "ssf.manage";

/// Scope base que no se asigna si la solicitud no pide scopes (FR-039).
const OFFLINE_ACCESS: &str = "offline_access";

/// `true` si el conjunto es exactamente `ssf.manage` (FR-101).
pub(super) fn is_only_ssf_manage(scopes: &ScopeSet) -> bool {
	let mut scopes = scopes.iter();
	scopes
		.next()
		.is_some_and(|scope| scope.as_str() == SSF_MANAGE)
		&& scopes.next().is_none()
}

/// Configuración de scopes del Identity Provider (cambiarla requiere un
/// despliegue, BR-017).
///
/// - Nivel tercero: solo los scopes base.
/// - Nivel propio: todos los scopes del catálogo.
/// - Un scope fuera del catálogo no está permitido para ningún nivel.
/// - Excepción: `ssf.manage` está siempre en el catálogo y se permite a todo
///   cliente confidencial, sea cual sea su nivel, y a ningún cliente público.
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
			scopes: ScopeSet::new(scopes.iter().cloned().chain(Scope::parse(SSF_MANAGE).ok())),
			base_scopes,
		})
	}

	/// Catálogo del MVP: los scopes base (BR-021) y `ssf.manage`.
	pub fn default_mvp() -> Self {
		let parse =
			|raws: &[&str]| ScopeSet::new(raws.iter().filter_map(|raw| Scope::parse(raw).ok()));
		let base = ["openid", "profile", "email", OFFLINE_ACCESS];
		Self {
			scopes: parse(&[&base[..], &[SSF_MANAGE]].concat()),
			base_scopes: parse(&base),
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

	/// Scopes permitidos a un cliente según su nivel de confianza y su método
	/// de autenticación (BR-021, FR-100).
	pub fn allowed_for(
		&self,
		trust_level: TrustLevel,
		method: TokenEndpointAuthMethod,
	) -> ScopeSet {
		let by_level = match trust_level {
			TrustLevel::ThirdParty => &self.base_scopes,
			TrustLevel::FirstParty => &self.scopes,
		};
		let confidential = method.is_confidential();
		ScopeSet::new(
			by_level
				.iter()
				.filter(|scope| scope.as_str() != SSF_MANAGE)
				.cloned()
				.chain(Scope::parse(SSF_MANAGE).ok().filter(|_| confidential)),
		)
	}

	/// Recorte (BR-006): conserva solo los scopes pedidos que se permiten.
	/// Nunca rechaza; el resultado puede quedar vacío (D-7).
	pub fn trim(
		&self,
		requested: &ScopeSet,
		trust_level: TrustLevel,
		method: TokenEndpointAuthMethod,
	) -> ScopeSet {
		requested.intersect(&self.allowed_for(trust_level, method))
	}

	/// Scopes efectivos de un registro: si no se pidió ninguno (`None`) se
	/// parte de los scopes base salvo `offline_access` (FR-039); en ambos
	/// casos se recorta (FR-037). Un conjunto pedido pero vacío sigue vacío.
	pub fn effective_scopes(
		&self,
		requested: Option<&ScopeSet>,
		trust_level: TrustLevel,
		method: TokenEndpointAuthMethod,
	) -> ScopeSet {
		match requested {
			Some(requested) => self.trim(requested, trust_level, method),
			None => {
				let defaults = ScopeSet::new(
					self.base_scopes
						.iter()
						.filter(|scope| scope.as_str() != OFFLINE_ACCESS)
						.cloned(),
				);
				self.trim(&defaults, trust_level, method)
			}
		}
	}
}

#[cfg(test)]
mod tests {
	use super::*;
	use crate::shared_kernel::ArgumentKind;

	const PUBLIC: TokenEndpointAuthMethod = TokenEndpointAuthMethod::None;
	const CONFIDENTIAL: TokenEndpointAuthMethod = TokenEndpointAuthMethod::ClientSecretBasic;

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
	fn default_mvp_has_the_base_scopes_and_ssf_manage() {
		let catalog = ScopeCatalog::default_mvp();
		let base = set("openid profile email offline_access");
		assert_eq!(catalog.base_scopes(), &base);
		for level in [TrustLevel::ThirdParty, TrustLevel::FirstParty] {
			assert_eq!(catalog.allowed_for(level, PUBLIC), base);
			assert_eq!(
				catalog.allowed_for(level, CONFIDENTIAL),
				set("openid profile email offline_access ssf.manage")
			);
		}
	}

	// FR-100: `ssf.manage` se permite aunque el catálogo desplegado no lo liste
	#[test]
	fn ssf_manage_is_always_allowed_to_confidential_clients_only() {
		let catalog = catalog();
		let requested = set("ssf.manage openid");
		for level in [TrustLevel::ThirdParty, TrustLevel::FirstParty] {
			assert_eq!(catalog.trim(&requested, level, CONFIDENTIAL), requested);
			assert_eq!(catalog.trim(&requested, level, PUBLIC), set("openid"));
		}
	}

	// FR-101
	#[test]
	fn only_the_exact_ssf_manage_set_is_recognised() {
		assert!(is_only_ssf_manage(&set("ssf.manage")));
		assert!(!is_only_ssf_manage(&set("ssf.manage openid")));
		assert!(!is_only_ssf_manage(&set("openid")));
		assert!(!is_only_ssf_manage(&ScopeSet::empty()));
	}

	// FR-039: `offline_access` solo se registra si se pide
	#[test]
	fn offline_access_is_base_but_not_a_default() {
		let catalog = ScopeCatalog::default_mvp();
		assert_eq!(
			catalog.effective_scopes(None, TrustLevel::ThirdParty, CONFIDENTIAL),
			set("openid profile email")
		);
		assert_eq!(
			catalog.effective_scopes(Some(&set("offline_access")), TrustLevel::ThirdParty, PUBLIC),
			set("offline_access")
		);
	}

	// BR-021: tercero → solo base; propio → todo el catálogo.
	#[test]
	fn third_party_gets_base_scopes_and_first_party_the_whole_catalog() {
		let catalog = catalog();
		assert_eq!(
			catalog.allowed_for(TrustLevel::ThirdParty, PUBLIC),
			set("openid profile email")
		);
		assert_eq!(
			catalog.allowed_for(TrustLevel::FirstParty, PUBLIC),
			set("openid profile email orders:read orders:write")
		);
	}

	// BR-021, FR-037, BR-006: recorte, no rechazo.
	#[test]
	fn trims_requested_scopes_to_the_trust_level() {
		let catalog = catalog();
		let requested = set("openid orders:read email unknown");
		assert_eq!(
			catalog.trim(&requested, TrustLevel::ThirdParty, PUBLIC),
			set("openid email")
		);
		assert_eq!(
			catalog.trim(&requested, TrustLevel::FirstParty, PUBLIC),
			set("openid orders:read email")
		);
	}

	// BR-021: un scope fuera del catálogo no está permitido para ningún nivel.
	#[test]
	fn a_scope_outside_the_catalog_is_never_allowed() {
		let catalog = catalog();
		let requested = set("ghost");
		assert!(
			catalog
				.trim(&requested, TrustLevel::FirstParty, PUBLIC)
				.is_empty()
		);
		assert!(
			catalog
				.trim(&requested, TrustLevel::ThirdParty, PUBLIC)
				.is_empty()
		);
	}

	// FR-039
	#[test]
	fn without_requested_scopes_the_base_scopes_are_assigned_and_trimmed() {
		let catalog = catalog();
		assert_eq!(
			catalog.effective_scopes(None, TrustLevel::ThirdParty, PUBLIC),
			set("openid profile email")
		);
		assert_eq!(
			catalog.effective_scopes(None, TrustLevel::FirstParty, PUBLIC),
			set("openid profile email")
		);
	}

	#[test]
	fn requested_empty_set_stays_empty() {
		let catalog = catalog();
		assert!(
			catalog
				.effective_scopes(Some(&ScopeSet::empty()), TrustLevel::ThirdParty, PUBLIC)
				.is_empty()
		);
	}

	#[test]
	fn requested_scopes_are_trimmed_when_present() {
		let catalog = catalog();
		let requested = set("profile orders:write");
		assert_eq!(
			catalog.effective_scopes(Some(&requested), TrustLevel::ThirdParty, PUBLIC),
			set("profile")
		);
	}

	// D-7: si se recortan todos, el resultado queda vacío (el adaptador omite `scope`).
	#[test]
	fn trimming_everything_yields_an_empty_set() {
		let catalog = catalog();
		assert!(
			catalog
				.trim(&set("orders:read"), TrustLevel::ThirdParty, PUBLIC)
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
