//! Tipos de detección, sus umbrales y ventanas fijos (BR-004, BR-005) y los
//! valores de `type` del webhook (FR-074).

use super::InvalidValue;
use crate::shared_kernel::Timestamp;

/// Ventana de «una IP, muchas cuentas» (FR-009): 15 minutos.
pub const IP_MANY_ACCOUNTS_WINDOW_SECS: i64 = 15 * 60;
/// Ventana de «muchas IP, una cuenta» (FR-011): 60 minutos.
pub const ACCOUNT_MANY_IPS_WINDOW_SECS: i64 = 60 * 60;

/// Umbral de una detección de ventana: al menos `min_failures` fallos contra
/// al menos `min_distinct` elementos distintos (cuentas o IP).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Threshold {
	pub min_failures: u32,
	pub min_distinct: u32,
}

impl Threshold {
	/// ¿Lo cumplen los conteos observados? Ambos mínimos son inclusivos.
	pub fn is_met_by(&self, failures: u64, distinct: u64) -> bool {
		failures >= u64::from(self.min_failures) && distinct >= u64::from(self.min_distinct)
	}
}

/// Las cuatro detecciones del MVP (BR-004). Valores fijos, no configurables.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DetectionType {
	/// «Una IP, muchas cuentas» (FR-009): sujeto, la IP.
	IpManyAccounts,
	/// «Muchas IP, una cuenta» (FR-011): sujeto, el `sub`.
	AccountManyIps,
	/// «Reuso de credenciales» (FR-012): sujeto, el `client_id`.
	CredentialReuse,
	/// «Fallos operativos» (FR-013): sujeto, el `kid`.
	OperationalFailure,
}

impl DetectionType {
	pub const ALL: [DetectionType; 4] = [
		Self::IpManyAccounts,
		Self::AccountManyIps,
		Self::CredentialReuse,
		Self::OperationalFailure,
	];

	/// Nombre estable para la API y la persistencia. Los tres primeros
	/// coinciden con el `type` del webhook (FR-074); el cuarto se divide allí
	/// en dos valores (ver [`WebhookAlertType`]).
	pub fn as_str(&self) -> &'static str {
		match self {
			Self::IpManyAccounts => "ip_many_accounts",
			Self::AccountManyIps => "account_many_ips",
			Self::CredentialReuse => "credential_reuse",
			Self::OperationalFailure => "operational_failure",
		}
	}

	pub fn parse(raw: &str) -> Result<Self, InvalidValue> {
		Self::ALL
			.into_iter()
			.find(|kind| kind.as_str() == raw)
			.ok_or_else(|| InvalidValue::new("detection_type"))
	}

	/// Umbral fijo; `None` en las detecciones por hecho (3 y 4 de BR-004).
	pub fn threshold(&self) -> Option<Threshold> {
		match self {
			Self::IpManyAccounts => Some(Threshold {
				min_failures: 50,
				min_distinct: 20,
			}),
			Self::AccountManyIps => Some(Threshold {
				min_failures: 50,
				min_distinct: 10,
			}),
			Self::CredentialReuse | Self::OperationalFailure => None,
		}
	}

	/// Ventana deslizante y de deduplicación (BR-005), en segundos; `None`
	/// en las detecciones por hecho.
	pub fn window_secs(&self) -> Option<i64> {
		match self {
			Self::IpManyAccounts => Some(IP_MANY_ACCOUNTS_WINDOW_SECS),
			Self::AccountManyIps => Some(ACCOUNT_MANY_IPS_WINDOW_SECS),
			Self::CredentialReuse | Self::OperationalFailure => None,
		}
	}

	pub fn is_threshold(&self) -> bool {
		self.threshold().is_some()
	}

	/// Deduplicación fija desde la primera alerta (FR-014, BR-005): dada la
	/// última alerta del mismo tipo y sujeto en `last`, ¿hay que suprimir una
	/// nueva en `now`? Se suprime mientras hayan pasado **menos** de la
	/// duración de la ventana; justo al cumplirse ya se puede volver a
	/// alertar. Las detecciones por hecho nunca se suprimen (FR-015).
	pub fn suppresses(&self, last: Timestamp, now: Timestamp) -> bool {
		self.window_secs()
			.is_some_and(|window| now.is_before(last.plus_secs(window)))
	}
}

/// Qué clase de fallo operativo de clave fue (distingue los dos valores de
/// `type` del webhook que comparten «fallos operativos»).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum OperationalFailureKind {
	RotationFailure,
	LimitDisable,
}

impl OperationalFailureKind {
	pub fn as_str(&self) -> &'static str {
		match self {
			Self::RotationFailure => "rotation_failure",
			Self::LimitDisable => "limit_disable",
		}
	}

	pub fn parse(raw: &str) -> Result<Self, InvalidValue> {
		match raw {
			"rotation_failure" => Ok(Self::RotationFailure),
			"limit_disable" => Ok(Self::LimitDisable),
			_ => Err(InvalidValue::new("operational_kind")),
		}
	}
}

/// Los cinco valores de `type` del webhook (FR-074, BR-021). Solo prepara el
/// tipo: el envío al webhook es de otra tarea (US-007).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum WebhookAlertType {
	IpManyAccounts,
	AccountManyIps,
	CredentialReuse,
	KeyRotationFailure,
	KeyDisabledByLimit,
}

