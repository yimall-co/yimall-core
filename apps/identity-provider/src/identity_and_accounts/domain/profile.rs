//! Perfil de la cuenta (sección 12, US-004). Valida y agrupa los datos de
//! entrada de las altas y ediciones.

use std::fmt;

use super::alias::Alias;
use super::birth_date::{BirthDate, CalendarDate};
use super::email::Email;
use super::error::{FieldIssue, FieldRule, ProfileField, ProfileValidationError};
use super::person_name::PersonName;
use super::phone::Phone;

/// Datos del perfil tal como llegan del formulario o de la API, sin validar.
#[derive(Clone, Default)]
pub struct RawProfile {
	pub email: String,
	pub given_name: String,
	pub family_name: String,
	/// `AAAA-MM-DD`.
	pub birth_date: String,
	/// Opcional (BR-002): vacío o ausente es «sin alias».
	pub alias: Option<String>,
	/// Opcional (BR-002, BR-016): vacío o ausente es «sin teléfono».
	pub phone: Option<String>,
}

/// Datos personales: no se imprimen (NFR-008).
impl fmt::Debug for RawProfile {
	fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
		f.write_str("RawProfile { <redacted> }")
	}
}

/// Perfil válido de una persona mayor de edad.
#[derive(Clone, PartialEq, Eq)]
pub struct Profile {
	email: Email,
	given_name: PersonName,
	family_name: PersonName,
	birth_date: BirthDate,
	alias: Option<Alias>,
	phone: Option<Phone>,
}

impl Profile {
	/// Constructor de negocio (altas y ediciones): valida todos los campos y
	/// la edad mínima en `today`, y devuelve **cada** campo inválido
	/// (FR-014, FR-015).
	pub fn validate(raw: &RawProfile, today: CalendarDate) -> Result<Self, ProfileValidationError> {
		let mut issues = Vec::new();
		let email = keep(ProfileField::Email, Email::parse(&raw.email), &mut issues);
		let given_name = keep(
			ProfileField::GivenName,
			PersonName::parse(&raw.given_name),
			&mut issues,
		);
		let family_name = keep(
			ProfileField::FamilyName,
			PersonName::parse(&raw.family_name),
			&mut issues,
		);
		let birth_date = keep(
			ProfileField::BirthDate,
			BirthDate::parse(&raw.birth_date).and_then(|date| {
				if date.is_adult_on(today) {
					Ok(date)
				} else {
					Err(FieldRule::Underage)
				}
			}),
			&mut issues,
		);
		let alias = keep_optional(
			ProfileField::Alias,
			raw.alias.as_deref(),
			Alias::parse,
			&mut issues,
		);
		let phone = keep_optional(
			ProfileField::Phone,
			raw.phone.as_deref(),
			Phone::parse,
			&mut issues,
		);
		match (email, given_name, family_name, birth_date) {
			(Some(email), Some(given_name), Some(family_name), Some(birth_date))
				if issues.is_empty() =>
			{
				Ok(Self {
					email,
					given_name,
					family_name,
					birth_date,
					alias: alias.flatten(),
					phone: phone.flatten(),
				})
			}
			_ => Err(ProfileValidationError::new(issues)),
		}
	}

	/// Rehidratación desde persistencia: reúne valores ya validados sin
	/// reaplicar la edad mínima ni ninguna política vigente, para no
	/// invalidar registros históricos.
	pub fn restore(
		email: Email,
		given_name: PersonName,
		family_name: PersonName,
		birth_date: BirthDate,
		alias: Option<Alias>,
		phone: Option<Phone>,
	) -> Self {
		Self {
			email,
			given_name,
			family_name,
			birth_date,
			alias,
			phone,
		}
	}

	/// El mismo perfil con otro correo, ya verificado.
	pub fn with_email(&self, email: Email) -> Self {
		Self {
			email,
			..self.clone()
		}
	}

	pub fn email(&self) -> &Email {
		&self.email
	}

	pub fn given_name(&self) -> &PersonName {
		&self.given_name
	}

	pub fn family_name(&self) -> &PersonName {
		&self.family_name
	}

	pub fn birth_date(&self) -> BirthDate {
		self.birth_date
	}

	pub fn alias(&self) -> Option<&Alias> {
		self.alias.as_ref()
	}

	pub fn phone(&self) -> Option<&Phone> {
		self.phone.as_ref()
	}
}

/// Datos personales: no se imprimen (NFR-008).
impl fmt::Debug for Profile {
	fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
		f.write_str("Profile { <redacted> }")
	}
}

