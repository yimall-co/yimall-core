//! Lista local estática de contraseñas filtradas (decisión 3 del ODD,
//! FR-082).

use std::collections::HashSet;

use async_trait::async_trait;

use crate::identity_and_accounts::application::ports::{
	LeakedCheckUnavailable, LeakedPasswordCheck,
};
use crate::identity_and_accounts::domain::CandidatePassword;

/// Lista embebida en el binario (`leaked_passwords.txt`): las más comunes de
/// una lista pública que cumplen la política (OQ-002 de `authentication`). Se
/// genera con `scripts/build_leaked_passwords.py` en cada versión.
const EMBEDDED_LIST: &str = include_str!("leaked_passwords.txt");

/// `LeakedPasswordCheck` contra un conjunto en memoria. Nunca falla.
#[derive(Debug, Clone)]
pub struct LocalLeakedPasswords {
	passwords: HashSet<String>,
}

impl LocalLeakedPasswords {
	/// La lista embebida en el binario.
	pub fn embedded() -> Self {
		Self::from_lines(EMBEDDED_LIST.lines())
	}

	/// Una lista propia (pruebas, o contenido definido por el operador).
	pub fn from_list<I, S>(passwords: I) -> Self
	where
		I: IntoIterator<Item = S>,
		S: Into<String>,
	{
		Self {
			passwords: passwords.into_iter().map(Into::into).collect(),
		}
	}

	/// Ignora líneas vacías y comentarios (`#`).
	fn from_lines<'a>(lines: impl Iterator<Item = &'a str>) -> Self {
		Self::from_list(
			lines
				.map(str::trim)
				.filter(|line| !line.is_empty() && !line.starts_with('#')),
		)
	}

	pub fn len(&self) -> usize {
		self.passwords.len()
	}

	pub fn is_empty(&self) -> bool {
		self.passwords.is_empty()
	}
}

#[async_trait]
impl LeakedPasswordCheck for LocalLeakedPasswords {
	async fn is_leaked(
		&self,
		password: &CandidatePassword,
	) -> Result<bool, LeakedCheckUnavailable> {
		Ok(self.passwords.contains(password.expose()))
	}
}

#[cfg(test)]
mod tests {
	use super::*;
	use crate::identity_and_accounts::domain::CandidatePassword;

	async fn leaked(list: &LocalLeakedPasswords, raw: &str) -> bool {
		list.is_leaked(&CandidatePassword::for_verification(raw))
			.await
			.unwrap()
	}

	// La lista embebida solo trae contraseñas que cumplen la política: las
	// demás ya se rechazan por composición
	#[test]
	fn every_embedded_entry_satisfies_the_composition_policy() {
		let list = LocalLeakedPasswords::embedded();
		assert!(list.len() >= 40);
		for line in EMBEDDED_LIST.lines().map(str::trim) {
			if line.is_empty() || line.starts_with('#') {
				continue;
			}
			assert!(
				CandidatePassword::validate(line).is_ok(),
				"la entrada embebida «{line}» incumple la política y sobra"
			);
		}
	}

	// US-004 (FR-082): «Camion#2026» está en la lista local
	#[tokio::test]
	async fn a_listed_password_is_leaked_and_others_are_not() {
		let list = LocalLeakedPasswords::embedded();
		assert!(leaked(&list, "Camion#2026").await);
		assert!(!leaked(&list, "Camion#2027").await);
		assert!(!leaked(&list, "camion#2026").await);
	}

	#[tokio::test]
	async fn comments_and_blank_lines_are_ignored() {
		let list = LocalLeakedPasswords::from_lines("# nota\n\n  Uno#1234  \n".lines());
		assert_eq!(list.len(), 1);
		assert!(leaked(&list, "Uno#1234").await);
		assert!(!leaked(&list, "# nota").await);
		assert!(!leaked(&list, "").await);
	}
}
