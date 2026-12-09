//! Interpretación de las fechas de los filtros (`desde`, `hasta`).

use crate::shared_kernel::Timestamp;

/// Qué extremo del rango se interpreta: una fecha sin hora cubre el día
/// completo, así que `desde` es su primer segundo y `hasta` el último.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Bound {
	Start,
	End,
}

/// `YYYY-MM-DD` (día completo, UTC) o `YYYY-MM-DDTHH:MM:SSZ` (RFC 3339 en
/// UTC, sin fracciones). Cualquier otro formato es inválido.
pub(super) fn parse(raw: &str, bound: Bound) -> Option<Timestamp> {
	let bytes = raw.as_bytes();
	if !bytes.is_ascii() {
		return None;
	}
	let year = digits(bytes, 0, 4)?;
	let month = digits(bytes, 5, 2)?;
	let day = digits(bytes, 8, 2)?;
	if bytes.get(4) != Some(&b'-') || bytes.get(7) != Some(&b'-') {
		return None;
	}
	if !(1..=12).contains(&month) || day < 1 || day > days_in_month(year, month) {
		return None;
	}
	let seconds_of_day = match bytes.len() {
		10 => match bound {
			Bound::Start => 0,
			Bound::End => 86_399,
		},
		20 => {
			let (hour, minute, second) = (
				digits(bytes, 11, 2)?,
				digits(bytes, 14, 2)?,
				digits(bytes, 17, 2)?,
			);
			let separators = bytes[10] == b'T' && bytes[13] == b':' && bytes[16] == b':';
			if !separators || bytes[19] != b'Z' || hour > 23 || minute > 59 || second > 59 {
				return None;
			}
			hour * 3_600 + minute * 60 + second
		}
		_ => return None,
	};
	Some(Timestamp::from_epoch_secs(
		days_from_civil(year, month, day) * 86_400 + seconds_of_day,
	))
}

/// Instante en RFC 3339 UTC, `YYYY-MM-DDTHH:MM:SSZ` (FR-075).
pub(super) fn format_rfc3339(at: Timestamp) -> String {
	let secs = at.epoch_secs();
	let (days, seconds_of_day) = (secs.div_euclid(86_400), secs.rem_euclid(86_400));
	let (year, month, day) = civil_from_days(days);
	format!(
		"{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}Z",
		seconds_of_day / 3_600,
		seconds_of_day % 3_600 / 60,
		seconds_of_day % 60
	)
}

/// Inverso de [`days_from_civil`].
fn civil_from_days(days: i64) -> (i64, i64, i64) {
	let z = days + 719_468;
	let era = z.div_euclid(146_097);
	let day_of_era = z - era * 146_097;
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
	(year, month, day)
}

/// `len` dígitos ASCII desde `start`, como número.
fn digits(bytes: &[u8], start: usize, len: usize) -> Option<i64> {
	let slice = bytes.get(start..start + len)?;
	slice.iter().try_fold(0_i64, |acc, byte| {
		byte.is_ascii_digit()
			.then(|| acc * 10 + i64::from(byte - b'0'))
	})
}

fn days_in_month(year: i64, month: i64) -> i64 {
	let leap = (year % 4 == 0 && year % 100 != 0) || year % 400 == 0;
	match month {
		2 if leap => 29,
		2 => 28,
		4 | 6 | 9 | 11 => 30,
		_ => 31,
	}
}

/// Días desde 1970-01-01 (algoritmo de calendario civil proléptico).
fn days_from_civil(year: i64, month: i64, day: i64) -> i64 {
	let y = if month <= 2 { year - 1 } else { year };
	let era = y.div_euclid(400);
	let year_of_era = y - era * 400;
	let shifted_month = (month + 9) % 12;
	let day_of_year = (153 * shifted_month + 2) / 5 + day - 1;
	let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
	era * 146_097 + day_of_era - 719_468
}

#[cfg(test)]
mod tests {
	use super::*;

	fn secs(raw: &str, bound: Bound) -> Option<i64> {
		parse(raw, bound).map(|t| t.epoch_secs())
	}

	#[test]
	fn the_epoch_and_a_known_instant() {
		assert_eq!(secs("1970-01-01", Bound::Start), Some(0));
		// 2026-12-07T10:00:00Z (instante de los escenarios Gherkin)
		assert_eq!(
			secs("2026-12-07T10:00:00Z", Bound::Start),
			Some(1_796_637_600)
		);
	}

	#[test]
	fn a_plain_date_covers_the_whole_day() {
		assert_eq!(secs("2026-12-07", Bound::Start), Some(1_796_601_600));
		assert_eq!(secs("2026-12-07", Bound::End), Some(1_796_601_600 + 86_399));
		// con hora explícita el extremo no cambia el instante
		assert_eq!(
			secs("2026-12-07T10:00:00Z", Bound::End),
			secs("2026-12-07T10:00:00Z", Bound::Start)
		);
	}

	// FR-075: RFC 3339 en UTC, inverso exacto del análisis
	#[test]
	fn rfc3339_formatting_inverts_parsing() {
		let fmt = |secs: i64| format_rfc3339(Timestamp::from_epoch_secs(secs));
		assert_eq!(fmt(0), "1970-01-01T00:00:00Z");
		assert_eq!(fmt(1_796_637_600), "2026-12-07T10:00:00Z");
		assert_eq!(fmt(1_796_638_500), "2026-12-07T10:15:00Z");
		assert_eq!(fmt(951_782_400), "2000-02-29T00:00:00Z");
		assert_eq!(fmt(-1), "1969-12-31T23:59:59Z");
		for secs in [
			0,
			59,
			86_399,
			951_782_400 + 3_661,
			1_796_637_600,
			4_102_444_799,
		] {
			let text = fmt(secs);
			assert_eq!(
				secs,
				parse(&text, Bound::Start).unwrap().epoch_secs(),
				"{text}"
			);
		}
	}

	#[test]
	fn leap_days_are_honored() {
		assert!(parse("2028-02-29", Bound::Start).is_some());
		assert!(parse("2000-02-29", Bound::Start).is_some());
		assert!(parse("2026-02-29", Bound::Start).is_none());
		assert!(parse("1900-02-29", Bound::Start).is_none());
	}

	#[test]
	fn anything_else_is_invalid() {
		for bad in [
			"",
			"ayer",
			"2026-13-01",
			"2026-00-10",
			"2026-12-32",
			"2026-04-31",
			"2026-12-07T24:00:00Z",
			"2026-12-07T10:60:00Z",
			"2026-12-07T10:00:60Z",
			"2026-12-07T10:00:00",
			"2026-12-07T10:00:00+00:00",
			"2026-12-07 10:00:00Z",
			"2026-12-07T10:00:00.5Z",
			"26-12-07",
			"2026/12/07",
			"2026-12-0\u{e9}",
		] {
			assert!(parse(bad, Bound::Start).is_none(), "{bad:?}");
		}
	}
}