fn keep<T>(
	field: ProfileField,
	result: Result<T, FieldRule>,
	issues: &mut Vec<FieldIssue>,
) -> Option<T> {
	match result {
		Ok(value) => Some(value),
		Err(rule) => {
			issues.push(FieldIssue { field, rule });
			None
		}
	}
}

/// Campo opcional: ausente o en blanco es «sin dato»; presente se valida.
/// El resultado externo es `None` si hubo un error (ya anotado).
fn keep_optional<T>(
	field: ProfileField,
	raw: Option<&str>,
	parse: fn(&str) -> Result<T, FieldRule>,
	issues: &mut Vec<FieldIssue>,
) -> Option<Option<T>> {
	match raw.map(str::trim).filter(|value| !value.is_empty()) {
		None => Some(None),
		Some(value) => keep(field, parse(value), issues).map(Some),
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	fn today() -> CalendarDate {
		CalendarDate::parse("2026-12-02").unwrap()
	}

	fn valid() -> RawProfile {
		RawProfile {
			email: "Ana@Yimall.co".into(),
			given_name: "Ana".into(),
			family_name: "Gómez".into(),
			birth_date: "2008-12-02".into(),
			alias: Some("ana.gomez".into()),
			phone: Some("+573001234567".into()),
		}
	}

	#[test]
	fn a_valid_profile_is_built_with_normalized_values() {
		let profile = Profile::validate(&valid(), today()).unwrap();
		assert_eq!(profile.email().as_str(), "ana@yimall.co");
		assert_eq!(profile.alias().unwrap().as_str(), "ana.gomez");
		assert_eq!(profile.phone().unwrap().as_str(), "+573001234567");
		assert_eq!(profile.birth_date().date().to_iso(), "2008-12-02");
	}

	// BR-002: alias y teléfono son opcionales; en blanco equivale a ausente
	#[test]
	fn optional_fields_may_be_absent_or_blank() {
		let mut raw = valid();
		raw.alias = None;
		raw.phone = Some("  ".into());
		let profile = Profile::validate(&raw, today()).unwrap();
		assert!(profile.alias().is_none() && profile.phone().is_none());
	}

	// FR-014: cada campo inválido se indica
	#[test]
	fn every_invalid_field_is_reported_at_once() {
		let raw = RawProfile {
			email: "ana.yimall.co".into(),
			given_name: String::new(),
			family_name: "a".repeat(101),
			birth_date: "2008-12-03".into(),
			alias: Some("ab".into()),
			phone: Some("3001234567".into()),
		};
		let error = Profile::validate(&raw, today()).unwrap_err();
		for field in [
			ProfileField::Email,
			ProfileField::GivenName,
			ProfileField::FamilyName,
			ProfileField::BirthDate,
			ProfileField::Alias,
			ProfileField::Phone,
		] {
			assert!(error.has(field), "{field:?}");
		}
		assert_eq!(error.issues().len(), 6);
	}

	// FR-015, BR-008
	#[test]
	fn an_underage_holder_is_rejected_with_the_underage_rule() {
		let mut raw = valid();
		raw.birth_date = "2008-12-03".into();
		let error = Profile::validate(&raw, today()).unwrap_err();
		assert_eq!(
			error.issues(),
			&[FieldIssue {
				field: ProfileField::BirthDate,
				rule: FieldRule::Underage
			}]
		);
	}

	// US-004: el teléfono repetido es válido (BR-016): el dominio no lo
	// restringe
	#[test]
	fn the_same_phone_is_valid_for_different_profiles() {
		assert!(Profile::validate(&valid(), today()).is_ok());
		assert!(Profile::validate(&valid(), today()).is_ok());
	}

	// Rehidratar no reaplica la edad mínima
	#[test]
	fn restore_does_not_reapply_the_age_policy() {
		let young = BirthDate::parse("2020-01-01").unwrap();
		let profile = Profile::restore(
			Email::parse("a@yimall.co").unwrap(),
			PersonName::parse("A").unwrap(),
			PersonName::parse("B").unwrap(),
			young,
			None,
			None,
		);
		assert_eq!(profile.birth_date(), young);
	}

	#[test]
	fn debug_does_not_print_personal_data() {
		let profile = Profile::validate(&valid(), today()).unwrap();
		let shown = format!("{profile:?} {:?}", valid());
		assert!(
			!shown.contains("yimall") && !shown.contains("Ana"),
			"{shown}"
		);
	}
}
