//! Puerto de reloj.

use crate::shared_kernel::Timestamp;

/// Fuente de tiempo. El dominio nunca lee el reloj del sistema: la
/// aplicación pide el instante a este puerto y lo pasa a los agregados.
pub trait Clock: Send + Sync {
	fn now(&self) -> Timestamp;
}
