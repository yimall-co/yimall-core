//! Puerto «¿IP bloqueada?» que consultan los demás contextos (FR-025).

use async_trait::async_trait;

use crate::audit_and_security::domain::ClientIp;
use crate::shared_kernel::DomainError;

/// Respuesta de la consulta (FR-025).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BlockStatus {
	/// `bloqueada`, con los segundos que faltan para que expire el bloqueo.
	Blocked { retry_after_secs: u64 },
	/// `no_bloqueada`.
	NotBlocked,
}

/// Consulta síncrona en proceso. Quien la usa (el middleware de
/// [`interface::http`](crate::audit_and_security::interface::http) u otro
/// contexto) fija el plazo de 2 segundos y **falla abierto** ante un error
/// o plazo vencido (FR-029).
#[async_trait]
pub trait IpBlockQuery: Send + Sync {
	async fn is_blocked(&self, ip: &ClientIp) -> Result<BlockStatus, DomainError>;
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn the_port_is_object_safe_and_thread_safe() {
		fn assert_send_sync<T: Send + Sync + ?Sized>() {}
		assert_send_sync::<dyn IpBlockQuery>();
	}
}
