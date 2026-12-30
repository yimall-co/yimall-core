//! What the handlers read from a request.

use std::net::SocketAddr;

use axum::extract::ConnectInfo;
use axum::http::request::Parts;
use axum::http::{HeaderMap, header};

use crate::consent_and_grants::application::ports::PresentedCookies;
use crate::consent_and_grants::domain::{RequestContext, UserAgent};

/// The address of the connection and the `User-Agent`, for the audit trail.
pub(super) fn context(parts: &Parts) -> RequestContext {
	RequestContext {
		ip: parts
			.extensions
			.get::<ConnectInfo<SocketAddr>>()
			.map(|ConnectInfo(address)| address.ip().to_canonical()),
		user_agent: parts
			.headers
			.get(header::USER_AGENT)
			.and_then(|value| value.to_str().ok())
			.and_then(UserAgent::new),
	}
}

/// The `Authorization` header. More than one authenticates nobody.
pub(super) fn authorization(headers: &HeaderMap) -> Option<&str> {
	let mut values = headers.get_all(header::AUTHORIZATION).iter();
	match (values.next(), values.next()) {
		(Some(only), None) => only.to_str().ok(),
		_ => None,
	}
}

pub(super) fn cookies(headers: &HeaderMap) -> PresentedCookies {
	PresentedCookies(
		headers
			.get_all(header::COOKIE)
			.iter()
			.filter_map(|value| value.to_str().ok())
			.flat_map(|line| line.split(';'))
			.filter_map(|pair| pair.trim().split_once('='))
			.map(|(name, value)| (name.to_owned(), value.to_owned()))
			.collect(),
	)
}
