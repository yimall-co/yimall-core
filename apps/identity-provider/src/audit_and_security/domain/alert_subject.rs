//! Sujeto de una alerta: IP, `sub`, `client_id` o `kid` (FR-009 a FR-013).

use super::{ClientId, ClientIp, DetectionType, InvalidValue, Kid, Subject};

/// A quién señala la alerta. El tipo de detección fija la variante válida.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum AlertSubject {
	Ip(ClientIp),
	Account(Subject),
	Client(ClientId),
	Key(Kid),
}

impl AlertSubject {
	/// Clave del sujeto en la API y la persistencia: `ip`, `sub`,
	/// `client_id` o `kid`.
	pub fn kind_name(&self) -> &'static str {
		match self {
			Self::Ip(_) => "ip",
			Self::Account(_) => "sub",
			Self::Client(_) => "client_id",
			Self::Key(_) => "kid",
		}
	}

	/// Valor del sujeto en texto.
	pub fn value(&self) -> String {
		match self {
			Self::Ip(ip) => ip.to_string(),
			Self::Account(sub) => sub.as_str().to_owned(),
			Self::Client(client) => client.as_str().to_owned(),
			Self::Key(kid) => kid.as_str().to_owned(),
		}
	}

	/// Reconstruye el sujeto desde su clave y valor guardados.
	pub fn from_parts(kind: &str, value: &str) -> Result<Self, InvalidValue> {
		match kind {
			"ip" => ClientIp::parse(value).map(Self::Ip),
			"sub" => Subject::parse(value).map(Self::Account),
			"client_id" => ClientId::parse(value).map(Self::Client),
			"kid" => Kid::parse(value).map(Self::Key),
			_ => Err(InvalidValue::new("alert_subject")),
		}
	}

	/// ¿Es la variante que corresponde al tipo de detección?
	pub fn fits(&self, detection: DetectionType) -> bool {
		matches!(
			(detection, self),
			(DetectionType::IpManyAccounts, Self::Ip(_))
				| (DetectionType::AccountManyIps, Self::Account(_))
				| (DetectionType::CredentialReuse, Self::Client(_))
				| (DetectionType::OperationalFailure, Self::Key(_))
		)
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	const SUB: &str = "7f3c2a10-1b2c-4d3e-8f4a-5b6c7d8e9f00";

	#[test]
	fn each_subject_round_trips_through_its_parts() {
		for (kind, value) in [
			("ip", "203.0.113.7"),
			("sub", SUB),
			("client_id", "app-fletes"),
			("kid", "k-2026-12"),
		] {
			let subject = AlertSubject::from_parts(kind, value).unwrap();
			assert_eq!(
				(subject.kind_name(), subject.value().as_str()),
				(kind, value)
			);
		}
		assert!(AlertSubject::from_parts("otro", "x").is_err());
		assert!(AlertSubject::from_parts("ip", "no-ip").is_err());
	}

	#[test]
	fn the_detection_type_fixes_the_valid_subject() {
		let ip = AlertSubject::from_parts("ip", "203.0.113.7").unwrap();
		let sub = AlertSubject::from_parts("sub", SUB).unwrap();
		let client = AlertSubject::from_parts("client_id", "app").unwrap();
		let kid = AlertSubject::from_parts("kid", "k").unwrap();
		assert!(ip.fits(DetectionType::IpManyAccounts));
		assert!(sub.fits(DetectionType::AccountManyIps));
		assert!(client.fits(DetectionType::CredentialReuse));
		assert!(kid.fits(DetectionType::OperationalFailure));
		assert!(!ip.fits(DetectionType::AccountManyIps));
		assert!(!kid.fits(DetectionType::CredentialReuse));
		assert!(!client.fits(DetectionType::OperationalFailure));
	}
}
