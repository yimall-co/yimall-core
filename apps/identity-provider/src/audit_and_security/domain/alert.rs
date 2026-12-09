//! Alerta de detección: inmutable y sin estados (BR-006, FR-016).

use super::{
	AlertId, AlertSubject, DetectionType, DetectionWindow, InvalidValue, OperationalFailureKind,
	WebhookAlertType,
};
use crate::shared_kernel::Timestamp;

/// Evidencia de una detección de umbral: el umbral vigente al crearla y los
/// conteos observados. Es el *snapshot* mínimo: no copia payloads ni
/// referencia eventos de origen (la copia central se purga a los 90 días).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ThresholdEvidence {
	pub threshold_failures: u32,
	pub threshold_distinct: u32,
	pub observed_failures: u64,
	pub observed_distinct: u64,
}

/// Estado persistido de una alerta, para rehidratarla.
#[derive(Debug, Clone, PartialEq)]
pub struct AlertSnapshot {
	pub id: AlertId,
	pub detection: DetectionType,
	pub subject: AlertSubject,
	pub window: Option<DetectionWindow>,
	pub evidence: Option<ThresholdEvidence>,
	pub operational_kind: Option<OperationalFailureKind>,
	pub raised_at: Timestamp,
}

/// Una alerta: se crea y se lee; ninguna operación cambia sus campos (FR-016).
/// Se conserva indefinidamente.
#[derive(Debug, Clone, PartialEq)]
pub struct Alert {
	id: AlertId,
	detection: DetectionType,
	subject: AlertSubject,
	window: Option<DetectionWindow>,
	evidence: Option<ThresholdEvidence>,
	operational_kind: Option<OperationalFailureKind>,
	raised_at: Timestamp,
}

impl Alert {
	/// Alta de una detección de umbral en `now`: exige que los conteos
	/// observados cumplan el umbral fijo de su tipo (BR-004) y que el sujeto
	/// sea el del tipo. La ventana termina en `now`.
	pub fn raise_threshold(
		id: AlertId,
		detection: DetectionType,
		subject: AlertSubject,
		observed_failures: u64,
		observed_distinct: u64,
		now: Timestamp,
	) -> Result<Self, InvalidValue> {
		let (Some(threshold), Some(window_secs)) = (detection.threshold(), detection.window_secs())
		else {
			return Err(InvalidValue::new("detection_type"));
		};
		if !subject.fits(detection) {
			return Err(InvalidValue::new("alert_subject"));
		}
		if !threshold.is_met_by(observed_failures, observed_distinct) {
			return Err(InvalidValue::new("threshold"));
		}
		Ok(Self {
			id,
			detection,
			subject,
			window: Some(DetectionWindow::ending_at(now, window_secs)),
			evidence: Some(ThresholdEvidence {
				threshold_failures: threshold.min_failures,
				threshold_distinct: threshold.min_distinct,
				observed_failures,
				observed_distinct,
			}),
			operational_kind: None,
			raised_at: now,
		})
	}

	/// Alta de una detección por hecho en `now` (FR-012, FR-013): sin
	/// ventana ni conteos. «Fallos operativos» exige su clase; «reuso de
	/// credenciales», no.
	pub fn raise_fact(
		id: AlertId,
		detection: DetectionType,
		subject: AlertSubject,
		operational_kind: Option<OperationalFailureKind>,
		now: Timestamp,
	) -> Result<Self, InvalidValue> {
		if detection.is_threshold() {
			return Err(InvalidValue::new("detection_type"));
		}
		Self::check_shape(detection, &subject, None, None, operational_kind)?;
		Ok(Self {
			id,
			detection,
			subject,
			window: None,
			evidence: None,
			operational_kind,
			raised_at: now,
		})
	}

