//! Operating-system CSPRNG.

use crate::consent_and_grants::application::ports::Entropy;
use crate::shared_kernel::DomainError;

#[derive(Debug, Clone, Copy, Default)]
pub struct OsEntropy;

impl Entropy for OsEntropy {
	fn fill(&self, buffer: &mut [u8]) -> Result<(), DomainError> {
		getrandom::fill(buffer)
			.map_err(|_| DomainError::unavailable("the system entropy source failed"))
	}
}
