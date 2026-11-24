//! Puerto de reloj.

use crate::shared_kernel::Timestamp;

/// Fuente de tiempo. El dominio nunca lee el reloj del sistema: la
/// aplicación pide el instante a este puerto y lo pasa a los agregados.
pub trait Clock: Send + Sync {
	fn now(&self) -> Timestamp;
}

#[cfg(test)]
mod tests {
	use super::*;

	struct Fixed;

	impl Clock for Fixed {
		fn now(&self) -> Timestamp {
			Timestamp::from_epoch_secs(42)
		}
	}

	#[test]
	fn the_port_is_object_safe_and_thread_safe() {
		fn assert_send_sync<T: Send + Sync + ?Sized>(_: &T) {}
		let clock: &dyn Clock = &Fixed;
		assert_send_sync(clock);
		assert_eq!(clock.now().epoch_secs(), 42);
	}
}
