//! Fecha de nacimiento y calendario (BR-002, BR-008, FR-015).

use super::error::FieldRule;
use crate::shared_kernel::Timestamp;

/// Edad mínima del titular (BR-008).
pub const MINIMUM_AGE_YEARS: i32 = 18;

/// Fecha del calendario gregoriano (UTC), sin hora.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct CalendarDate {
	year: i32,
	month: u8,
	day: u8,
}

impl CalendarDate {
	/// `None` si el día no existe en ese mes (incluye el 29 de febrero de un
	/// año no bisiesto).
	pub fn new(year: i32, month: u8, day: u8) -> Option<Self> {
		(day >= 1 && day <= days_in_month(year, month)?).then_some(Self { year, month, day })
	}

	/// Formato estricto `AAAA-MM-DD`.
	pub fn parse(raw: &str) -> Option<Self> {
		let bytes = raw.as_bytes();
		let shape_ok = bytes.len() == 10
			&& bytes[4] == b'-'
			&& bytes[7] == b'-'
			&& bytes
				.iter()
				.enumerate()
				.all(|(i, b)| i == 4 || i == 7 || b.is_ascii_digit());
		if !shape_ok {
			return None;
		}
		let year: i32 = raw[0..4].parse().ok()?;
		let month: u8 = raw[5..7].parse().ok()?;
		let day: u8 = raw[8..10].parse().ok()?;
		(year >= 1).then_some(())?;
		Self::new(year, month, day)
	}

	/// Fecha UTC de un instante (algoritmo de días civiles de H. Hinnant).
	pub fn from_timestamp(at: Timestamp) -> Self {
		let z = at.epoch_secs().div_euclid(86_400) + 719_468;
		let era = z.div_euclid(146_097);
		let day_of_era = z.rem_euclid(146_097);
		let year_of_era =
			(day_of_era - day_of_era / 1_460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
		let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
		let shifted_month = (5 * day_of_year + 2) / 153;
		let day = day_of_year - (153 * shifted_month + 2) / 5 + 1;
		let month = if shifted_month < 10 {
			shifted_month + 3
		} else {
			shifted_month - 9
		};
		let year = year_of_era + era * 400 + i64::from(month <= 2);
		Self {
			year: i32::try_from(year).unwrap_or(i32::MAX),
			month: u8::try_from(month).unwrap_or(1),
			day: u8::try_from(day).unwrap_or(1),
		}
	}

	pub fn year(&self) -> i32 {
		self.year
	}

	pub fn month(&self) -> u8 {
		self.month
	}

	pub fn day(&self) -> u8 {
		self.day
	}

	/// `AAAA-MM-DD`.
	pub fn to_iso(self) -> String {
		format!("{:04}-{:02}-{:02}", self.year, self.month, self.day)
	}
}

fn is_leap(year: i32) -> bool {
	(year % 4 == 0 && year % 100 != 0) || year % 400 == 0
}

fn days_in_month(year: i32, month: u8) -> Option<u8> {
	Some(match month {
		1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
		4 | 6 | 9 | 11 => 30,
		2 if is_leap(year) => 29,
		2 => 28,
		_ => return None,
	})
}

/// Fecha de nacimiento del titular.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BirthDate(CalendarDate);

impl BirthDate {
	/// Valida el formato y que la fecha exista. **No** aplica la edad mínima:
	/// la regla vigente se aplica al crear o editar (`Profile::validate`) y
	/// no al rehidratar registros históricos.
	pub fn parse(raw: &str) -> Result<Self, FieldRule> {
		let trimmed = raw.trim();
		if trimmed.is_empty() {
			return Err(FieldRule::Required);
		}
		CalendarDate::parse(trimmed)
			.map(Self)
			.ok_or(FieldRule::InvalidFormat)
	}

	pub fn date(&self) -> CalendarDate {
		self.0
	}

	/// Años cumplidos en `today`. El cumpleaños de quien nació un 29 de
	/// febrero se cumple el 1 de marzo en los años no bisiestos.
	pub fn age_on(&self, today: CalendarDate) -> i32 {
		let birthday_passed = (today.month, today.day) >= (self.0.month, self.0.day);
		today.year - self.0.year - i32::from(!birthday_passed)
	}

	/// BR-008: 18 años cumplidos.
	pub fn is_adult_on(&self, today: CalendarDate) -> bool {
		self.age_on(today) >= MINIMUM_AGE_YEARS
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	fn date(raw: &str) -> CalendarDate {
		CalendarDate::parse(raw).unwrap()
	}

	// US-004 (hoy es 2026-12-02): nacer el 2008-12-02 cumple los 18 hoy
	#[test]
	fn turning_eighteen_today_is_adult_and_tomorrow_is_not() {
		let today = date("2026-12-02");
		assert!(BirthDate::parse("2008-12-02").unwrap().is_adult_on(today));
		assert!(!BirthDate::parse("2008-12-03").unwrap().is_adult_on(today));
		assert!(BirthDate::parse("2008-12-01").unwrap().is_adult_on(today));
	}

	#[test]
	fn a_leap_day_birthday_is_reached_on_march_first_in_common_years() {
		let birth = BirthDate::parse("2008-02-29").unwrap();
		assert!(!birth.is_adult_on(date("2026-02-28")));
		assert!(birth.is_adult_on(date("2026-03-01")));
	}

	#[test]
	fn impossible_dates_and_formats_are_rejected() {
		for bad in [
			"2009-02-29",
			"2008-13-01",
			"2008-00-10",
			"2008-04-31",
			"02/12/2008",
			"2008-1-2",
			"2008-12-02T00:00",
			"0000-01-01",
			"abcd-ef-gh",
		] {
			assert_eq!(
				BirthDate::parse(bad),
				Err(FieldRule::InvalidFormat),
				"{bad}"
			);
		}
		assert_eq!(BirthDate::parse(""), Err(FieldRule::Required));
		assert!(BirthDate::parse("2008-02-29").is_ok());
	}

	#[test]
	fn the_calendar_date_of_an_instant_is_computed_in_utc() {
		let cases = [
			(0, "1970-01-01"),
			(951_782_400, "2000-02-29"),
			(1_764_633_599, "2025-12-01"),
			(1_764_633_600, "2025-12-02"),
			(-1, "1969-12-31"),
			(1_798_761_599, "2026-12-31"),
		];
		for (secs, expected) in cases {
			let got = CalendarDate::from_timestamp(Timestamp::from_epoch_secs(secs));
			assert_eq!(got.to_iso(), expected, "{secs}");
		}
	}
}
