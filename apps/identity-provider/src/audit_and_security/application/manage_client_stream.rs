//! Gestión del stream por el cliente receptor (US-012, FR-037 a FR-046,
//! FR-070, FR-071, BR-012, BR-013, BR-027).

use std::sync::Arc;

use super::ports::{
	AuditActor, ClientAuthenticator, ClientEligibility, Clock, SetIssuer, StreamAuditKind,
	StreamAuditTrail, StreamQueries, UnitOfWork,
};
use super::stream_audit::{emit, kind_for_status};
use super::stream_client_error::StreamClientError;
use super::stream_config::{RawStreamConfig, text_field};
use crate::audit_and_security::domain::{ClientId, Stream, StreamStatus};

const MAX_STATE_LEN: usize = 256;

/// Casos de uso del cliente sobre **su** stream. Cada operación autentica
/// primero (401/403/503, FR-037, FR-083) y solo entonces valida y ejecuta: un
/// rechazo no tiene efectos. El `client_id` sale del token, nunca del cuerpo.
pub struct ManageClientStream {
	authenticator: Arc<dyn ClientAuthenticator>,
	eligibility: Arc<dyn ClientEligibility>,
	uow: Arc<dyn UnitOfWork>,
	queries: Arc<dyn StreamQueries>,
	issuer: Arc<dyn SetIssuer>,
	audit: Arc<dyn StreamAuditTrail>,
	clock: Arc<dyn Clock>,
}

impl ManageClientStream {
	pub fn new(
		authenticator: Arc<dyn ClientAuthenticator>,
		eligibility: Arc<dyn ClientEligibility>,
		uow: Arc<dyn UnitOfWork>,
		queries: Arc<dyn StreamQueries>,
		issuer: Arc<dyn SetIssuer>,
		audit: Arc<dyn StreamAuditTrail>,
		clock: Arc<dyn Clock>,
	) -> Self {
		Self {
			authenticator,
			eligibility,
			uow,
			queries,
			issuer,
			audit,
			clock,
		}
	}

	/// Autentica al cliente y comprueba que es elegible (BR-012).
	async fn authorize(&self, authorization: Option<&str>) -> Result<ClientId, StreamClientError> {
		let identity = self.authenticator.authenticate(authorization).await?;
		self.eligibility.check(identity.client_id()).await?;
		Ok(identity.client_id().clone())
	}

	async fn audit(
		&self,
		kind: StreamAuditKind,
		client_id: &ClientId,
		at: crate::shared_kernel::Timestamp,
	) {
		emit(
			self.audit.as_ref(),
			kind,
			AuditActor::Client(client_id.clone()),
			client_id,
			at,
		)
		.await;
	}

	/// FR-038, FR-039: crea el stream `enabled`; 409 si ya hay uno.
	pub async fn create(
		&self,
		authorization: Option<&str>,
		body: &[u8],
	) -> Result<Stream, StreamClientError> {
		let client_id = self.authorize(authorization).await?;
		let (delivery, requested) = RawStreamConfig::from_json(body)?.for_create()?;
		let now = self.clock.now();
		let stream = Stream::create(client_id.clone(), delivery, requested, now);
		let mut tx = self.uow.begin().await?;
		if !tx.streams().insert_if_absent(&stream).await? {
			return Err(StreamClientError::Conflict);
		}
		tx.commit().await?;
		self.audit(StreamAuditKind::Created, &client_id, now).await;
		Ok(stream)
	}

	/// FR-040: lee la configuración, o `NotFound`.
	pub async fn read(&self, authorization: Option<&str>) -> Result<Stream, StreamClientError> {
		let client_id = self.authorize(authorization).await?;
		self.queries
			.find(&client_id)
			.await?
			.ok_or(StreamClientError::NotFound)
	}

	/// FR-041: actualiza lo enviado y conserva el resto.
	pub async fn update(
		&self,
		authorization: Option<&str>,
		body: &[u8],
	) -> Result<Stream, StreamClientError> {
		let client_id = self.authorize(authorization).await?;
		let raw = RawStreamConfig::from_json(body)?;
		let now = self.clock.now();
		let mut tx = self.uow.begin().await?;
		let mut stream = tx
			.streams()
			.lock_by_client(&client_id)
			.await?
			.ok_or(StreamClientError::NotFound)?;
		let (delivery, requested) = raw.merged_with(&stream)?;
		stream.reconfigure(delivery, requested, now);
		tx.streams().save(&stream).await?;
		tx.commit().await?;
		self.audit(StreamAuditKind::Updated, &client_id, now).await;
		Ok(stream)
	}

