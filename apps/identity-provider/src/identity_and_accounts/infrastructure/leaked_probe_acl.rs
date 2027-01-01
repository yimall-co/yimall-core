//! Contraseñas filtradas con la API y su respaldo local (FR-082): la consulta
//! *k-anonymity* es la de `authentication`, por su puerto; aquí se acota a 2
//! segundos y, si no responde, decide la lista local.

use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;

use crate::authentication::application::ports::LeakedPasswordProbe;
use crate::authentication::domain::SecretText;
use crate::identity_and_accounts::application::ports::{
	LeakedCheckUnavailable, LeakedPasswordCheck,
};
use crate::identity_and_accounts::domain::CandidatePassword;

const PROBE_TIMEOUT: Duration = Duration::from_secs(2);

pub struct ProbedLeakedPasswords {
	probe: Arc<dyn LeakedPasswordProbe>,
	local: Arc<dyn LeakedPasswordCheck>,
}

impl ProbedLeakedPasswords {
	pub fn new(probe: Arc<dyn LeakedPasswordProbe>, local: Arc<dyn LeakedPasswordCheck>) -> Self {
		Self { probe, local }
	}
}

#[async_trait]
impl LeakedPasswordCheck for ProbedLeakedPasswords {
	async fn is_leaked(
		&self,
		password: &CandidatePassword,
	) -> Result<bool, LeakedCheckUnavailable> {
		// La lista local no cuesta nada: si ya la conoce, no se pregunta fuera.
		if self.local.is_leaked(password).await? {
			return Ok(true);
		}
		let asked = SecretText::new(password.expose());
		let answer = tokio::time::timeout(PROBE_TIMEOUT, self.probe.is_leaked(&asked)).await;
		Ok(matches!(answer, Ok(Ok(true))))
	}
}

#[cfg(test)]
mod tests {
	use super::*;
	use crate::authentication::application::ports::ProbeUnavailable;
	use crate::identity_and_accounts::infrastructure::LocalLeakedPasswords;

	enum Api {
		Knows(bool),
		Down,
		Hangs,
	}

	#[async_trait]
	impl LeakedPasswordProbe for Api {
		async fn is_leaked(&self, _: &SecretText) -> Result<bool, ProbeUnavailable> {
			match self {
				Self::Knows(leaked) => Ok(*leaked),
				Self::Down => Err(ProbeUnavailable),
				Self::Hangs => std::future::pending().await,
			}
		}
	}

	async fn leaked(api: Api, local: &[&str]) -> bool {
		let local = LocalLeakedPasswords::from_list(local.iter().copied());
		ProbedLeakedPasswords::new(Arc::new(api), Arc::new(local))
			.is_leaked(&CandidatePassword::for_verification("Cobalto!Verde42"))
			.await
			.unwrap()
	}

	// FR-082: either of them refuses it
	#[tokio::test]
	async fn the_api_and_the_local_list_both_count() {
		assert!(leaked(Api::Knows(true), &[]).await);
		assert!(leaked(Api::Knows(false), &["Cobalto!Verde42"]).await);
		assert!(!leaked(Api::Knows(false), &["Otra!Clave42"]).await);
	}

	// FR-082: 2 seconds without an answer, and the local list decides
	#[tokio::test]
	async fn without_the_api_the_local_list_decides() {
		assert!(!leaked(Api::Down, &[]).await);
		assert!(leaked(Api::Down, &["Cobalto!Verde42"]).await);
		let hangs = tokio::time::timeout(PROBE_TIMEOUT * 2, leaked(Api::Hangs, &[]));
		assert!(!hangs.await.expect("bounded"));
	}
}
