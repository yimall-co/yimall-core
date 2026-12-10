//! Configuración de un stream tal como llega del cliente (FR-038, FR-041).
//!
//! Formato (subconjunto de SSF 1.0):
//! `{"delivery": {"method": "urn:ietf:rfc:8935" | "push" | ..., "endpoint_url": "https://..."},
//!   "events_requested": ["session-revoked", ...]}`.

use serde_json::Value;

use super::stream_client_error::StreamClientError;
use crate::audit_and_security::domain::{
	Delivery, DeliveryEndpoint, DeliveryMethod, RequestedEvents, Stream,
};

/// Campos sin validar. Ausente = no enviado.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RawStreamConfig {
	pub method: Option<String>,
	pub endpoint_url: Option<String>,
	pub events_requested: Option<Vec<String>>,
}

impl RawStreamConfig {
	/// Interpreta el cuerpo JSON. Un cuerpo que no es un objeto, o un campo
	/// con otro tipo, es `invalid_request` con el nombre del campo.
	pub fn from_json(body: &[u8]) -> Result<Self, StreamClientError> {
		let value: Value =
			serde_json::from_slice(body).map_err(|_| StreamClientError::InvalidRequest("body"))?;
		let Value::Object(root) = value else {
			return Err(StreamClientError::InvalidRequest("body"));
		};
		let mut raw = Self::default();
		match root.get("delivery") {
			None | Some(Value::Null) => {}
			Some(Value::Object(delivery)) => {
				raw.method = optional_string(delivery.get("method"), "delivery.method")?;
				raw.endpoint_url =
					optional_string(delivery.get("endpoint_url"), "delivery.endpoint_url")?;
			}
			Some(_) => return Err(StreamClientError::InvalidRequest("delivery")),
		}
		raw.events_requested = match root.get("events_requested") {
			None | Some(Value::Null) => None,
			Some(Value::Array(items)) => Some(
				items
					.iter()
					.map(|item| match item {
						Value::String(text) => Ok(text.clone()),
						_ => Err(StreamClientError::InvalidRequest("events_requested")),
					})
					.collect::<Result<Vec<_>, _>>()?,
			),
			Some(_) => return Err(StreamClientError::InvalidRequest("events_requested")),
		};
		Ok(raw)
	}

	/// FR-038: crear exige método y eventos pedidos.
	pub(super) fn for_create(&self) -> Result<(Delivery, RequestedEvents), StreamClientError> {
		let method = self
			.method
			.as_deref()
			.ok_or(StreamClientError::InvalidRequest("delivery.method"))?;
		let method = DeliveryMethod::parse(method)
			.map_err(|_| StreamClientError::InvalidRequest("delivery.method"))?;
		let endpoint = self.parsed_endpoint()?;
		let events = self
			.events_requested
			.as_ref()
			.ok_or(StreamClientError::InvalidRequest("events_requested"))?;
		Ok((delivery(method, endpoint)?, requested(events)?))
	}

	/// FR-041: actualizar combina lo enviado con la configuración vigente;
	/// lo ausente se conserva. El endpoint vigente solo se conserva si el
	/// método sigue siendo push.
	pub(super) fn merged_with(
		&self,
		current: &Stream,
	) -> Result<(Delivery, RequestedEvents), StreamClientError> {
		let method = match &self.method {
			Some(raw) => DeliveryMethod::parse(raw)
				.map_err(|_| StreamClientError::InvalidRequest("delivery.method"))?,
			None => current.delivery().method(),
		};
		let endpoint = match self.parsed_endpoint()? {
			Some(endpoint) => Some(endpoint),
			None if current.delivery().method() == DeliveryMethod::Push => {
				current.delivery().endpoint().cloned()
			}
			None => None,
		};
		let events = match &self.events_requested {
			Some(events) => requested(events)?,
			None => current.requested().clone(),
		};
		Ok((delivery(method, endpoint)?, events))
	}

	fn parsed_endpoint(&self) -> Result<Option<DeliveryEndpoint>, StreamClientError> {
		self.endpoint_url
			.as_deref()
			.map(DeliveryEndpoint::parse)
			.transpose()
			.map_err(|_| StreamClientError::InvalidRequest("delivery.endpoint_url"))
	}
}

/// Campo de texto de un cuerpo JSON `{...}`. Ausente o `null` es `None`;
/// un cuerpo que no es un objeto o un campo de otro tipo es `invalid_request`.
pub(super) fn text_field(
	body: &[u8],
	field: &'static str,
) -> Result<Option<String>, StreamClientError> {
	let value: Value =
		serde_json::from_slice(body).map_err(|_| StreamClientError::InvalidRequest("body"))?;
	let Value::Object(root) = value else {
		return Err(StreamClientError::InvalidRequest("body"));
	};
	optional_string(root.get(field), field)
}

fn optional_string(
	value: Option<&Value>,
	field: &'static str,
) -> Result<Option<String>, StreamClientError> {
	match value {
		None | Some(Value::Null) => Ok(None),
		Some(Value::String(text)) => Ok(Some(text.clone())),
		Some(_) => Err(StreamClientError::InvalidRequest(field)),
	}
}