	/// FR-042: elimina el stream y descarta sus SETs pendientes.
	pub async fn delete(&self, authorization: Option<&str>) -> Result<(), StreamClientError> {
		let client_id = self.authorize(authorization).await?;
		let now = self.clock.now();
		let mut tx = self.uow.begin().await?;
		if !tx.streams().delete(&client_id).await? {
			return Err(StreamClientError::NotFound);
		}
		tx.pending_sets().discard_for_client(&client_id).await?;
		tx.commit().await?;
		self.audit(StreamAuditKind::Deleted, &client_id, now).await;
		Ok(())
	}

	/// FR-043: estado del stream.
	pub async fn status(
		&self,
		authorization: Option<&str>,
	) -> Result<StreamStatus, StreamClientError> {
		Ok(self.read(authorization).await?.status())
	}

	/// FR-044, FR-071: cambia el estado (`{"status": "..."}`) y devuelve el
	/// stream resultante. 403 si el administrador lo deshabilitó o si el
	/// stream está pausado por la suspensión.
	pub async fn set_status(
		&self,
		authorization: Option<&str>,
		body: &[u8],
	) -> Result<Stream, StreamClientError> {
		let client_id = self.authorize(authorization).await?;
		let wanted = text_field(body, "status")?
			.and_then(|raw| StreamStatus::parse(&raw).ok())
			.ok_or(StreamClientError::InvalidRequest("status"))?;
		let now = self.clock.now();
		let mut tx = self.uow.begin().await?;
		let mut stream = tx
			.streams()
			.lock_by_client(&client_id)
			.await?
			.ok_or(StreamClientError::NotFound)?;
		let changed = stream.request_status(wanted, now)?;
		if changed {
			tx.streams().save(&stream).await?;
			tx.commit().await?;
			self.audit(kind_for_status(wanted), &client_id, now).await;
		}
		Ok(stream)
	}

	/// FR-045: pide el SET de verificación con el `state` del cuerpo
	/// (`{"state": "..."}`). Solo un stream `enabled` entrega (FR-070): en
	/// otro estado, `NotEnabled`.
	pub async fn verify(
		&self,
		authorization: Option<&str>,
		body: &[u8],
	) -> Result<(), StreamClientError> {
		let client_id = self.authorize(authorization).await?;
		let state = text_field(body, "state")?;
		let state = state
			.as_deref()
			.filter(|state| {
				!state.is_empty()
					&& state.len() <= MAX_STATE_LEN
					&& !state.chars().any(char::is_control)
			})
			.ok_or(StreamClientError::InvalidRequest("state"))?;
		let stream = self
			.queries
			.find(&client_id)
			.await?
			.ok_or(StreamClientError::NotFound)?;
		if !stream.delivers() {
			return Err(StreamClientError::NotEnabled);
		}
		self.issuer.issue_verification(&stream, state).await?;
		self.audit(StreamAuditKind::Verified, &client_id, self.clock.now())
			.await;
		Ok(())
	}
}

#[cfg(test)]
mod tests {
	use async_trait::async_trait;
	use serde_json::json;

	use super::*;
	use crate::audit_and_security::application::ports::{
		ClientAuthError, ClientIdentity, EligibilityError,
	};
	use crate::audit_and_security::domain::DeliveryMethod;
	use crate::audit_and_security::infrastructure::memory::{
		InMemoryStore, ManualClock, RecordingAuditTrail, RecordingSetIssuer,
	};
	use crate::shared_kernel::Timestamp;

	const T0: i64 = 1_800_000_000;
	const PUSH_BODY: &str = r#"{"delivery":{"method":"push","endpoint_url":"https://fletes.co/ssf"},"events_requested":["session-revoked","account-disabled"]}"#;

	/// El valor de `Authorization` es el nombre del cliente; `down` y `anon`
	/// simulan los fallos del puerto.
	struct ScriptedAuth;

	#[async_trait]
	impl ClientAuthenticator for ScriptedAuth {
		async fn authenticate(
			&self,
			authorization: Option<&str>,
		) -> Result<ClientIdentity, ClientAuthError> {
			match authorization {
				Some("down") => Err(ClientAuthError::Unavailable),
				Some("no-scope") => Err(ClientAuthError::Forbidden),
				Some(name) if name != "anon" => Ok(ClientIdentity::new(
					ClientId::parse(name).map_err(|_| ClientAuthError::Unauthenticated)?,
				)),
				_ => Err(ClientAuthError::Unauthenticated),
			}
		}
	}

	/// `app-publico` y `app-suspendido` no son elegibles; `app-sin-registry`
	/// no obtiene respuesta.
	struct ScriptedEligibility;