	/// Rehidratación desde la persistencia: valida solo la coherencia
	/// estructural (sujeto del tipo, ventana y conteos presentes según el
	/// tipo), no las políticas vigentes: un umbral histórico no se
	/// revalida.
	pub fn restore(snapshot: AlertSnapshot) -> Result<Self, InvalidValue> {
		Self::check_shape(
			snapshot.detection,
			&snapshot.subject,
			snapshot.window.as_ref(),
			snapshot.evidence.as_ref(),
			snapshot.operational_kind,
		)?;
		Ok(Self {
			id: snapshot.id,
			detection: snapshot.detection,
			subject: snapshot.subject,
			window: snapshot.window,
			evidence: snapshot.evidence,
			operational_kind: snapshot.operational_kind,
			raised_at: snapshot.raised_at,
		})
	}

	fn check_shape(
		detection: DetectionType,
		subject: &AlertSubject,
		window: Option<&DetectionWindow>,
		evidence: Option<&ThresholdEvidence>,
		operational_kind: Option<OperationalFailureKind>,
	) -> Result<(), InvalidValue> {
		if !subject.fits(detection) {
			return Err(InvalidValue::new("alert_subject"));
		}
		if detection.is_threshold() != (window.is_some() && evidence.is_some())
			|| (!detection.is_threshold() && (window.is_some() || evidence.is_some()))
		{
			return Err(InvalidValue::new("window"));
		}
		let needs_kind = detection == DetectionType::OperationalFailure;
		if needs_kind != operational_kind.is_some() {
			return Err(InvalidValue::new("operational_kind"));
		}
		Ok(())
	}

	pub fn id(&self) -> &AlertId {
		&self.id
	}

	pub fn detection(&self) -> DetectionType {
		self.detection
	}

	pub fn subject(&self) -> &AlertSubject {
		&self.subject
	}

	/// Ventana observada, solo en las detecciones de umbral.
	pub fn window(&self) -> Option<&DetectionWindow> {
		self.window.as_ref()
	}

	/// Umbral y conteos observados, solo en las detecciones de umbral.
	pub fn evidence(&self) -> Option<&ThresholdEvidence> {
		self.evidence.as_ref()
	}

	/// Clase del fallo, solo en «fallos operativos».
	pub fn operational_kind(&self) -> Option<OperationalFailureKind> {
		self.operational_kind
	}

	/// Instante de creación de la alerta.
	pub fn raised_at(&self) -> Timestamp {
		self.raised_at
	}

	/// Valor de `type` del webhook (FR-074).
	pub fn webhook_type(&self) -> Option<WebhookAlertType> {
		WebhookAlertType::of(self.detection, self.operational_kind)
	}
}

#[cfg(test)]
mod tests {
	use super::*;
	use crate::audit_and_security::domain::{ClientId, ClientIp, Kid, Subject};

	const SUB: &str = "7f3c2a10-1b2c-4d3e-8f4a-5b6c7d8e9f00";

	fn id() -> AlertId {
		AlertId::parse("00000000-0000-4000-8000-000000000001").unwrap()
	}

	fn ip() -> AlertSubject {
		AlertSubject::Ip(ClientIp::parse("203.0.113.7").unwrap())
	}

	fn now() -> Timestamp {
		Timestamp::from_epoch_secs(10_000)
	}

	// FR-009: alerta de umbral con ventana de 15 minutos y evidencia
	#[test]
	fn a_threshold_alert_carries_window_threshold_and_observed_counts() {
		let alert =
			Alert::raise_threshold(id(), DetectionType::IpManyAccounts, ip(), 50, 20, now())
				.unwrap();
		let window = alert.window().unwrap();
		assert_eq!(window.end(), now());
		assert_eq!(window.start(), Timestamp::from_epoch_secs(10_000 - 900));
		assert_eq!(
			alert.evidence(),
			Some(&ThresholdEvidence {
				threshold_failures: 50,
				threshold_distinct: 20,
				observed_failures: 50,
				observed_distinct: 20
			})
		);
		assert_eq!(alert.raised_at(), now());
		assert!(alert.operational_kind().is_none());
	}

