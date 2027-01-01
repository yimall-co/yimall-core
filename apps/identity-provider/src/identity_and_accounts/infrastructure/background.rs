//! Tarea periódica del contexto: la limpieza de lo vencido (contadores de
//! autorregistro, envíos de códigos y verificaciones que ya no cuentan para
//! ningún límite) y la eliminación de los datos de las cuentas cuya gracia
//! terminó (FR-034). Nunca toca la auditoría.
//!
//! Misma mecánica que `AuditBackground`: arranca de inmediato y luego cada
//! intervalo; el apagado deja terminar la pasada en curso.

use std::sync::Arc;
use std::time::Duration;

use tokio::sync::watch;
use tokio::task::JoinHandle;

use crate::identity_and_accounts::application::{EraseDueAccounts, PurgeExpired};

/// Variable del intervalo de la limpieza, en segundos.
pub const HOUSEKEEPING_INTERVAL_VAR: &str = "IDP_ACCOUNTS_HOUSEKEEPING_INTERVAL_SECS";

/// Intervalo por omisión: una hora (los vencimientos más cortos son de 15
/// minutos; la tabla no crece sin límite).
pub const DEFAULT_HOUSEKEEPING_INTERVAL: Duration = Duration::from_secs(3600);

/// Intervalo máximo: los datos se eliminan en un máximo de 24 horas desde que
/// termina la gracia (FR-034), con margen para reintentar una pasada fallida.
pub const MAX_HOUSEKEEPING_INTERVAL_SECS: u64 = 12 * 3600;

/// El intervalo configurado no está entre un segundo y el máximo.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error(
	"{HOUSEKEEPING_INTERVAL_VAR} no es un número de segundos entre 1 y {MAX_HOUSEKEEPING_INTERVAL_SECS}"
)]
pub struct HousekeepingConfigError;

/// Lee el intervalo con `lookup`; ausente o vacío toma el valor por omisión.
/// El error nombra la variable, nunca su valor.
pub fn housekeeping_interval_from_lookup(
	lookup: impl Fn(&str) -> Option<String>,
) -> Result<Duration, HousekeepingConfigError> {
	match lookup(HOUSEKEEPING_INTERVAL_VAR).filter(|raw| !raw.trim().is_empty()) {
		None => Ok(DEFAULT_HOUSEKEEPING_INTERVAL),
		Some(raw) => raw
			.trim()
			.parse::<u64>()
			.ok()
			.filter(|secs| (1..=MAX_HOUSEKEEPING_INTERVAL_SECS).contains(secs))
			.map(Duration::from_secs)
			.ok_or(HousekeepingConfigError),
	}
}

/// La tarea en marcha.
#[derive(Debug)]
pub struct IdentityBackground {
	stop: watch::Sender<bool>,
	task: JoinHandle<()>,
}

impl IdentityBackground {
	/// Nombres de las tareas en marcha.
	pub fn task_names(&self) -> Vec<&'static str> {
		vec!["housekeeping", "erasure"]
	}

	/// Apagado ordenado: la pasada en curso termina y no vuelve a correr.
	pub async fn shutdown(self) {
		let _ = self.stop.send(true);
		if self.task.await.is_err() {
			eprintln!("identity-and-accounts: la tarea de limpieza terminó con un error");
		}
	}
}

/// Arranca la limpieza periódica y la eliminación de datos.
pub fn spawn_housekeeping(
	purge: Arc<PurgeExpired>,
	erase: Arc<EraseDueAccounts>,
	interval: Duration,
) -> IdentityBackground {
	let (stop, mut stopped) = watch::channel(false);
	let task = tokio::spawn(async move {
		loop {
			if *stopped.borrow() {
				break;
			}
			if purge.run_once().await.is_err() {
				eprintln!("identity-and-accounts: la limpieza falló; se reintenta");
			}
			if erase.run_once().await.is_err() {
				eprintln!(
					"identity-and-accounts: la eliminación de cuentas borradas falló; se reintenta"
				);
			}
			tokio::select! {
				_ = stopped.changed() => break,
				() = tokio::time::sleep(interval) => {}
			}
		}
	});
	IdentityBackground { stop, task }
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn the_interval_defaults_and_rejects_garbage_without_echoing_it() {
		let none = |_: &str| None;
		assert_eq!(
			housekeeping_interval_from_lookup(none),
			Ok(DEFAULT_HOUSEKEEPING_INTERVAL)
		);
		let blank = |_: &str| Some("  ".to_owned());
		assert_eq!(
			housekeeping_interval_from_lookup(blank),
			Ok(DEFAULT_HOUSEKEEPING_INTERVAL)
		);
		let ok = |_: &str| Some("30".to_owned());
		assert_eq!(
			housekeeping_interval_from_lookup(ok),
			Ok(Duration::from_secs(30))
		);
		for bad in ["0", "-1", "abc", "1.5", "43201"] {
			let lookup = |_: &str| Some(bad.to_owned());
			let error = housekeeping_interval_from_lookup(lookup).unwrap_err();
			assert!(!error.to_string().contains(&format!("«{bad}»")));
		}
	}
}