	#[async_trait]
	impl ClientEligibility for ScriptedEligibility {
		async fn check(&self, client_id: &ClientId) -> Result<(), EligibilityError> {
			match client_id.as_str() {
				"app-publico" | "app-suspendido" => Err(EligibilityError::Ineligible),
				"app-sin-registry" => Err(EligibilityError::Unavailable),
				_ => Ok(()),
			}
		}
	}

	struct Fixture {
		store: InMemoryStore,
		clock: Arc<ManualClock>,
		audit: Arc<RecordingAuditTrail>,
		issuer: Arc<RecordingSetIssuer>,
		use_case: ManageClientStream,
	}

	fn fixture() -> Fixture {
		let store = InMemoryStore::new();
		let clock = Arc::new(ManualClock::new(Timestamp::from_epoch_secs(T0)));
		let audit = Arc::new(RecordingAuditTrail::new());
		let issuer = Arc::new(RecordingSetIssuer::new());
		let use_case = ManageClientStream::new(
			Arc::new(ScriptedAuth),
			Arc::new(ScriptedEligibility),
			Arc::new(store.clone()),
			Arc::new(store.clone()),
			issuer.clone(),
			audit.clone(),
			clock.clone(),
		);
		Fixture {
			store,
			clock,
			audit,
			issuer,
			use_case,
		}
	}

	const FLETES: Option<&str> = Some("app-fletes");

	async fn created(f: &Fixture) {
		f.use_case
			.create(FLETES, PUSH_BODY.as_bytes())
			.await
			.unwrap();
	}

	// FR-038: un stream por cliente, `enabled`, con la configuración pedida
	#[tokio::test]
	async fn fr038_creates_an_enabled_stream_with_the_requested_configuration() {
		let f = fixture();
		let stream = f
			.use_case
			.create(FLETES, PUSH_BODY.as_bytes())
			.await
			.unwrap();
		assert_eq!(stream.client_id().as_str(), "app-fletes");
		assert_eq!(stream.status(), StreamStatus::Enabled);
		assert_eq!(stream.delivery().method(), DeliveryMethod::Push);
		assert_eq!(
			stream.delivery().endpoint().unwrap().as_str(),
			"https://fletes.co/ssf"
		);
		assert_eq!(f.store.stream_count(), 1);
		assert_eq!(f.use_case.read(FLETES).await.unwrap(), stream);
	}

	// FR-039: el segundo stream es 409 y no crea nada ni audita
	#[tokio::test]
	async fn fr039_a_second_stream_is_a_conflict_and_changes_nothing() {
		let f = fixture();
		created(&f).await;
		let other = br#"{"delivery":{"method":"poll"},"events_requested":["account-enabled"]}"#;
		assert_eq!(
			f.use_case.create(FLETES, other).await.unwrap_err(),
			StreamClientError::Conflict
		);
		assert_eq!(f.store.stream_count(), 1);
		let kept = f.use_case.read(FLETES).await.unwrap();
		assert_eq!(kept.delivery().method(), DeliveryMethod::Push);
		assert_eq!(f.audit.events().len(), 1);
	}

	// FR-037, FR-083: los rechazos de acceso no ejecutan la operación, y
	// preceden a la validación del cuerpo
	#[tokio::test]
	async fn fr037_access_failures_run_nothing_and_precede_body_validation() {
		let f = fixture();
		for (authorization, expected) in [
			(None, StreamClientError::Unauthenticated),
			(Some("anon"), StreamClientError::Unauthenticated),
			(Some("no-scope"), StreamClientError::Forbidden),
			(Some("app-publico"), StreamClientError::Forbidden),
			(Some("app-suspendido"), StreamClientError::Forbidden),
			(Some("down"), StreamClientError::AuthenticationUnavailable),
			(
				Some("app-sin-registry"),
				StreamClientError::AuthenticationUnavailable,
			),
		] {
			// cuerpo inválido a propósito: gana el rechazo de acceso
			assert_eq!(
				f.use_case
					.create(authorization, b"no es json")
					.await
					.unwrap_err(),
				expected,
				"{authorization:?}"
			);
			assert_eq!(f.use_case.read(authorization).await.unwrap_err(), expected);
			assert_eq!(
				f.use_case.delete(authorization).await.unwrap_err(),
				expected
			);
			assert_eq!(
				f.use_case
					.set_status(authorization, b"{}")
					.await
					.unwrap_err(),
				expected
			);
			assert_eq!(
				f.use_case.verify(authorization, b"{}").await.unwrap_err(),
				expected
			);
		}
		assert_eq!(f.store.stream_count(), 0);
		assert!(f.audit.events().is_empty());
	}

