//! Dónde se leen los términos y la política de datos vigentes (FR-142). Su
//! versión es la de `RegistrationPolicy`.

/// `None`: el operador no configuró la dirección.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LegalDocuments {
	pub terms_url: Option<String>,
	pub data_policy_url: Option<String>,
}
