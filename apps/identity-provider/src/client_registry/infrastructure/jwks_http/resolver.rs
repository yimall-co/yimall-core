//! Resolver de nombres de `ureq` que descarta destinos no públicos.

use std::io;

use ureq::Error;
use ureq::config::Config;
use ureq::http::Uri;
use ureq::unversioned::resolver::{DefaultResolver, ResolvedSocketAddrs, Resolver};
use ureq::unversioned::transport::NextTimeout;

use super::address_policy::is_forbidden_address;

/// Resuelve con el resolver por defecto y rechaza el destino si **alguna**
/// dirección resuelta está prohibida. Como `ureq` conecta a las direcciones
/// que devuelve este resolver, la comprobación y la conexión usan la misma
/// IP (sin ventana de TOCTOU).
#[derive(Debug)]
pub(super) struct FilteringResolver {
	inner: DefaultResolver,
	allow_private_addresses: bool,
}

impl FilteringResolver {
	pub(super) fn new(allow_private_addresses: bool) -> Self {
		Self {
			inner: DefaultResolver::default(),
			allow_private_addresses,
		}
	}
}

impl Resolver for FilteringResolver {
	fn resolve(
		&self,
		uri: &Uri,
		config: &Config,
		timeout: NextTimeout,
	) -> Result<ResolvedSocketAddrs, Error> {
		let resolved = self.inner.resolve(uri, config, timeout)?;
		if !self.allow_private_addresses
			&& resolved
				.iter()
				.any(|address| is_forbidden_address(address.ip()))
		{
			return Err(Error::Io(io::Error::new(
				io::ErrorKind::PermissionDenied,
				"destino en una dirección no pública",
			)));
		}
		Ok(resolved)
	}
}
