//! Endpoint de entrega push de un receptor (RFC 8935).

use std::fmt;

use super::InvalidValue;

const MAX_LEN: usize = 2048;

/// URL HTTPS a la que se hará `POST` de cada SET. Solo `https` (la RFC 8935
/// exige TLS), con host, sin credenciales embebidas ni fragmento.
#[derive(Clone, PartialEq, Eq, Hash)]
pub struct DeliveryEndpoint(String);

impl DeliveryEndpoint {
	pub fn parse(raw: &str) -> Result<Self, InvalidValue> {
		let invalid = || InvalidValue::new("endpoint_url");
		if raw.is_empty()
			|| raw.len() > MAX_LEN
			|| raw.chars().any(|c| c.is_whitespace() || c.is_control())
		{
			return Err(invalid());
		}
		let url = url::Url::parse(raw).map_err(|_| invalid())?;
		let acceptable = url.scheme() == "https"
			&& url.host_str().is_some()
			&& url.username().is_empty()
			&& url.password().is_none()
			&& url.fragment().is_none();
		if acceptable {
			Ok(Self(raw.to_owned()))
		} else {
			Err(invalid())
		}
	}

	pub fn as_str(&self) -> &str {
		&self.0
	}
}

/// La URL puede llevar un token en la ruta o la consulta: no se imprime.
impl fmt::Debug for DeliveryEndpoint {
	fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
		f.write_str("DeliveryEndpoint(<redacted>)")
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn accepts_an_https_url() {
		for good in ["https://fletes.co/ssf", "https://fletes.co:8443/a/b?x=1"] {
			assert_eq!(DeliveryEndpoint::parse(good).unwrap().as_str(), good);
		}
	}

	#[test]
	fn rejects_other_schemes_credentials_fragments_and_junk() {
		let long = format!("https://a.co/{}", "x".repeat(2100));
		for bad in [
			"",
			"http://fletes.co/ssf",
			"ftp://fletes.co/",
			"https://user:pw@fletes.co/",
			"https://fletes.co/#frag",
			"https://fletes.co/ con espacio",
			"fletes.co/ssf",
			"https://",
			"javascript:alert(1)",
			long.as_str(),
		] {
			assert!(DeliveryEndpoint::parse(bad).is_err(), "{bad:?}");
		}
	}

	// NFR-005: el `Debug` no revela la URL
	#[test]
	fn debug_does_not_reveal_the_url() {
		let endpoint = DeliveryEndpoint::parse("https://fletes.co/ssf?token=abc").unwrap();
		assert!(!format!("{endpoint:?}").contains("abc"));
	}
}
