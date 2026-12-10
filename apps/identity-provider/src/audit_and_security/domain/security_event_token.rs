//! SET (Security Event Token, RFC 8417) que este transmisor emite a un
//! stream (FR-049, FR-050, FR-045; BR-014).
//!
//! El agregado solo construye los **claims**; la firma RS256 la pide la capa
//! de aplicación a `key-management` (puerto `SetSigner`). La cabecera `typ`
//! es [`SET_TYP`].

use std::fmt;

use serde_json::{Map, Value, json};

use super::{ClientId, InvalidValue, SignalType, Subject};
use crate::outbox::EventId;
use crate::shared_kernel::{DomainError, Timestamp};

/// `typ` de la cabecera del JWS de un SET (RFC 8417, sección 2.3).
pub const SET_TYP: &str = "secevent+jwt";

/// URI del evento de verificación de SSF 1.0 (FR-045).
pub const VERIFICATION_EVENT_URI: &str =
	"https://schemas.openid.net/secevent/ssf/event-type/verification";

const MAX_JTI_LEN: usize = 128;

/// Identificador único de un SET (`jti`, RFC 7519).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Jti(String);

impl Jti {
	/// Identificador nuevo (UUID v4 del CSPRNG del sistema).
	pub fn generate() -> Result<Self, DomainError> {
		Ok(Self(EventId::generate()?.as_str().to_owned()))
	}

	pub fn parse(raw: &str) -> Result<Self, InvalidValue> {
		let valid = !raw.is_empty()
			&& raw.len() <= MAX_JTI_LEN
			&& raw.chars().all(|c| !c.is_whitespace() && !c.is_control());
		if valid {
			Ok(Self(raw.to_owned()))
		} else {
			Err(InvalidValue::new("jti"))
		}
	}

	pub fn as_str(&self) -> &str {
		&self.0
	}
}

/// Datos comunes de todo SET: quién lo emite, su `jti`, el destinatario y el
/// instante de emisión.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SetEnvelope<'a> {
	pub issuer: &'a str,
	pub jti: Jti,
	pub audience: ClientId,
	pub issued_at: Timestamp,
}

/// SET listo para firmar: claims `iss`, `iat`, `jti`, `aud` y `events`
/// (FR-049).
#[derive(Clone, PartialEq)]
pub struct SecurityEventToken {
	issuer: String,
	jti: Jti,
	audience: ClientId,
	issued_at: Timestamp,
	event_uri: &'static str,
	event: Map<String, Value>,
}

impl SecurityEventToken {
	/// SET de una señal para `subject`, destinado a `audience`. El sujeto va
	/// en formato `iss_sub` con el `issuer` del Identity Provider (FR-050,
	/// RFC 9493). `properties` son los campos propios del evento (p. ej.
	/// `credential_type`); `event_timestamp` es el instante del hecho.
	pub fn signal(
		envelope: SetEnvelope<'_>,
		signal: SignalType,
		subject: &Subject,
		event_timestamp: Timestamp,
		properties: &[(&str, &str)],
	) -> Result<Self, InvalidValue> {
		let issuer = non_empty_issuer(envelope.issuer)?;
		let mut event = Map::new();
		event.insert(
			"subject".to_owned(),
			json!({"format": "iss_sub", "iss": issuer, "sub": subject.as_str()}),
		);
		event.insert(
			"event_timestamp".to_owned(),
			event_timestamp.epoch_secs().into(),
		);
		for (key, value) in properties {
			event.insert((*key).to_owned(), (*value).into());
		}
		Ok(Self {
			issuer,
			jti: envelope.jti,
			audience: envelope.audience,
			issued_at: envelope.issued_at,
			event_uri: signal.uri(),
			event,
		})
	}

	/// SET de verificación con el `state` pedido por el cliente (FR-045).
	pub fn verification(envelope: SetEnvelope<'_>, state: &str) -> Result<Self, InvalidValue> {
		let issuer = non_empty_issuer(envelope.issuer)?;
		let mut event = Map::new();
		event.insert("state".to_owned(), state.into());
		Ok(Self {
			issuer,
			jti: envelope.jti,
			audience: envelope.audience,
			issued_at: envelope.issued_at,
			event_uri: VERIFICATION_EVENT_URI,
			event,
		})
	}

	/// Claims serializados (JSON compacto): lo que se firma.
	pub fn claims_json(&self) -> String {
		json!({
			"iss": self.issuer,
			"iat": self.issued_at.epoch_secs(),
			"jti": self.jti.as_str(),
			"aud": self.audience.as_str(),
			"events": {self.event_uri: Value::Object(self.event.clone())},
		})
		.to_string()
	}

	pub fn jti(&self) -> &Jti {
		&self.jti
	}

	pub fn audience(&self) -> &ClientId {
		&self.audience
	}

	pub fn issued_at(&self) -> Timestamp {
		self.issued_at
	}

