//! Interpretación de las fechas de los filtros de la auditoría de cuentas
//! (`from`, `to`) y su formato de salida. Copia deliberada de la de
//! `audit-and-security` (ADR-002: cada contexto tiene la suya).

use crate::shared_kernel::Timestamp;

/// Qué extremo del rango se interpreta: una fecha sin hora cubre el día
/// completo, así que `desde` es su primer segundo y `hasta` el último.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Bound {
	Start,
	End,
}

/// `YYYY-MM-DD` (día completo, UTC) o `YYYY-MM-DDTHH:MM:SSZ` (RFC 3339 en
/// UTC, sin fracciones). Cualquier otro formato es inválido.
pub fn parse(raw: &str, bound: Bound) -> Option<Timestamp> {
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
pub fn format_rfc3339(at: Timestamp) -> String {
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

/// «31 de enero de 2027 (UTC)».
pub fn format_long_date(at: Timestamp) -> String {
	const MONTHS: [&str; 12] = [
		"enero",
		"febrero",
		"marzo",
		"abril",
		"mayo",
		"junio",
		"julio",
		"agosto",
		"septiembre",
		"octubre",
		"noviembre",
		"diciembre",
	];
	let iso = format_rfc3339(at);
	let mut parts = iso
		.split(['-', 'T'])
		.map_while(|part| part.parse::<usize>().ok());
	match (parts.next(), parts.next(), parts.next()) {
		(Some(year), Some(month @ 1..=12), Some(day)) => {
			format!("{day} de {} de {year} (UTC)", MONTHS[month - 1])
		}
		_ => iso,
	}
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
	fn a_date_covers_the_whole_day_and_a_datetime_is_exact() {
		assert_eq!(secs("2026-12-05", Bound::Start), Some(1_796_428_800));
		assert_eq!(secs("2026-12-05", Bound::End), Some(1_796_428_800 + 86_399));
		assert_eq!(
			secs("2026-12-05T01:02:03Z", Bound::Start),
			Some(1_796_428_800 + 3_723)
		);
	}

	#[test]
	fn invalid_formats_and_impossible_dates_are_rejected() {
		for bad in [
			"",
			"ayer",
			"2026-02-30",
			"2026-13-01",
			"2026-12-05T24:00:00Z",
			"2026-12-05 01:02:03Z",
			"2026-12-05T01:02:03",
			"2026-12-05T01:02:03+00:00",
			"20261205",
			"２０２６-12-05",
		] {
			assert!(parse(bad, Bound::Start).is_none(), "{bad:?}");
		}
		assert!(parse("2028-02-29", Bound::Start).is_some());
		assert!(parse("2027-02-29", Bound::Start).is_none());
	}

	#[test]
	fn the_output_format_round_trips() {
		let at = Timestamp::from_epoch_secs(1_796_432_523);
		assert_eq!(format_rfc3339(at), "2026-12-05T01:02:03Z");
		assert_eq!(parse(&format_rfc3339(at), Bound::Start), Some(at));
	}
}
