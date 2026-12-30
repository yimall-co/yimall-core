//! Cryptographic random bytes.

use crate::shared_kernel::DomainError;

pub trait Entropy: Send + Sync {
	/// Fills the buffer or fails: there is no weaker fallback.
	fn fill(&self, buffer: &mut [u8]) -> Result<(), DomainError>;
}

/// `N` random bytes.
pub fn random<const N: usize>(entropy: &dyn Entropy) -> Result<[u8; N], DomainError> {
	let mut bytes = [0_u8; N];
	entropy.fill(&mut bytes)?;
	Ok(bytes)
}
