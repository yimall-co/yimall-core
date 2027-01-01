//! Lo que queda de una cuenta `borrada` (FR-034, BR-028): su `sub`, para que
//! no se reutilice (BR-017), y la prueba de que aceptó los términos. Ningún
//! dato del perfil, credencial, factor ni rol.

use super::account::TermsAcceptance;
use super::account_id::AccountId;
use crate::shared_kernel::Timestamp;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ErasedAccount {
	id: AccountId,
	terms: TermsAcceptance,
	erased_at: Timestamp,
}

impl ErasedAccount {
	pub fn new(id: AccountId, terms: TermsAcceptance, erased_at: Timestamp) -> Self {
		Self {
			id,
			terms,
			erased_at,
		}
	}

	pub fn id(&self) -> &AccountId {
		&self.id
	}

	pub fn terms(&self) -> &TermsAcceptance {
		&self.terms
	}

	pub fn erased_at(&self) -> Timestamp {
		self.erased_at
	}
}
