//! Registro de los registros completados por dirección IP (BR-005).

use std::net::IpAddr;

use crate::shared_kernel::{DomainError, Timestamp};

/// Registros **completados** por IP, abiertos y con token por igual
/// (FR-054). Los intentos rechazados no se registran aquí.
///
/// Lo usa `RegistrationRateLimit` desde la aplicación, dentro de la misma
/// transacción que crea el cliente (`Transaction::registration_attempts`).
pub trait RegistrationAttemptLog: Send + Sync {
	/// Instantes de los registros completados por `ip` en `since` o después
	/// (inclusive). El servicio de dominio aplica la regla exacta de la
	/// ventana; este puerto puede devolver de más, nunca de menos.
	fn completed_since(&self, ip: IpAddr, since: Timestamp) -> Result<Vec<Timestamp>, DomainError>;

	/// Anota un registro completado por `ip` en `at`.
	fn record_completed(&mut self, ip: IpAddr, at: Timestamp) -> Result<(), DomainError>;
}

#[cfg(test)]
mod tests {
	use super::*;
	use std::collections::HashMap;

	#[derive(Default)]
	struct Fake {
		by_ip: HashMap<IpAddr, Vec<Timestamp>>,
	}

	impl RegistrationAttemptLog for Fake {
		fn completed_since(
			&self,
			ip: IpAddr,
			since: Timestamp,
		) -> Result<Vec<Timestamp>, DomainError> {
			Ok(self
				.by_ip
				.get(&ip)
				.map(|all| all.iter().copied().filter(|at| *at >= since).collect())
				.unwrap_or_default())
		}

		fn record_completed(&mut self, ip: IpAddr, at: Timestamp) -> Result<(), DomainError> {
			self.by_ip.entry(ip).or_default().push(at);
			Ok(())
		}
	}

	// FR-053 / BR-005: se cuentan por IP los registros completados desde un instante
	#[test]
	fn fr053_the_log_is_queried_per_ip_and_since_an_instant() {
		let mut fake = Fake::default();
		let log: &mut dyn RegistrationAttemptLog = &mut fake;
		let ip: IpAddr = "203.0.113.10".parse().unwrap();
		let other: IpAddr = "198.51.100.7".parse().unwrap();
		log.record_completed(ip, Timestamp::from_epoch_secs(10))
			.unwrap();
		log.record_completed(ip, Timestamp::from_epoch_secs(20))
			.unwrap();
		assert_eq!(
			log.completed_since(ip, Timestamp::from_epoch_secs(15))
				.unwrap(),
			vec![Timestamp::from_epoch_secs(20)]
		);
		assert!(
			log.completed_since(other, Timestamp::from_epoch_secs(0))
				.unwrap()
				.is_empty()
		);
	}
}
