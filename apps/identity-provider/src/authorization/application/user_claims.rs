//! The claims of the user that a token or userinfo may carry (FR-079, FR-085).

use serde_json::{Value, json};

use super::ports::ProfileClaims;

/// The value the account has for a standard claim; `None` for one it lacks or
/// that is never delivered (the phone), and for any protocol claim.
pub fn user_claim(profile: &ProfileClaims, name: &str) -> Option<Value> {
	let text = |value: &str| (!value.is_empty()).then(|| json!(value));
	match name {
		"email" => text(&profile.email),
		"email_verified" => Some(json!(profile.email_verified)),
		"name" => text(&profile.name),
		"given_name" => text(&profile.given_name),
		"family_name" => text(&profile.family_name),
		"birthdate" => text(&profile.birthdate),
		"preferred_username" => profile.preferred_username.as_deref().and_then(text),
		"updated_at" => Some(json!(profile.updated_at.epoch_secs())),
		_ => None,
	}
}
