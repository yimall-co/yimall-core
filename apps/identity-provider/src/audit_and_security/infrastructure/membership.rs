//! Adaptador **provisional** de la consulta de pertenencia (BR-015).
//!
//! Solo cuenta mientras `authorization` está deshabilitado; habilitado, la
//! sustituye [`super::authorization_acl`] (la mitad de `consent-and-grants`
//! sigue sin existir). Con este adaptador la pertenencia sale de una
//! tabla en memoria cargada por configuración o por pruebas. Sin entradas
//! (el valor por omisión) nadie es destinatario de `credential-change`,
//! `account-enabled` ni `credential-compromise`. Se sustituye por la ACL real
//! sin tocar el caso de uso.

use std::collections::HashMap;
use std::sync::Mutex;

use async_trait::async_trait;

use crate::audit_and_security::application::ports::{ClientMembershipQuery, MembershipError};
use crate::audit_and_security::domain::{ClientId, Subject};

/// Pertenencia en memoria: `sub` → `client_id`.
#[derive(Debug, Default)]
pub struct StaticClientMembership {
	members: Mutex<HashMap<String, Vec<ClientId>>>,
	failing: Mutex<bool>,
}

impl StaticClientMembership {
	/// Sin ninguna relación: la consulta siempre devuelve vacío.
	pub fn empty() -> Self {
		Self::default()
	}

	/// Con las relaciones dadas.
	pub fn with(entries: impl IntoIterator<Item = (Subject, Vec<ClientId>)>) -> Self {
		let membership = Self::default();
		for (sub, clients) in entries {
			membership.set(&sub, clients);
		}
		membership
	}

	/// Fija los clientes del `sub`.
	pub fn set(&self, sub: &Subject, clients: Vec<ClientId>) {
		if let Ok(mut members) = self.members.lock() {
			members.insert(sub.as_str().to_owned(), clients);
		}
	}

	/// Hace que la consulta falle o vuelva a responder (pruebas de
	/// dependencia caída, BR-025).
	pub fn set_failing(&self, failing: bool) {
		if let Ok(mut flag) = self.failing.lock() {
			*flag = failing;
		}
	}
}

#[async_trait]
impl ClientMembershipQuery for StaticClientMembership {
	async fn clients_of(&self, sub: &Subject) -> Result<Vec<ClientId>, MembershipError> {
		if self.failing.lock().map_or(true, |flag| *flag) {
			return Err(MembershipError);
		}
		let members = self.members.lock().map_err(|_| MembershipError)?;
		Ok(members.get(sub.as_str()).cloned().unwrap_or_default())
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	const SUB: &str = "7f3c2a10-1b2c-4d3e-8f4a-5b6c7d8e9f00";

	#[tokio::test]
	async fn by_default_nobody_belongs_to_any_client() {
		let sub = Subject::parse(SUB).unwrap();
		assert!(
			StaticClientMembership::empty()
				.clients_of(&sub)
				.await
				.unwrap()
				.is_empty()
		);
	}

	#[tokio::test]
	async fn it_answers_the_configured_clients_and_can_fail() {
		let sub = Subject::parse(SUB).unwrap();
		let membership = StaticClientMembership::with([(
			sub.clone(),
			vec![
				ClientId::parse("app-a").unwrap(),
				ClientId::parse("app-b").unwrap(),
			],
		)]);
		let clients = membership.clients_of(&sub).await.unwrap();
		assert_eq!(clients.len(), 2);
		membership.set_failing(true);
		assert_eq!(membership.clients_of(&sub).await, Err(MembershipError));
	}
}
