//! Bloqueo global de una IP (FR-023, FR-024, FR-082, BR-009, BR-024).

use super::{AlertId, ClientIp, InvalidValue, IpBlockId};
use crate::shared_kernel::Timestamp;

/// Duración de un bloqueo (FR-023): 1 hora.
pub const IP_BLOCK_DURATION_SECS: i64 = 3_600;

/// Por qué terminó un bloqueo (FR-024, FR-027).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BlockEndCause {
	/// Pasó su hora.
	Expired,
	/// Lo terminó el administrador.
	Unblocked,
}

impl BlockEndCause {
	pub fn as_str(&self) -> &'static str {
		match self {
			Self::Expired => "expired",
			Self::Unblocked => "unblocked",
		}
	}

	pub fn parse(raw: &str) -> Result<Self, InvalidValue> {
		match raw {
			"expired" => Ok(Self::Expired),
			"unblocked" => Ok(Self::Unblocked),
			_ => Err(InvalidValue::new("end_cause")),
		}
	}
}

/// Fin de un bloqueo: instante y causa.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct IpBlockEnd {
	pub at: Timestamp,
	pub cause: BlockEndCause,
}

/// Estado persistido de un bloqueo, para rehidratarlo.
#[derive(Debug, Clone, PartialEq)]
pub struct IpBlockSnapshot {
	pub id: IpBlockId,
	pub ip: ClientIp,
	pub alert_id: AlertId,
	pub started_at: Timestamp,
	pub expires_at: Timestamp,
	pub ended: Option<IpBlockEnd>,
}

/// Bloqueo de una IP. La expiración es un hecho derivado del reloj: un
/// bloqueo sin fin registrado cuya hora pasó **ya no está vigente**, aunque
/// nadie lo haya cerrado todavía (ver [`IpBlock::settle`]).
#[derive(Debug, Clone, PartialEq)]
pub struct IpBlock {
	id: IpBlockId,
	ip: ClientIp,
	alert_id: AlertId,
	started_at: Timestamp,
	expires_at: Timestamp,
	ended: Option<IpBlockEnd>,
}

impl IpBlock {
	/// Bloquea `ip` desde `now` durante 1 hora por la alerta `alert_id`.
	pub fn start(id: IpBlockId, ip: ClientIp, alert_id: AlertId, now: Timestamp) -> Self {
		Self {
			id,
			ip,
			alert_id,
			started_at: now,
			expires_at: now.plus_secs(IP_BLOCK_DURATION_SECS),
			ended: None,
		}
	}

	/// Rehidratación: valida solo la coherencia estructural.
	pub fn restore(snapshot: IpBlockSnapshot) -> Result<Self, InvalidValue> {
		if !snapshot.expires_at.is_after(snapshot.started_at) {
			return Err(InvalidValue::new("expires_at"));
		}
		if let Some(end) = snapshot.ended {
			let coherent = !end.at.is_before(snapshot.started_at)
				&& (end.cause != BlockEndCause::Expired || end.at == snapshot.expires_at);
			if !coherent {
				return Err(InvalidValue::new("ended"));
			}
		}
		Ok(Self {
			id: snapshot.id,
			ip: snapshot.ip,
			alert_id: snapshot.alert_id,
			started_at: snapshot.started_at,
			expires_at: snapshot.expires_at,
			ended: snapshot.ended,
		})
	}

	/// ¿Está vigente en `now`? Sin fin registrado y antes de la expiración:
	/// a la hora exacta ya está expirado (FR-024).
	pub fn is_active(&self, now: Timestamp) -> bool {
		self.ended.is_none() && now.is_before(self.expires_at)
	}

	/// Segundos que faltan para que expire (al menos 1 mientras esté
	/// vigente); `None` si no lo está (FR-025).
	pub fn remaining_secs(&self, now: Timestamp) -> Option<u64> {
		self.is_active(now).then(|| {
			u64::try_from(now.secs_until(self.expires_at))
				.unwrap_or(0)
				.max(1)
		})
	}

	/// FR-082: una nueva alerta para una IP ya bloqueada reinicia el bloqueo
	/// para que expire 1 hora **después de la nueva alerta**. Solo si está
	/// vigente.
	pub fn restart(&mut self, now: Timestamp) -> Result<(), InvalidValue> {
		if !self.is_active(now) {
			return Err(InvalidValue::new("ip_block"));
		}
		self.expires_at = now.plus_secs(IP_BLOCK_DURATION_SECS);
		Ok(())
	}

	/// FR-027: el administrador termina un bloqueo vigente.
	pub fn unblock(&mut self, now: Timestamp) -> Result<(), InvalidValue> {
		if !self.is_active(now) {
			return Err(InvalidValue::new("ip_block"));
		}
		self.ended = Some(IpBlockEnd {
			at: now,
			cause: BlockEndCause::Unblocked,
		});
		Ok(())
	}

	/// Registra el fin por expiración de un bloqueo abierto cuya hora ya
	/// pasó. Devuelve `true` si cambió algo.
	pub fn settle(&mut self, now: Timestamp) -> bool {
		if self.ended.is_none() && !now.is_before(self.expires_at) {
			self.ended = Some(IpBlockEnd {
				at: self.expires_at,
				cause: BlockEndCause::Expired,
			});
			true
		} else {
			false
		}
	}

	pub fn id(&self) -> &IpBlockId {
		&self.id
	}

	pub fn ip(&self) -> &ClientIp {
		&self.ip
	}

	/// Alerta que originó el bloqueo (la primera si se reinició).
	pub fn alert_id(&self) -> &AlertId {
		&self.alert_id
	}

	pub fn started_at(&self) -> Timestamp {
		self.started_at
	}

