//! What the edge read from a request to an endpoint that authenticates a
//! client (revocation, introspection).

use std::net::IpAddr;

use super::RequestForm;
use crate::authorization::domain::AuditContext;

#[derive(Debug)]
pub struct ClientCall {
	/// `false` if it is not a POST with a readable urlencoded body.
	pub well_formed: bool,
	pub form: RequestForm,
	/// The values of every `Authorization` header. Never log them.
	pub authorization: Vec<String>,
	/// Address of the socket.
	pub ip: Option<IpAddr>,
}

impl ClientCall {
	pub(super) fn context(&self) -> AuditContext {
		AuditContext {
			ip: self.ip,
			correlation_id: None,
		}
	}
}
