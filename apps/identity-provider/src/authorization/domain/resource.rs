//! Resource Indicators (RFC 8707) and the catalog of resource servers (BR-011).

use url::Url;

use super::{ClientId, InvalidValue, ProtocolError};

/// An absolute URI without fragment (FR-020), compared character by character.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ResourceUri(String);

impl ResourceUri {
	pub fn parse(raw: &str) -> Result<Self, InvalidValue> {
		let valid = !raw.contains('#')
			&& !raw.chars().any(|c| c.is_whitespace() || c.is_control())
			&& Url::parse(raw).is_ok();
		valid
			.then(|| Self(raw.to_owned()))
			.ok_or(InvalidValue("resource"))
	}

	pub fn as_str(&self) -> &str {
		&self.0
	}
}

/// A resource server of the catalog: its URI and its registered `client_id`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResourceServer {
	uri: ResourceUri,
	client_id: ClientId,
}

impl ResourceServer {
	pub fn new(uri: ResourceUri, client_id: ClientId) -> Self {
		Self { uri, client_id }
	}

	pub fn uri(&self) -> &ResourceUri {
		&self.uri
	}

	pub fn client_id(&self) -> &ClientId {
		&self.client_id
	}
}

/// The resources a grant is directed to: never empty, without repetitions.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResourceSet(Vec<ResourceUri>);

impl ResourceSet {
	pub fn new(uris: impl IntoIterator<Item = ResourceUri>) -> Result<Self, InvalidValue> {
		let mut set = Vec::new();
		for uri in uris {
			if !set.contains(&uri) {
				set.push(uri);
			}
		}
		if set.is_empty() {
			Err(InvalidValue("resource"))
		} else {
			Ok(Self(set))
		}
	}

	/// FR-022, FR-023: the token endpoint may narrow the authorized resources
	/// and never widen them. Without `resource` all of them stay.
	pub fn narrow(&self, requested: &[String]) -> Result<Self, ProtocolError> {
		if requested.is_empty() {
			return Ok(self.clone());
		}
		let chosen = requested
			.iter()
			.map(|raw| {
				self.0
					.iter()
					.find(|uri| uri.as_str() == raw)
					.cloned()
					.ok_or(ProtocolError::InvalidTarget)
			})
			.collect::<Result<Vec<_>, _>>()?;
		Self::new(chosen).map_err(|_| ProtocolError::InvalidTarget)
	}

	pub fn iter(&self) -> impl Iterator<Item = &ResourceUri> {
		self.0.iter()
	}

	pub fn to_strings(&self) -> Vec<String> {
		self.0.iter().map(|uri| uri.as_str().to_owned()).collect()
	}
}

/// The catalog of the configuration, with exactly one default (BR-011).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResourceCatalog {
	servers: Vec<ResourceServer>,
	default: ResourceUri,
}

impl ResourceCatalog {
	/// Fails if a URI is repeated or `default` is not one of the servers.
	pub fn new(servers: Vec<ResourceServer>, default: &ResourceUri) -> Result<Self, InvalidValue> {
		for (index, server) in servers.iter().enumerate() {
			if servers[..index].iter().any(|other| other.uri == server.uri) {
				return Err(InvalidValue("resource server catalog: repeated URI"));
			}
		}
		if !servers.iter().any(|server| &server.uri == default) {
			return Err(InvalidValue("resource server catalog: unknown default"));
		}
		Ok(Self {
			servers,
			default: default.clone(),
		})
	}

	/// FR-020, FR-021: the requested resources, or the default one without
	/// `resource`. One outside the catalog is `invalid_target`.
	pub fn resolve(&self, requested: &[String]) -> Result<ResourceSet, ProtocolError> {
		let chosen = if requested.is_empty() {
			vec![self.default.clone()]
		} else {
			requested
				.iter()
				.map(|raw| {
					self.servers
						.iter()
						.find(|server| server.uri.as_str() == raw)
						.map(|server| server.uri.clone())
						.ok_or(ProtocolError::InvalidTarget)
				})
				.collect::<Result<Vec<_>, _>>()?
		};
		ResourceSet::new(chosen).map_err(|_| ProtocolError::InvalidTarget)
	}

	/// FR-095: may this client call introspection as a resource server?
	pub fn is_resource_server(&self, client: &ClientId) -> bool {
		self.servers
			.iter()
			.any(|server| &server.client_id == client)
	}

	/// FR-096, FR-097: the URIs that belong to this resource server.
	pub fn uris_of(&self, client: &ClientId) -> Vec<&ResourceUri> {
		self.servers
			.iter()
			.filter(|server| &server.client_id == client)
			.map(|server| &server.uri)
			.collect()
	}

	pub fn servers(&self) -> &[ResourceServer] {
		&self.servers
	}

	pub fn default_uri(&self) -> &ResourceUri {
		&self.default
	}
}
