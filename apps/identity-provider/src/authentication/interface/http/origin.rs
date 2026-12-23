//! The only origin allowed to submit state-changing requests (NFR-011,
//! decision 7). It comes from the configuration: the public URL of the
//! Identity Provider (`IDP_ISSUER`, the same one the rest of the service uses),
//! reduced to scheme, host and port.

use thiserror::Error;
use url::Url;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
#[error("the issuer is not an https URL with a host")]
pub struct InvalidOrigin;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AllowedOrigin(String);

impl AllowedOrigin {
	/// `https://idp.yimall.co/path` -> `https://idp.yimall.co`. Only `https`
	/// issuers are accepted (the service is served only over TLS, NFR-004).
	pub fn from_issuer(issuer: &str) -> Result<Self, InvalidOrigin> {
		let url = Url::parse(issuer.trim()).map_err(|_| InvalidOrigin)?;
		if url.scheme() != "https" || url.host_str().is_none() {
			return Err(InvalidOrigin);
		}
		Ok(Self(url.origin().ascii_serialization()))
	}

	/// Is the value of an `Origin` header exactly the allowed origin?
	pub fn allows(&self, header_value: &str) -> bool {
		header_value == self.0
	}

	pub fn as_str(&self) -> &str {
		&self.0
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn the_origin_is_the_scheme_host_and_port_of_the_issuer() {
		for (issuer, origin) in [
			("https://idp.yimall.co", "https://idp.yimall.co"),
			("https://idp.yimall.co/", "https://idp.yimall.co"),
			("https://IDP.yimall.co/tenant/a", "https://idp.yimall.co"),
			("https://idp.yimall.co:8443/x", "https://idp.yimall.co:8443"),
			("https://idp.yimall.co:443", "https://idp.yimall.co"),
		] {
			assert_eq!(AllowedOrigin::from_issuer(issuer).unwrap().as_str(), origin);
		}
	}

	#[test]
	fn only_https_issuers_with_a_host_are_accepted() {
		for bad in [
			"",
			"idp.yimall.co",
			"http://idp.yimall.co",
			"https://",
			"ftp://x.co",
			"data:text/plain,x",
		] {
			assert_eq!(
				AllowedOrigin::from_issuer(bad),
				Err(InvalidOrigin),
				"{bad:?}"
			);
		}
	}

	#[test]
	fn a_header_matches_only_when_it_is_exactly_the_origin() {
		let origin = AllowedOrigin::from_issuer("https://idp.yimall.co").unwrap();
		assert!(origin.allows("https://idp.yimall.co"));
		for other in [
			"",
			"null",
			"http://idp.yimall.co",
			"https://idp.yimall.co/",
			"https://idp.yimall.co:8443",
			"https://evil.example",
			"https://idp.yimall.co.evil.example",
			"HTTPS://IDP.YIMALL.CO",
		] {
			assert!(!origin.allows(other), "{other:?}");
		}
	}
}