	/// Expiración prevista.
	pub fn expires_at(&self) -> Timestamp {
		self.expires_at
	}

	/// Fin registrado, si lo hay.
	pub fn ended(&self) -> Option<IpBlockEnd> {
		self.ended
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	const T0: i64 = 1_800_000_000;

	fn ts(secs: i64) -> Timestamp {
		Timestamp::from_epoch_secs(secs)
	}

	fn block() -> IpBlock {
		IpBlock::start(
			IpBlockId::parse("00000000-0000-4000-8000-000000000001").unwrap(),
			ClientIp::parse("203.0.113.7").unwrap(),
			AlertId::parse("00000000-0000-4000-8000-0000000000a1").unwrap(),
			ts(T0),
		)
	}

	// FR-023: expira 1 hora después de empezar
	#[test]
	fn a_block_lasts_one_hour_from_its_start() {
		let block = block();
		assert_eq!(block.started_at(), ts(T0));
		assert_eq!(block.expires_at(), ts(T0 + 3_600));
		assert!(block.ended().is_none());
	}

	// FR-024: a la hora exacta ya está expirado; un segundo antes, no
	#[test]
	fn it_is_active_until_the_exact_expiry_instant() {
		let block = block();
		assert!(block.is_active(ts(T0)));
		assert!(block.is_active(ts(T0 + 3_599)));
		assert!(!block.is_active(ts(T0 + 3_600)));
		assert!(!block.is_active(ts(T0 + 7_200)));
	}

	// FR-025 / FR-028: segundos restantes, mínimo 1 mientras esté vigente
	#[test]
	fn the_remaining_seconds_count_down_to_one() {
		let block = block();
		assert_eq!(block.remaining_secs(ts(T0)), Some(3_600));
		assert_eq!(block.remaining_secs(ts(T0 + 2_400)), Some(1_200));
		assert_eq!(block.remaining_secs(ts(T0 + 3_599)), Some(1));
		assert_eq!(block.remaining_secs(ts(T0 + 3_600)), None);
	}

	// FR-082: el reinicio mueve la expiración a 1 hora después de la alerta
	#[test]
	fn a_restart_expires_one_hour_after_the_new_alert() {
		let mut block = block();
		block.restart(ts(T0 + 1_200)).unwrap();
		assert_eq!(block.expires_at(), ts(T0 + 1_200 + 3_600));
		assert_eq!(block.started_at(), ts(T0));
		assert!(block.is_active(ts(T0 + 3_600)));
		assert!(!block.is_active(ts(T0 + 4_800)));
	}

	#[test]
	fn only_an_active_block_can_be_restarted_or_unblocked() {
		let mut expired = block();
		assert!(expired.restart(ts(T0 + 3_600)).is_err());
		assert!(expired.unblock(ts(T0 + 3_600)).is_err());
		let mut unblocked = block();
		unblocked.unblock(ts(T0 + 10)).unwrap();
		assert!(unblocked.restart(ts(T0 + 20)).is_err());
		assert!(unblocked.unblock(ts(T0 + 20)).is_err());
	}

	// FR-027: el desbloqueo registra instante y causa
	#[test]
	fn unblocking_records_the_instant_and_the_cause() {
		let mut block = block();
		block.unblock(ts(T0 + 600)).unwrap();
		assert_eq!(
			block.ended(),
			Some(IpBlockEnd {
				at: ts(T0 + 600),
				cause: BlockEndCause::Unblocked
			})
		);
		assert!(!block.is_active(ts(T0 + 601)));
		assert_eq!(block.remaining_secs(ts(T0 + 601)), None);
	}

	// FR-024: el cierre por expiración se fecha en la expiración prevista
	#[test]
	fn settling_records_the_expiry_only_once_the_hour_passed() {
		let mut block = block();
		assert!(!block.settle(ts(T0 + 3_599)));
		assert!(block.ended().is_none());
		assert!(block.settle(ts(T0 + 9_000)));
		assert_eq!(
			block.ended(),
			Some(IpBlockEnd {
				at: ts(T0 + 3_600),
				cause: BlockEndCause::Expired
			})
		);
		assert!(!block.settle(ts(T0 + 9_001)));
	}

	#[test]
	fn restore_rejects_incoherent_snapshots() {
		let good = IpBlockSnapshot {
			id: block().id().clone(),
			ip: *block().ip(),
			alert_id: block().alert_id().clone(),
			started_at: ts(T0),
			expires_at: ts(T0 + 3_600),
			ended: None,
		};
		assert_eq!(IpBlock::restore(good.clone()).unwrap(), block());
		let backwards = IpBlockSnapshot {
			expires_at: ts(T0),
			..good.clone()
		};
		assert!(IpBlock::restore(backwards).is_err());
		let ends_before_start = IpBlockSnapshot {
			ended: Some(IpBlockEnd {
				at: ts(T0 - 1),
				cause: BlockEndCause::Unblocked,
			}),
			..good.clone()
		};
		assert!(IpBlock::restore(ends_before_start).is_err());
		let expired_off_schedule = IpBlockSnapshot {
			ended: Some(IpBlockEnd {
				at: ts(T0 + 10),
				cause: BlockEndCause::Expired,
			}),
			..good
		};
		assert!(IpBlock::restore(expired_off_schedule).is_err());
	}

	#[test]
	fn the_end_cause_round_trips_its_name() {
		for cause in [BlockEndCause::Expired, BlockEndCause::Unblocked] {
			assert_eq!(BlockEndCause::parse(cause.as_str()).unwrap(), cause);
		}
		assert!(BlockEndCause::parse("otro").is_err());
	}
}