	#[tokio::test]
	async fn an_invalid_body_creates_nothing() {
		let f = fixture();
		for body in [
			"no es json",
			"{}",
			r#"{"delivery":{"method":"push"},"events_requested":["session-revoked"]}"#,
			r#"{"delivery":{"method":"poll"}}"#,
		] {
			assert!(matches!(
				f.use_case.create(FLETES, body.as_bytes()).await,
				Err(StreamClientError::InvalidRequest(_))
			));
		}
		assert_eq!(f.store.stream_count(), 0);
	}

	// FR-040
	#[tokio::test]
	async fn fr040_reading_without_a_stream_is_not_found() {
		let f = fixture();
		assert_eq!(
			f.use_case.read(FLETES).await.unwrap_err(),
			StreamClientError::NotFound
		);
	}

	// FR-041: la entrega cambia a poll y se lee de vuelta; el estado no se mueve
	#[tokio::test]
	async fn fr041_updates_the_delivery_and_keeps_the_rest() {
		let f = fixture();
		created(&f).await;
		f.clock.advance_secs(60);
		let updated = f
			.use_case
			.update(FLETES, br#"{"delivery":{"method":"poll"}}"#)
			.await
			.unwrap();
		assert_eq!(updated.delivery().method(), DeliveryMethod::Poll);
		assert_eq!(updated.requested().as_slice().len(), 2);
		assert_eq!(updated.updated_at(), Timestamp::from_epoch_secs(T0 + 60));
		assert_eq!(f.use_case.read(FLETES).await.unwrap(), updated);
		assert_eq!(
			f.use_case
				.update(Some("app-rutas"), b"{}")
				.await
				.unwrap_err(),
			StreamClientError::NotFound
		);
	}

	// FR-042: elimina el stream; sin stream, 404
	#[tokio::test]
	async fn fr042_deletes_the_stream() {
		let f = fixture();
		created(&f).await;
		f.use_case.delete(FLETES).await.unwrap();
		assert_eq!(f.store.stream_count(), 0);
		assert_eq!(
			f.use_case.delete(FLETES).await.unwrap_err(),
			StreamClientError::NotFound
		);
	}

	// FR-043, FR-044
	#[tokio::test]
	async fn fr043_fr044_reads_and_changes_the_status() {
		let f = fixture();
		created(&f).await;
		assert_eq!(
			f.use_case.status(FLETES).await.unwrap(),
			StreamStatus::Enabled
		);
		let paused = f
			.use_case
			.set_status(FLETES, json!({"status": "paused"}).to_string().as_bytes())
			.await
			.unwrap();
		assert_eq!(paused.status(), StreamStatus::Paused);
		assert_eq!(
			f.use_case.status(FLETES).await.unwrap(),
			StreamStatus::Paused
		);
		for bad in [r#"{"status":"on"}"#, "{}", r#"{"status":1}"#, "no es json"] {
			assert!(matches!(
				f.use_case.set_status(FLETES, bad.as_bytes()).await,
				Err(StreamClientError::InvalidRequest(_))
			));
		}
		assert_eq!(
			f.use_case.status(FLETES).await.unwrap(),
			StreamStatus::Paused
		);
	}

	// FR-071: el cliente no reactiva lo que el administrador deshabilitó
	#[tokio::test]
	async fn fr071_the_client_cannot_re_enable_an_administrator_disabled_stream() {
		let f = fixture();
		created(&f).await;
		let mut tx = f.store_tx().await;
		let mut stream = tx
			.streams()
			.lock_by_client(&ClientId::parse("app-fletes").unwrap())
			.await
			.unwrap()
			.unwrap();
		stream.disable_by_administrator(Timestamp::from_epoch_secs(T0 + 1));
		tx.streams().save(&stream).await.unwrap();
		tx.commit().await.unwrap();
		assert_eq!(
			f.use_case
				.set_status(FLETES, br#"{"status":"enabled"}"#)
				.await
				.unwrap_err(),
			StreamClientError::Forbidden
		);
		assert_eq!(
			f.use_case.status(FLETES).await.unwrap(),
			StreamStatus::Disabled
		);
	}

	// FR-045: pide el SET de verificación con su `state`
	#[tokio::test]
	async fn fr045_verification_asks_the_issuer_for_a_set_with_the_state() {
		let f = fixture();
		created(&f).await;
		f.use_case
			.verify(FLETES, br#"{"state":"abc123"}"#)
			.await
			.unwrap();
		assert_eq!(
			f.issuer.verifications(),
			vec![(ClientId::parse("app-fletes").unwrap(), "abc123".to_owned())]
		);
	}

	#[tokio::test]
	async fn verification_needs_a_valid_state_a_stream_and_an_enabled_stream() {
		let f = fixture();
		assert_eq!(
			f.use_case
				.verify(FLETES, br#"{"state":"x"}"#)
				.await
				.unwrap_err(),
			StreamClientError::NotFound
		);
		created(&f).await;
		for bad in ["{}", r#"{"state":""}"#, r#"{"state":3}"#, "no es json"] {
			assert!(matches!(
				f.use_case.verify(FLETES, bad.as_bytes()).await,
				Err(StreamClientError::InvalidRequest(_))
			));
		}
		let long = json!({"state": "x".repeat(257)}).to_string();
		assert!(matches!(
			f.use_case.verify(FLETES, long.as_bytes()).await,
			Err(StreamClientError::InvalidRequest("state"))
		));
		f.use_case
			.set_status(FLETES, br#"{"status":"paused"}"#)
			.await
			.unwrap();
		assert_eq!(
			f.use_case
				.verify(FLETES, br#"{"state":"x"}"#)
				.await
				.unwrap_err(),
			StreamClientError::NotEnabled
		);
		assert!(f.issuer.verifications().is_empty());
	}

	// una emisión caída es 503 y no audita la verificación
	#[tokio::test]
	async fn a_failing_issuer_is_unavailable_and_is_not_audited() {
		let f = fixture();
		created(&f).await;
		f.issuer.fail_from_now();
		assert!(matches!(
			f.use_case.verify(FLETES, br#"{"state":"x"}"#).await,
			Err(StreamClientError::Unavailable(_))
		));
		assert!(
			f.audit
				.events()
				.iter()
				.all(|event| event.kind != StreamAuditKind::Verified)
		);
	}

	// FR-068/069: cada operación emite su evento con el cliente como actor
	#[tokio::test]
	async fn fr068_fr069_audits_each_operation_with_the_client_as_actor() {
		let f = fixture();
		created(&f).await;
		f.clock.advance_secs(10);
		f.use_case.update(FLETES, b"{}").await.unwrap();
		for status in ["paused", "enabled", "disabled"] {
			f.use_case
				.set_status(FLETES, json!({"status": status}).to_string().as_bytes())
				.await
				.unwrap();
		}
		// repetir el mismo estado no genera evento
		f.use_case
			.set_status(FLETES, br#"{"status":"disabled"}"#)
			.await
			.unwrap();
		f.use_case
			.set_status(FLETES, br#"{"status":"enabled"}"#)
			.await
			.unwrap();
		f.use_case
			.verify(FLETES, br#"{"state":"s"}"#)
			.await
			.unwrap();
		f.use_case.delete(FLETES).await.unwrap();
		let kinds: Vec<StreamAuditKind> = f.audit.events().iter().map(|e| e.kind).collect();
		assert_eq!(
			kinds,
			vec![
				StreamAuditKind::Created,
				StreamAuditKind::Updated,
				StreamAuditKind::Paused,
				StreamAuditKind::Resumed,
				StreamAuditKind::Disabled,
				StreamAuditKind::Resumed,
				StreamAuditKind::Verified,
				StreamAuditKind::Deleted,
			]
		);
		let client = ClientId::parse("app-fletes").unwrap();
		for event in f.audit.events() {
			assert_eq!(event.actor, AuditActor::Client(client.clone()));
			assert_eq!(event.client_id, client);
		}
		assert_eq!(f.audit.events()[1].at, Timestamp::from_epoch_secs(T0 + 10));
	}

	// un fallo de la auditoría no deshace la operación
	#[tokio::test]
	async fn a_failing_audit_trail_does_not_undo_the_operation() {
		let f = fixture();
		f.audit.fail_from_now();
		f.use_case
			.create(FLETES, PUSH_BODY.as_bytes())
			.await
			.unwrap();
		assert_eq!(f.store.stream_count(), 1);
	}

	// ADR-004: un fallo al confirmar no deja stream ni evento
	#[tokio::test]
	async fn a_failed_commit_leaves_no_stream_and_no_audit_event() {
		let f = fixture();
		f.store.fail_next_commit();
		assert!(matches!(
			f.use_case.create(FLETES, PUSH_BODY.as_bytes()).await,
			Err(StreamClientError::Unavailable(_))
		));
		assert_eq!(f.store.stream_count(), 0);
		assert!(f.audit.events().is_empty());
	}

	impl Fixture {
		async fn store_tx(
			&self,
		) -> Box<dyn crate::audit_and_security::application::ports::Transaction + '_> {
			use crate::audit_and_security::application::ports::UnitOfWork;
			self.store.begin().await.unwrap()
		}
	}
}