impl WebhookAlertType {
	pub fn as_str(&self) -> &'static str {
		match self {
			Self::IpManyAccounts => "ip_many_accounts",
			Self::AccountManyIps => "account_many_ips",
			Self::CredentialReuse => "credential_reuse",
			Self::KeyRotationFailure => "key_rotation_failure",
			Self::KeyDisabledByLimit => "key_disabled_by_limit",
		}
	}

	/// Valor del webhook de una alerta; `None` si «fallos operativos» no
	/// trae su clase (combinación inválida).
	pub fn of(detection: DetectionType, kind: Option<OperationalFailureKind>) -> Option<Self> {
		match (detection, kind) {
			(DetectionType::IpManyAccounts, _) => Some(Self::IpManyAccounts),
			(DetectionType::AccountManyIps, _) => Some(Self::AccountManyIps),
			(DetectionType::CredentialReuse, _) => Some(Self::CredentialReuse),
			(DetectionType::OperationalFailure, Some(OperationalFailureKind::RotationFailure)) => {
				Some(Self::KeyRotationFailure)
			}
			(DetectionType::OperationalFailure, Some(OperationalFailureKind::LimitDisable)) => {
				Some(Self::KeyDisabledByLimit)
			}
			(DetectionType::OperationalFailure, None) => None,
		}
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	fn ts(secs: i64) -> Timestamp {
		Timestamp::from_epoch_secs(secs)
	}

	// BR-004: valores fijos
	#[test]
	fn thresholds_and_windows_are_the_fixed_values_of_br004() {
		assert_eq!(
			DetectionType::IpManyAccounts.threshold(),
			Some(Threshold {
				min_failures: 50,
				min_distinct: 20
			})
		);
		assert_eq!(DetectionType::IpManyAccounts.window_secs(), Some(900));
		assert_eq!(
			DetectionType::AccountManyIps.threshold(),
			Some(Threshold {
				min_failures: 50,
				min_distinct: 10
			})
		);
		assert_eq!(DetectionType::AccountManyIps.window_secs(), Some(3_600));
		for fact in [
			DetectionType::CredentialReuse,
			DetectionType::OperationalFailure,
		] {
			assert!(fact.threshold().is_none() && fact.window_secs().is_none());
			assert!(!fact.is_threshold());
		}
	}

	// FR-009 / FR-011: 49 fallos o 19 (9) cuentas no bastan; los mínimos
	// exactos sí
	#[test]
	fn the_threshold_is_inclusive_in_both_counts() {
		let ip = DetectionType::IpManyAccounts.threshold().unwrap();
		assert!(ip.is_met_by(50, 20));
		assert!(!ip.is_met_by(49, 20));
		assert!(!ip.is_met_by(50, 19));
		assert!(ip.is_met_by(500, 200));
		let account = DetectionType::AccountManyIps.threshold().unwrap();
		assert!(account.is_met_by(50, 10));
		assert!(!account.is_met_by(49, 10));
		assert!(!account.is_met_by(50, 9));
	}

	// FR-014 / BR-005: ventana fija desde la alerta
	#[test]
	fn a_threshold_alert_suppresses_until_its_window_has_passed() {
		let last = ts(1_000);
		let ip = DetectionType::IpManyAccounts;
		assert!(ip.suppresses(last, ts(1_000)));
		assert!(ip.suppresses(last, ts(1_000 + 5 * 60)));
		assert!(ip.suppresses(last, ts(1_000 + 900 - 1)));
		assert!(!ip.suppresses(last, ts(1_000 + 900)));
		assert!(!ip.suppresses(last, ts(1_000 + 16 * 60)));
		let account = DetectionType::AccountManyIps;
		assert!(account.suppresses(last, ts(1_000 + 30 * 60)));
		assert!(account.suppresses(last, ts(1_000 + 3_600 - 1)));
		assert!(!account.suppresses(last, ts(1_000 + 3_600)));
		assert!(!account.suppresses(last, ts(1_000 + 61 * 60)));
	}

	// FR-015: las detecciones por hecho no deduplican
	#[test]
	fn fact_detections_never_suppress() {
		for fact in [
			DetectionType::CredentialReuse,
			DetectionType::OperationalFailure,
		] {
			assert!(!fact.suppresses(ts(1_000), ts(1_000)));
		}
	}

	#[test]
	fn names_round_trip() {
		for kind in DetectionType::ALL {
			assert_eq!(DetectionType::parse(kind.as_str()), Ok(kind));
		}
		assert!(DetectionType::parse("IP_MANY_ACCOUNTS").is_err());
		for kind in [
			OperationalFailureKind::RotationFailure,
			OperationalFailureKind::LimitDisable,
		] {
			assert_eq!(OperationalFailureKind::parse(kind.as_str()), Ok(kind));
		}
		assert!(OperationalFailureKind::parse("otro").is_err());
	}

	// FR-074: cinco valores de `type` del webhook
	#[test]
	fn the_webhook_type_has_five_values() {
		use OperationalFailureKind::{LimitDisable, RotationFailure};
		let cases = [
			(DetectionType::IpManyAccounts, None, "ip_many_accounts"),
			(DetectionType::AccountManyIps, None, "account_many_ips"),
			(DetectionType::CredentialReuse, None, "credential_reuse"),
			(
				DetectionType::OperationalFailure,
				Some(RotationFailure),
				"key_rotation_failure",
			),
			(
				DetectionType::OperationalFailure,
				Some(LimitDisable),
				"key_disabled_by_limit",
			),
		];
		for (detection, kind, expected) in cases {
			assert_eq!(
				WebhookAlertType::of(detection, kind).map(|t| t.as_str()),
				Some(expected)
			);
		}
		assert_eq!(
			WebhookAlertType::of(DetectionType::OperationalFailure, None),
			None
		);
	}
}