	// BR-004: sin umbral cumplido no hay alerta
	#[test]
	fn an_unmet_threshold_cannot_raise_an_alert() {
		for (failures, distinct) in [(49, 20), (50, 19), (0, 0)] {
			let result = Alert::raise_threshold(
				id(),
				DetectionType::IpManyAccounts,
				ip(),
				failures,
				distinct,
				now(),
			);
			assert_eq!(result.unwrap_err().field(), "threshold");
		}
	}

	#[test]
	fn the_subject_must_be_the_one_of_the_detection_type() {
		let sub = AlertSubject::Account(Subject::parse(SUB).unwrap());
		assert!(
			Alert::raise_threshold(
				id(),
				DetectionType::IpManyAccounts,
				sub.clone(),
				50,
				20,
				now()
			)
			.is_err()
		);
		assert!(
			Alert::raise_threshold(id(), DetectionType::AccountManyIps, sub, 50, 10, now()).is_ok()
		);
		assert!(
			Alert::raise_fact(id(), DetectionType::CredentialReuse, ip(), None, now()).is_err()
		);
	}

	// los tipos por hecho no admiten `raise_threshold` y viceversa
	#[test]
	fn the_constructors_reject_the_other_family() {
		let client = AlertSubject::Client(ClientId::parse("app-fletes").unwrap());
		assert!(
			Alert::raise_threshold(
				id(),
				DetectionType::CredentialReuse,
				client.clone(),
				1,
				1,
				now()
			)
			.is_err()
		);
		assert!(Alert::raise_fact(id(), DetectionType::IpManyAccounts, ip(), None, now()).is_err());
		let alert =
			Alert::raise_fact(id(), DetectionType::CredentialReuse, client, None, now()).unwrap();
		assert!(alert.window().is_none() && alert.evidence().is_none());
		assert_eq!(
			alert.webhook_type().map(|t| t.as_str()),
			Some("credential_reuse")
		);
	}

	// FR-013: «fallos operativos» exige la clase del fallo
	#[test]
	fn an_operational_alert_needs_its_kind() {
		let kid = AlertSubject::Key(Kid::parse("k-2026-12").unwrap());
		assert!(
			Alert::raise_fact(
				id(),
				DetectionType::OperationalFailure,
				kid.clone(),
				None,
				now()
			)
			.is_err()
		);
		let alert = Alert::raise_fact(
			id(),
			DetectionType::OperationalFailure,
			kid,
			Some(OperationalFailureKind::LimitDisable),
			now(),
		)
		.unwrap();
		assert_eq!(
			alert.webhook_type().map(|t| t.as_str()),
			Some("key_disabled_by_limit")
		);
	}

	// creación y rehidratación producen el mismo valor
	#[test]
	fn restore_rebuilds_what_raise_created_and_rejects_incoherent_shapes() {
		let created =
			Alert::raise_threshold(id(), DetectionType::IpManyAccounts, ip(), 60, 25, now())
				.unwrap();
		let snapshot = AlertSnapshot {
			id: created.id().clone(),
			detection: created.detection(),
			subject: created.subject().clone(),
			window: created.window().copied(),
			evidence: created.evidence().copied(),
			operational_kind: None,
			raised_at: created.raised_at(),
		};
		assert_eq!(Alert::restore(snapshot.clone()).unwrap(), created);
		// de umbral sin ventana
		let without_window = AlertSnapshot {
			window: None,
			..snapshot.clone()
		};
		assert!(Alert::restore(without_window).is_err());
		// por hecho con ventana
		let fact_with_window = AlertSnapshot {
			detection: DetectionType::CredentialReuse,
			subject: AlertSubject::Client(ClientId::parse("a").unwrap()),
			..snapshot
		};
		assert!(Alert::restore(fact_with_window).is_err());
	}
}
