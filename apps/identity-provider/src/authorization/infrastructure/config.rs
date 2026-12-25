//! Catalog of resource servers from the configuration (BR-011): changing it
//! needs a deployment.
//!
//! - `IDP_AUTHZ_RESOURCE_SERVERS`: `client_id=uri,client_id=uri`.
//! - `IDP_AUTHZ_DEFAULT_RESOURCE_SERVER`: the URI of the default one, so there
//!   is exactly one.

use thiserror::Error;

use crate::authorization::domain::{ClientId, ResourceCatalog, ResourceServer, ResourceUri};

pub const RESOURCE_SERVERS_VAR: &str = "IDP_AUTHZ_RESOURCE_SERVERS";
pub const DEFAULT_RESOURCE_SERVER_VAR: &str = "IDP_AUTHZ_DEFAULT_RESOURCE_SERVER";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum ResourceCatalogConfigError {
	#[error("IDP_AUTHZ_RESOURCE_SERVERS must be a list of client_id=uri")]
	InvalidList,
	#[error("IDP_AUTHZ_DEFAULT_RESOURCE_SERVER must be one of the listed URIs")]
	InvalidDefault,
}

/// `None` when neither variable is set: the context cannot issue anything and
/// the composition root must not enable it. A partial or invalid
/// configuration is an error.
pub fn resource_catalog_from(
	lookup: impl Fn(&str) -> Option<String>,
) -> Result<Option<ResourceCatalog>, ResourceCatalogConfigError> {
	let read = |name| lookup(name).filter(|value: &String| !value.trim().is_empty());
	let (list, default) = match (
		read(RESOURCE_SERVERS_VAR),
		read(DEFAULT_RESOURCE_SERVER_VAR),
	) {
		(None, None) => return Ok(None),
		(Some(list), Some(default)) => (list, default),
		(None, Some(_)) => return Err(ResourceCatalogConfigError::InvalidList),
		(Some(_), None) => return Err(ResourceCatalogConfigError::InvalidDefault),
	};
	let servers = list
		.split(',')
		.map(|entry| {
			let (client_id, uri) = entry.trim().split_once('=')?;
			Some(ResourceServer::new(
				ResourceUri::parse(uri).ok()?,
				ClientId::parse(client_id).ok()?,
			))
		})
		.collect::<Option<Vec<_>>>()
		.ok_or(ResourceCatalogConfigError::InvalidList)?;
	let default = ResourceUri::parse(default.trim())
		.map_err(|_| ResourceCatalogConfigError::InvalidDefault)?;
	ResourceCatalog::new(servers, &default)
		.map(Some)
		.map_err(|_| ResourceCatalogConfigError::InvalidDefault)
}
