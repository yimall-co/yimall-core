//! Operating-system CSPRNG (NFR-007).

use crate::authorization::application::ports::Entropy;
use crate::shared_kernel::DomainError;

#[derive(Debug, Clone, Copy, Default)]
pub struct OsEntropy;

impl Entropy for OsEntropy {
	fn fill(&self, buffer: &mut [u8]) -> Result<(), DomainError> {
		getrandom::fill(buffer)
			.map_err(|_| DomainError::unavailable("the system entropy source failed"))
	}
}