fn delivery(
	method: DeliveryMethod,
	endpoint: Option<DeliveryEndpoint>,
) -> Result<Delivery, StreamClientError> {
	Delivery::new(method, endpoint)
		.map_err(|_| StreamClientError::InvalidRequest("delivery.endpoint_url"))
}

fn requested(events: &[String]) -> Result<RequestedEvents, StreamClientError> {
	RequestedEvents::parse(events.iter().map(String::as_str))
		.map_err(|_| StreamClientError::InvalidRequest("events_requested"))
}

#[cfg(test)]
mod tests {
	use super::*;
	use crate::audit_and_security::domain::ClientId;
	use crate::shared_kernel::Timestamp;

	fn raw(json: &str) -> Result<RawStreamConfig, StreamClientError> {
		RawStreamConfig::from_json(json.as_bytes())
	}

	#[test]
	fn parses_the_documented_shape() {
		let config = raw(
			r#"{"delivery":{"method":"push","endpoint_url":"https://a.co/s"},"events_requested":["session-revoked"]}"#,
		)
		.unwrap();
		assert_eq!(config.method.as_deref(), Some("push"));
		assert_eq!(config.endpoint_url.as_deref(), Some("https://a.co/s"));
		assert_eq!(
			config.events_requested,
			Some(vec!["session-revoked".into()])
		);
		assert_eq!(raw("{}").unwrap(), RawStreamConfig::default());
	}

	#[test]
	fn a_wrong_shape_names_the_field() {
		for (body, field) in [
			("no es json", "body"),
			("[1]", "body"),
			(r#"{"delivery": 3}"#, "delivery"),
			(r#"{"delivery": {"method": 3}}"#, "delivery.method"),
			(
				r#"{"delivery": {"endpoint_url": []}}"#,
				"delivery.endpoint_url",
			),
			(r#"{"events_requested": "x"}"#, "events_requested"),
			(r#"{"events_requested": [1]}"#, "events_requested"),
		] {
			assert_eq!(
				raw(body),
				Err(StreamClientError::InvalidRequest(field)),
				"{body}"
			);
		}
	}

	// FR-038: crear exige método y eventos; push exige endpoint
	#[test]
	fn create_requires_method_events_and_a_push_endpoint() {
		let full = raw(
			r#"{"delivery":{"method":"push","endpoint_url":"https://a.co/s"},"events_requested":["account-enabled"]}"#,
		)
		.unwrap();
		assert!(full.for_create().is_ok());
		let poll = raw(r#"{"delivery":{"method":"poll"},"events_requested":["account-enabled"]}"#)
			.unwrap();
		assert!(poll.for_create().is_ok());
		for (body, field) in [
			(r#"{"events_requested":["a"]}"#, "delivery.method"),
			(
				r#"{"delivery":{"method":"push"},"events_requested":["a"]}"#,
				"delivery.endpoint_url",
			),
			(
				r#"{"delivery":{"method":"smtp"},"events_requested":["a"]}"#,
				"delivery.method",
			),
			(
				r#"{"delivery":{"method":"push","endpoint_url":"http://a.co"},"events_requested":["a"]}"#,
				"delivery.endpoint_url",
			),
			(r#"{"delivery":{"method":"poll"}}"#, "events_requested"),
			(
				r#"{"delivery":{"method":"poll"},"events_requested":[]}"#,
				"events_requested",
			),
		] {
			assert_eq!(
				raw(body).unwrap().for_create().unwrap_err(),
				StreamClientError::InvalidRequest(field),
				"{body}"
			);
		}
	}

	fn current() -> Stream {
		let config = raw(
			r#"{"delivery":{"method":"push","endpoint_url":"https://a.co/s"},"events_requested":["session-revoked"]}"#,
		)
		.unwrap();
		let (delivery, events) = config.for_create().unwrap();
		Stream::create(
			ClientId::parse("app").unwrap(),
			delivery,
			events,
			Timestamp::from_epoch_secs(1),
		)
	}

	// FR-041: lo ausente se conserva; cambiar a poll suelta el endpoint; volver
	// a push exige uno nuevo
	#[test]
	fn update_keeps_what_is_absent_and_drops_the_endpoint_for_poll() {
		let stream = current();
		let (same, events) = raw("{}").unwrap().merged_with(&stream).unwrap();
		assert_eq!(&same, stream.delivery());
		assert_eq!(&events, stream.requested());

		let (poll, _) = raw(r#"{"delivery":{"method":"poll"}}"#)
			.unwrap()
			.merged_with(&stream)
			.unwrap();
		assert_eq!(poll.method(), DeliveryMethod::Poll);
		assert!(poll.endpoint().is_none());

		let mut polled = stream.clone();
		polled.reconfigure(
			poll,
			stream.requested().clone(),
			Timestamp::from_epoch_secs(2),
		);
		assert_eq!(
			raw(r#"{"delivery":{"method":"push"}}"#)
				.unwrap()
				.merged_with(&polled)
				.unwrap_err(),
			StreamClientError::InvalidRequest("delivery.endpoint_url")
		);
		let (back, _) = raw(r#"{"delivery":{"method":"push","endpoint_url":"https://b.co/x"}}"#)
			.unwrap()
			.merged_with(&polled)
			.unwrap();
		assert_eq!(back.endpoint().unwrap().as_str(), "https://b.co/x");
	}
}