	/// URI del único evento del SET.
	pub fn event_uri(&self) -> &'static str {
		self.event_uri
	}
}

fn non_empty_issuer(issuer: &str) -> Result<String, InvalidValue> {
	if issuer.is_empty() {
		Err(InvalidValue::new("issuer"))
	} else {
		Ok(issuer.to_owned())
	}
}

// Sin el sujeto ni el `state`: puede ser un dato personal.
impl fmt::Debug for SecurityEventToken {
	fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
		f.debug_struct("SecurityEventToken")
			.field("jti", &self.jti)
			.field("audience", &self.audience)
			.field("event_uri", &self.event_uri)
			.field("claims", &"<redacted>")
			.finish()
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	const SUB: &str = "7f3c2a10-1b2c-4d3e-8f4a-5b6c7d8e9f00";

	fn jti(n: u8) -> Jti {
		Jti::parse(&format!("jti-{n}")).unwrap()
	}

	fn envelope(issuer: &str, jti: Jti, at: i64) -> SetEnvelope<'_> {
		SetEnvelope {
			issuer,
			jti,
			audience: ClientId::parse("app-fletes").unwrap(),
			issued_at: Timestamp::from_epoch_secs(at),
		}
	}

	fn token() -> SecurityEventToken {
		SecurityEventToken::signal(
			envelope("https://idp.yimall.co", jti(1), 1_800_000_100),
			SignalType::CredentialChange,
			&Subject::parse(SUB).unwrap(),
			Timestamp::from_epoch_secs(1_800_000_000),
			&[("credential_type", "password"), ("change_type", "update")],
		)
		.unwrap()
	}

	fn claims(token: &SecurityEventToken) -> Value {
		serde_json::from_str(&token.claims_json()).unwrap()
	}

	// FR-049: iss, iat, jti, aud igual al client_id y events
	#[test]
	fn fr049_carries_iss_iat_jti_aud_and_events() {
		let claims = claims(&token());
		assert_eq!(claims["iss"], "https://idp.yimall.co");
		assert_eq!(claims["iat"], 1_800_000_100);
		assert_eq!(claims["jti"], "jti-1");
		assert_eq!(claims["aud"], "app-fletes");
		let events = claims["events"].as_object().unwrap();
		assert_eq!(events.len(), 1);
		assert!(
			events.contains_key(
				"https://schemas.openid.net/secevent/caep/event-type/credential-change"
			)
		);
	}

	// FR-050, RFC 9493: sujeto iss_sub con el issuer y el sub
	#[test]
	fn fr050_identifies_the_user_with_the_iss_sub_format() {
		let claims = claims(&token());
		let event = &claims["events"]["https://schemas.openid.net/secevent/caep/event-type/credential-change"];
		assert_eq!(
			event["subject"],
			json!({"format": "iss_sub", "iss": "https://idp.yimall.co", "sub": SUB})
		);
		assert_eq!(event["event_timestamp"], 1_800_000_000);
	}

	// FR-078: los campos propios del evento viajan en el evento
	#[test]
	fn fr078_event_properties_are_inside_the_event() {
		let claims = claims(&token());
		let event = &claims["events"]["https://schemas.openid.net/secevent/caep/event-type/credential-change"];
		assert_eq!(event["credential_type"], "password");
		assert_eq!(event["change_type"], "update");
	}

	// FR-045: el SET de verificación lleva el state y ningún sujeto
	#[test]
	fn fr045_verification_carries_the_state_and_no_subject() {
		let token = SecurityEventToken::verification(
			envelope("https://idp.yimall.co", jti(2), 5),
			"abc-123",
		)
		.unwrap();
		let claims = claims(&token);
		let event = &claims["events"][VERIFICATION_EVENT_URI];
		assert_eq!(event["state"], "abc-123");
		assert!(event.get("subject").is_none());
		assert_eq!(token.event_uri(), VERIFICATION_EVENT_URI);
	}

	#[test]
	fn an_empty_issuer_is_rejected() {
		let result = SecurityEventToken::verification(envelope("", jti(3), 0), "s");
		assert!(result.is_err());
	}

	// Un jti generado es distinto cada vez; uno malformado se rechaza
	#[test]
	fn generated_jtis_are_unique_and_malformed_ones_rejected() {
		assert_ne!(Jti::generate().unwrap(), Jti::generate().unwrap());
		for bad in ["", "a b", "a\u{0}b", &"x".repeat(129)] {
			assert!(Jti::parse(bad).is_err(), "{bad:?}");
		}
	}

	// NFR-005: el Debug no vuelca los claims
	#[test]
	fn debug_does_not_reveal_the_claims() {
		let debug = format!("{:?}", token());
		assert!(!debug.contains(SUB));
		assert!(debug.contains("<redacted>"));
	}

	#[test]
	fn the_typ_is_the_one_of_rfc8417() {
		assert_eq!(SET_TYP, "secevent+jwt");
	}
}
