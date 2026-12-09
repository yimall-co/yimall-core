//! Puerto de escritura de los bloqueos de IP.

use async_trait::async_trait;

use super::{ClientIp, IpBlock};
use crate::shared_kernel::DomainError;

/// Escritura de bloqueos dentro de una transacción. A lo sumo un bloqueo
/// **abierto** (sin fin registrado) por IP; el historial se conserva.
#[async_trait]
pub trait IpBlockRepository: Send {
	/// El bloqueo abierto de `ip` (el vigente o uno ya vencido que aún no se
	/// cerró), si lo hay. **Serializa** a quienes bloqueen, reinicien o
	/// desbloqueen esa IP hasta que termine la transacción: «el primero que
	/// termina el bloqueo gana» (SPEC, sección 13).
	async fn lock_open(&mut self, ip: &ClientIp) -> Result<Option<IpBlock>, DomainError>;

	/// Inserta el bloqueo, o actualiza el que tiene su mismo id (reinicio,
	/// desbloqueo o cierre por expiración).
	async fn save(&mut self, block: &IpBlock) -> Result<(), DomainError>;
}
