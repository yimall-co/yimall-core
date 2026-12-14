//! US-012 (FR-040 a FR-044, FR-088, FR-089; BR-026, BR-029, NFR-006): los
//! casos de uso que usa `authentication` para guardar y comprobar factores y
//! códigos de respaldo. Se ejecuta **siempre** contra memoria y, con
//! `TEST_DATABASE_URL`, contra PostgreSQL (cada prueba en un esquema propio).

#[allow(dead_code)]
#[path = "identity_storage_contract/backends.rs"]
mod backends;
#[path = "identity_storage_contract/harness.rs"]
mod harness;

use std::collections::HashSet;
use std::sync::Arc;
use std::sync::atomic::Ordering;

use backends::{MemoryBackend, PgBackend};
use harness::{Harness, PASSWORD};
use identity_provider::identity_and_accounts::application::ports::{Clock, SecretCipher};
use identity_provider::identity_and_accounts::application::{
	CodeOutcome, ConfirmTotp, EnrollTotp, FactorsError, GenerateBackupCodes, ListSecondFactors,
	StoreEmailFactor, StoreTotpFactor, UseBackupCode, VerifyTotp,
};
use identity_provider::identity_and_accounts::domain::{
	AccountId, AccountState, AdminRole, BACKUP_CODE_COUNT, FactorKind, SecretText, TotpSecret,
	step_of,
};
use identity_provider::identity_and_accounts::infrastructure::{
	AesGcmSecretCipher, IdentityAdapters, TOTP_KEY_VAR, TotpKey, TotpKeyError,
};

const ANA: &str = "ana@yimall.co";
const EVA: &str = "eva@yimall.co";
const KEY_B64: &str = "AAECAwQFBgcICQoLDA0ODxAREhMUFRYXGBkaGxwdHh8=";

/// Los casos de uso de US-012 sobre el almacenamiento y el reloj del arnés.
struct Factors {
	enroll: EnrollTotp,
	confirm: ConfirmTotp,
	store_totp: StoreTotpFactor,
	store_email: StoreEmailFactor,
	list: ListSecondFactors,
	verify: VerifyTotp,
	generate: GenerateBackupCodes,
	use_code: UseBackupCode,
	cipher: Arc<dyn SecretCipher>,
}

fn build(adapters: IdentityAdapters) -> Factors {
	Factors {
		enroll: adapters.enroll_totp(),
		confirm: adapters.confirm_totp(),
		store_totp: adapters.store_totp_factor(),
		store_email: adapters.store_email_factor(),
		list: adapters.list_second_factors(),
		verify: adapters.verify_totp(),
		generate: adapters.generate_backup_codes(),
		use_code: adapters.use_backup_code(),
		cipher: adapters.totp_cipher.clone(),
	}
}

/// Con clave TOTP configurada (la ruta normal).
fn with_key(h: &Harness) -> Factors {
	build(
		h.adapters
			.clone()
			.with_totp_key_from_lookup(|name| (name == TOTP_KEY_VAR).then(|| KEY_B64.to_owned()))
			.expect("clave válida"),
	)
}

/// Sin `IDP_ACCOUNTS_TOTP_KEY`.
fn without_key(h: &Harness) -> Factors {
	build(
		h.adapters
			.clone()
			.with_totp_key_from_lookup(|_| None)
			.unwrap(),
	)
}

async fn active(h: &Harness, email: &str) -> AccountId {
	h.seed_credentials(email, PASSWORD, AccountState::Active, AdminRole::NotGranted)
		.await
		.id()
		.clone()
}

fn text(raw: &str) -> SecretText {
	SecretText::new(raw)
}

/// Código del instante actual del reloj del arnés (más `offset` pasos).
fn code_for(h: &Harness, secret: &SecretText, offset: i64) -> SecretText {
	let secret = TotpSecret::from_base32(secret.expose()).unwrap();
	secret.code_at_step(step_of(h.clock.now()) + offset)
}

/// Inscribe y confirma un TOTP; devuelve su secreto.
async fn enrolled(h: &Harness, f: &Factors, id: &AccountId) -> SecretText {
	let enrollment = f.enroll.execute(id).await.expect("inscribir");
	let code = code_for(h, &enrollment.secret, 0);
	assert_eq!(
		f.confirm.execute(id, &code).await.unwrap(),
		CodeOutcome::Accepted
	);
	enrollment.secret
}

fn codes_of(
	codes: &[identity_provider::identity_and_accounts::domain::BackupCodeValue],
) -> Vec<SecretText> {
	codes.iter().map(|c| text(c.expose())).collect()
}

mod flows {
	use super::*;

	// FR-040: cuenta sin factores → lista vacía; también un sub desconocido
	pub async fn an_account_without_factors_lists_nothing(h: Harness) {
		let f = with_key(&h);
		let id = active(&h, ANA).await;
		assert!(f.list.execute(&id).await.unwrap().is_empty());
		assert!(
			f.list
				.execute(&AccountId::generate().unwrap())
				.await
				.unwrap()
				.is_empty()
		);
	}

	// FR-041 @FR-040: guardar y listar el factor de correo; es idempotente y
	// no necesita la clave TOTP
	pub async fn the_email_factor_is_stored_and_listed_without_the_totp_key(h: Harness) {
		let f = without_key(&h);
		let id = active(&h, ANA).await;
		f.store_email.execute(&id).await.unwrap();
		f.store_email.execute(&id).await.unwrap();
		assert_eq!(f.list.execute(&id).await.unwrap(), vec![FactorKind::Email]);
		// El factor de otra cuenta no se mezcla.
		let other = active(&h, EVA).await;
		assert!(f.list.execute(&other).await.unwrap().is_empty());
	}

	// FR-041: la inscripción deja el factor pendiente hasta confirmarlo con un
	// código válido; solo entonces se lista
	pub async fn a_totp_enrollment_is_pending_until_a_valid_code_confirms_it(h: Harness) {
		let f = with_key(&h);
		let id = active(&h, ANA).await;
		let enrollment = f.enroll.execute(&id).await.unwrap();
		assert!(
			enrollment
				.provisioning_uri
				.expose()
				.starts_with("otpauth://totp/Yimall:")
		);
		assert!(
			enrollment
				.provisioning_uri
				.expose()
				.contains(&format!("secret={}", enrollment.secret.expose()))
		);
		assert!(
			f.list.execute(&id).await.unwrap().is_empty(),
			"pendiente no se lista"
		);

		// Un código incorrecto no activa nada.
		let wrong = code_for(&h, &enrollment.secret, 5);
		assert_eq!(
			f.confirm.execute(&id, &wrong).await.unwrap(),
			CodeOutcome::Rejected
		);
		assert!(f.list.execute(&id).await.unwrap().is_empty());

		let good = code_for(&h, &enrollment.secret, 0);
		assert_eq!(
			f.confirm.execute(&id, &good).await.unwrap(),
			CodeOutcome::Accepted
		);
		assert_eq!(f.list.execute(&id).await.unwrap(), vec![FactorKind::Totp]);
		// Ya no hay nada pendiente que confirmar.
		assert!(matches!(
			f.confirm.execute(&id, &good).await,
			Err(FactorsError::NoPendingEnrollment)
		));
	}

	// Confirmar sin inscripción previa y volver a inscribir un TOTP activo
	pub async fn confirming_without_an_enrollment_and_enrolling_twice_are_refused(h: Harness) {
		let f = with_key(&h);
		let id = active(&h, ANA).await;
		assert!(matches!(
			f.confirm.execute(&id, &text("123456")).await,
			Err(FactorsError::NoPendingEnrollment)
		));
		enrolled(&h, &f, &id).await;
		assert!(matches!(
			f.enroll.execute(&id).await,
			Err(FactorsError::AlreadyEnrolled)
		));
		assert_eq!(f.list.execute(&id).await.unwrap(), vec![FactorKind::Totp]);
	}

	// Volver a inscribir antes de confirmar sustituye el secreto pendiente
	pub async fn a_new_enrollment_replaces_the_pending_secret(h: Harness) {
		let f = with_key(&h);
		let id = active(&h, ANA).await;
		let first = f.enroll.execute(&id).await.unwrap();
		let second = f.enroll.execute(&id).await.unwrap();
		assert_ne!(first.secret.expose(), second.secret.expose());
		let stale = code_for(&h, &first.secret, 0);
		assert_eq!(
			f.confirm.execute(&id, &stale).await.unwrap(),
			CodeOutcome::Rejected
		);
		let fresh = code_for(&h, &second.secret, 0);
		assert_eq!(
			f.confirm.execute(&id, &fresh).await.unwrap(),
			CodeOutcome::Accepted
		);
	}

	// FR-088 @BR-029: código del paso actual válido; la respuesta no trae el
	// secreto (solo aceptado/rechazado)
	pub async fn the_current_code_is_valid_and_a_stale_or_future_one_is_not(h: Harness) {
		let f = with_key(&h);
		let id = active(&h, ANA).await;
		let secret = enrolled(&h, &f, &id).await;
		// El código de la inscripción ya se usó: se avanza al paso siguiente.
		h.advance(30);
		assert_eq!(
			f.verify
				.execute(&id, &code_for(&h, &secret, 0))
				.await
				.unwrap(),
			CodeOutcome::Accepted
		);
		// FR-088: «de hace 2 pasos» no es válido; tampoco 2 pasos adelante.
		h.advance(300);
		for offset in [-2, 2, -10] {
			assert_eq!(
				f.verify
					.execute(&id, &code_for(&h, &secret, offset))
					.await
					.unwrap(),
				CodeOutcome::Rejected,
				"desfase {offset}"
			);
		}
	}

	// BR-009: tolerancia de ±1 paso
	pub async fn the_window_accepts_one_step_before_and_after(h: Harness) {
		let f = with_key(&h);
		for (email, offset) in [(ANA, -1), (EVA, 1)] {
			let id = active(&h, email).await;
			let secret = enrolled(&h, &f, &id).await;
			h.advance(60);
			assert_eq!(
				f.verify
					.execute(&id, &code_for(&h, &secret, offset))
					.await
					.unwrap(),
				CodeOutcome::Accepted,
				"desfase {offset}"
			);
		}
	}

	// FR-089 @BR-029: un código aceptado en un inicio de sesión no vuelve a
	// valer dentro de su ventana, ni el de pasos anteriores al aceptado
	pub async fn an_accepted_login_code_cannot_be_reused(h: Harness) {
		let f = with_key(&h);
		let id = active(&h, ANA).await;
		let secret = enrolled(&h, &f, &id).await;
		h.advance(60);
		let code = code_for(&h, &secret, 0);
		assert_eq!(
			f.verify.execute(&id, &code).await.unwrap(),
			CodeOutcome::Accepted
		);
		assert_eq!(
			f.verify.execute(&id, &code).await.unwrap(),
			CodeOutcome::Rejected
		);
		// Pasados 30 s, el mismo código sigue dentro de la ventana: rechazado.
		h.advance(30);
		assert_eq!(
			f.verify.execute(&id, &code).await.unwrap(),
			CodeOutcome::Rejected
		);
		// Un código de un paso anterior al aceptado tampoco vale.
		let older = code_for(&h, &secret, -2);
		assert_eq!(
			f.verify.execute(&id, &older).await.unwrap(),
			CodeOutcome::Rejected
		);
		// El siguiente paso, sí.
		let next = code_for(&h, &secret, 1);
		assert_eq!(
			f.verify.execute(&id, &next).await.unwrap(),
			CodeOutcome::Accepted
		);
	}

	// FR-089 @BR-029: el código que confirmó la inscripción cuenta como usado
	pub async fn the_enrollment_confirming_code_cannot_be_reused(h: Harness) {
		let f = with_key(&h);
		let id = active(&h, ANA).await;
		let enrollment = f.enroll.execute(&id).await.unwrap();
		let code = code_for(&h, &enrollment.secret, 0);
		assert_eq!(
			f.confirm.execute(&id, &code).await.unwrap(),
			CodeOutcome::Accepted
		);
		assert_eq!(
			f.verify.execute(&id, &code).await.unwrap(),
			CodeOutcome::Rejected
		);
		h.advance(30);
		assert_eq!(
			f.verify.execute(&id, &code).await.unwrap(),
			CodeOutcome::Rejected
		);
	}

	// FR-041 + FR-089: `authentication` entrega secreto y código ya usado
	pub async fn a_confirmed_totp_is_stored_with_its_used_code(h: Harness) {
		let f = with_key(&h);
		let id = active(&h, ANA).await;
		let secret = TotpSecret::generate().unwrap().to_base32();
		let used = code_for(&h, &secret, 0);

		// Un código que no corresponde al secreto no guarda nada.
		let wrong = code_for(&h, &secret, 3);
		assert_eq!(
			f.store_totp.execute(&id, &secret, &wrong).await.unwrap(),
			CodeOutcome::Rejected
		);
		assert!(f.list.execute(&id).await.unwrap().is_empty());
		// Un secreto mal formado es un error, no un rechazo.
		assert!(matches!(
			f.store_totp
				.execute(&id, &text("no es base32!"), &used)
				.await,
			Err(FactorsError::InvalidSecret)
		));

		assert_eq!(
			f.store_totp.execute(&id, &secret, &used).await.unwrap(),
			CodeOutcome::Accepted
		);
		assert_eq!(f.list.execute(&id).await.unwrap(), vec![FactorKind::Totp]);
		assert_eq!(
			f.verify.execute(&id, &used).await.unwrap(),
			CodeOutcome::Rejected
		);
		h.advance(30);
		assert_eq!(
			f.verify
				.execute(&id, &code_for(&h, &secret, 0))
				.await
				.unwrap(),
			CodeOutcome::Accepted
		);
		// Ya hay un TOTP activo.
		assert!(matches!(
			f.store_totp
				.execute(&id, &secret, &code_for(&h, &secret, 1))
				.await,
			Err(FactorsError::AlreadyEnrolled)
		));
	}

	// Guardar o comprobar exige una cuenta activa; el rechazo es uniforme
	pub async fn only_active_accounts_use_factors(h: Harness) {
		let f = with_key(&h);
		let active_id = active(&h, ANA).await;
		let secret = enrolled(&h, &f, &active_id).await;
		let backup = f.generate.execute(&active_id).await.unwrap();
		h.advance(30);

		// Cuenta que deja de estar activa: no comprueba nada.
		for (email, state) in [
			("pendiente@yimall.co", AccountState::Pending),
			("desactivada@yimall.co", AccountState::Deactivated),
			("borrado@yimall.co", AccountState::PendingDeletion),
			("borrada@yimall.co", AccountState::Deleted),
		] {
			let id = h
				.seed_credentials(email, PASSWORD, state, AdminRole::NotGranted)
				.await
				.id()
				.clone();
			assert!(
				matches!(
					f.enroll.execute(&id).await,
					Err(FactorsError::AccountNotActive)
				),
				"{state:?}"
			);
			assert!(matches!(
				f.store_email.execute(&id).await,
				Err(FactorsError::AccountNotActive)
			));
			assert!(matches!(
				f.generate.execute(&id).await,
				Err(FactorsError::AccountNotActive)
			));
			assert_eq!(
				f.verify
					.execute(&id, &code_for(&h, &secret, 0))
					.await
					.unwrap(),
				CodeOutcome::Rejected
			);
			assert_eq!(
				f.use_code
					.execute(&id, &text(backup[0].expose()))
					.await
					.unwrap(),
				CodeOutcome::Rejected
			);
		}
		// Un sub desconocido tampoco.
		let ghost = AccountId::generate().unwrap();
		assert!(matches!(
			f.enroll.execute(&ghost).await,
			Err(FactorsError::AccountNotActive)
		));
		assert_eq!(
			f.verify
				.execute(&ghost, &code_for(&h, &secret, 0))
				.await
				.unwrap(),
			CodeOutcome::Rejected
		);
		assert_eq!(
			f.use_code
				.execute(&ghost, &text(backup[0].expose()))
				.await
				.unwrap(),
			CodeOutcome::Rejected
		);
	}

	// NFR-006 @BR-026: el secreto se guarda cifrado y ligado a su cuenta
	pub async fn the_secret_is_stored_encrypted_and_bound_to_its_account(h: Harness) {
		let f = with_key(&h);
		let (ana, eva) = (active(&h, ANA).await, active(&h, EVA).await);
		let secret = enrolled(&h, &f, &ana).await;
		let plain = TotpSecret::from_base32(secret.expose()).unwrap();

		let mut tx = h.unit_of_work.begin().await.unwrap();
		let factor = tx
			.second_factors()
			.find(&ana, FactorKind::Totp)
			.await
			.unwrap()
			.unwrap();
		drop(tx);
		let sealed = factor.secret().expect("secreto cifrado");
		let needle = plain.expose_bytes();
		assert!(!sealed.as_bytes().windows(needle.len()).any(|w| w == needle));
		assert!(!format!("{factor:?}").contains(secret.expose()));
		// Se descifra con su cuenta y con ninguna otra.
		assert_eq!(
			f.cipher.decrypt(&ana, sealed).unwrap().expose_bytes(),
			needle
		);
		assert!(f.cipher.decrypt(&eva, sealed).is_err());
		// Con otra clave no se descifra.
		let other_key =
			TotpKey::from_base64("//79/Pv6+fj39vX08/Lx8O/u7ezr6uno5+bl5OPi4eA=").unwrap();
		assert!(
			AesGcmSecretCipher::new(&other_key)
				.decrypt(&ana, sealed)
				.is_err()
		);
	}

	// Sin `IDP_ACCOUNTS_TOTP_KEY` el TOTP falla cerrado, sin escribir nada y
	// sin filtrar detalles; los códigos de respaldo siguen funcionando
	pub async fn without_the_key_totp_fails_closed(h: Harness) {
		let keyed = with_key(&h);
		let f = without_key(&h);
		let id = active(&h, ANA).await;
		let secret = TotpSecret::generate().unwrap().to_base32();
		let code = code_for(&h, &secret, 0);

		for error in [
			f.enroll.execute(&id).await.map(|_| ()).unwrap_err(),
			f.store_totp
				.execute(&id, &secret, &code)
				.await
				.map(|_| ())
				.unwrap_err(),
		] {
			assert!(matches!(error, FactorsError::NotConfigured), "{error:?}");
			let shown = format!("{error} {error:?}");
			assert!(!shown.contains(KEY_B64) && !shown.contains(secret.expose()));
		}
		assert!(
			f.list.execute(&id).await.unwrap().is_empty(),
			"nada se escribió"
		);

		// Con un TOTP ya guardado y la clave retirada, confirmar y verificar
		// también fallan cerrados.
		let enrollment = keyed.enroll.execute(&id).await.unwrap();
		let code = code_for(&h, &enrollment.secret, 0);
		assert!(matches!(
			f.confirm.execute(&id, &code).await,
			Err(FactorsError::NotConfigured)
		));
		keyed.confirm.execute(&id, &code).await.unwrap();
		h.advance(30);
		let next = code_for(&h, &enrollment.secret, 0);
		assert!(matches!(
			f.verify.execute(&id, &next).await,
			Err(FactorsError::NotConfigured)
		));

		// Respaldo y correo no usan la clave.
		let codes = f.generate.execute(&id).await.unwrap();
		assert_eq!(
			f.use_code
				.execute(&id, &text(codes[0].expose()))
				.await
				.unwrap(),
			CodeOutcome::Accepted
		);
	}

	// FR-042 @decisión 12: 10 códigos distintos de 10 caracteres base32; solo
	// se guardan como hash
	pub async fn ten_backup_codes_are_generated_and_stored_only_as_hashes(h: Harness) {
		let f = with_key(&h);
		let id = active(&h, ANA).await;
		let codes = f.generate.execute(&id).await.unwrap();
		assert_eq!(codes.len(), BACKUP_CODE_COUNT);
		assert_eq!(
			codes
				.iter()
				.map(|c| c.expose())
				.collect::<HashSet<_>>()
				.len(),
			BACKUP_CODE_COUNT
		);
		assert!(!format!("{codes:?}").contains(codes[0].expose()));

		let mut tx = h.unit_of_work.begin().await.unwrap();
		let set = tx.backup_codes().find(&id).await.unwrap().unwrap();
		drop(tx);
		assert_eq!(set.entries().len(), BACKUP_CODE_COUNT);
		for (code, entry) in codes.iter().zip(set.entries()) {
			assert!(entry.hash().as_phc().starts_with("$argon2id$"));
			assert!(!entry.hash().as_phc().contains(code.expose()));
			assert!(!entry.is_used());
		}
		assert_eq!(
			h.hasher.hashes.load(Ordering::SeqCst),
			BACKUP_CODE_COUNT,
			"un hash por código"
		);
	}

	// FR-043: un código sin usar se acepta y queda usado; no vuelve a valer
	pub async fn a_backup_code_works_once(h: Harness) {
		let f = with_key(&h);
		let id = active(&h, ANA).await;
		let codes = codes_of(&f.generate.execute(&id).await.unwrap());
		assert_eq!(
			f.use_code.execute(&id, &codes[4]).await.unwrap(),
			CodeOutcome::Accepted
		);
		assert_eq!(
			f.use_code.execute(&id, &codes[4]).await.unwrap(),
			CodeOutcome::Rejected
		);
		// Los demás siguen siendo válidos; en minúsculas y con espacios también.
		let lower = text(&format!(" {} ", codes[5].expose().to_lowercase()));
		assert_eq!(
			f.use_code.execute(&id, &lower).await.unwrap(),
			CodeOutcome::Accepted
		);
		let mut tx = h.unit_of_work.begin().await.unwrap();
		let set = tx.backup_codes().find(&id).await.unwrap().unwrap();
		assert_eq!(set.unused_count(), BACKUP_CODE_COUNT - 2);
	}

	// FR-042: regenerar deja válidos solo los nuevos
	pub async fn regenerating_invalidates_the_previous_codes(h: Harness) {
		let f = with_key(&h);
		let id = active(&h, ANA).await;
		let old = codes_of(&f.generate.execute(&id).await.unwrap());
		let new = codes_of(&f.generate.execute(&id).await.unwrap());
		for code in &old {
			assert_eq!(
				f.use_code.execute(&id, code).await.unwrap(),
				CodeOutcome::Rejected
			);
		}
		for code in &new {
			assert_eq!(
				f.use_code.execute(&id, code).await.unwrap(),
				CodeOutcome::Accepted
			);
		}
	}

	// FR-043 @FR-044: inexistente, de otra cuenta o mal formado → rechazo y
	// ningún código cambia
	pub async fn an_unknown_or_foreign_code_changes_nothing(h: Harness) {
		let f = with_key(&h);
		let (ana, eva) = (active(&h, ANA).await, active(&h, EVA).await);
		let ana_codes = codes_of(&f.generate.execute(&ana).await.unwrap());
		let eva_codes = codes_of(&f.generate.execute(&eva).await.unwrap());

		for (id, code) in [
			(&ana, text("AAAAAAAAAA")),
			(&ana, eva_codes[0].clone()),
			(&ana, text("")),
			(&ana, text("ABC")),
			(&ana, text("AAAAAAAAA1")),
			(&ana, text(&format!("{}{}", ana_codes[0].expose(), "A"))),
		] {
			assert_eq!(
				f.use_code.execute(id, &code).await.unwrap(),
				CodeOutcome::Rejected
			);
		}
		// Una cuenta sin conjunto de códigos tampoco acepta nada.
		let lone = active(&h, "sola@yimall.co").await;
		assert_eq!(
			f.use_code.execute(&lone, &ana_codes[0]).await.unwrap(),
			CodeOutcome::Rejected
		);

		let mut tx = h.unit_of_work.begin().await.unwrap();
		for id in [&ana, &eva] {
			let set = tx.backup_codes().find(id).await.unwrap().unwrap();
			assert_eq!(set.unused_count(), BACKUP_CODE_COUNT);
		}
		assert!(tx.backup_codes().find(&lone).await.unwrap().is_none());
	}

	// El trabajo (10 verificaciones Argon2id) no depende de cuál coincide
	pub async fn every_code_attempt_compares_all_ten_hashes(h: Harness) {
		let f = with_key(&h);
		let id = active(&h, ANA).await;
		let codes = codes_of(&f.generate.execute(&id).await.unwrap());
		let mut work = Vec::new();
		for code in [&codes[0], &codes[9], &text("AAAAAAAAAA"), &codes[0]] {
			let before = h.hasher.verifies.load(Ordering::SeqCst);
			f.use_code.execute(&id, code).await.unwrap();
			work.push(h.hasher.verifies.load(Ordering::SeqCst) - before);
		}
		assert_eq!(work, vec![BACKUP_CODE_COUNT; 4]);
		// Un código mal formado ni siquiera llega al hasher.
		let before = h.hasher.verifies.load(Ordering::SeqCst);
		f.use_code.execute(&id, &text("x")).await.unwrap();
		assert_eq!(h.hasher.verifies.load(Ordering::SeqCst), before);
	}

	// FR-044: el mismo código a la vez → una sola confirmación
	pub async fn the_same_backup_code_twice_at_once_is_accepted_once(h: Harness) {
		let f = with_key(&h);
		let id = active(&h, ANA).await;
		for _ in 0..4 {
			let codes = codes_of(&f.generate.execute(&id).await.unwrap());
			let mut tasks = Vec::new();
			for _ in 0..6 {
				let (use_code, id, code) = (f.use_code.clone(), id.clone(), codes[2].clone());
				tasks.push(tokio::spawn(async move {
					use_code.execute(&id, &code).await.unwrap()
				}));
			}
			let mut accepted = 0;
			for task in tasks {
				if task.await.unwrap() == CodeOutcome::Accepted {
					accepted += 1;
				}
			}
			assert_eq!(accepted, 1, "solo una presentación se acepta");
		}
	}

	// FR-089: el mismo código TOTP a la vez → una sola aceptación
	pub async fn the_same_totp_code_twice_at_once_is_accepted_once(h: Harness) {
		let f = with_key(&h);
		let id = active(&h, ANA).await;
		let secret = enrolled(&h, &f, &id).await;
		for _ in 0..4 {
			h.advance(90);
			let code = code_for(&h, &secret, 0);
			let mut tasks = Vec::new();
			for _ in 0..6 {
				let (verify, id, code) = (f.verify.clone(), id.clone(), code.clone());
				tasks.push(tokio::spawn(async move {
					verify.execute(&id, &code).await.unwrap()
				}));
			}
			let mut accepted = 0;
			for task in tasks {
				if task.await.unwrap() == CodeOutcome::Accepted {
					accepted += 1;
				}
			}
			assert_eq!(accepted, 1, "solo una comprobación se acepta");
		}
	}

	// NFR-008: nada secreto aparece en Debug/Display
	pub async fn nothing_secret_appears_in_debug_output(h: Harness) {
		let f = with_key(&h);
		let id = active(&h, ANA).await;
		let enrollment = f.enroll.execute(&id).await.unwrap();
		let shown = format!("{enrollment:?}");
		assert!(!shown.contains(enrollment.secret.expose()));
		assert!(!shown.contains("otpauth"));
		let codes = f.generate.execute(&id).await.unwrap();
		assert!(!format!("{codes:?}").contains(codes[0].expose()));
		let sealed = f
			.cipher
			.encrypt(&id, &TotpSecret::generate().unwrap())
			.unwrap();
		assert_eq!(format!("{sealed:?}"), "EncryptedSecret(<redacted>)");
	}
}

macro_rules! flow_tests {
	($($name:ident),+ $(,)?) => {
		mod memory {
			use super::*;
			$(
				#[tokio::test(flavor = "multi_thread")]
				async fn $name() {
					let backend = MemoryBackend::new();
					flows::$name(Harness::new(backend.uow())).await;
				}
			)+
		}

		mod postgres {
			use super::*;
			$(
				#[tokio::test(flavor = "multi_thread")]
				async fn $name() {
					let Some(backend) = PgBackend::connect_or_skip(stringify!($name)).await else {
						return;
					};
					flows::$name(Harness::new(backend.uow())).await;
				}
			)+
		}
	};
}

flow_tests!(
	an_account_without_factors_lists_nothing,
	the_email_factor_is_stored_and_listed_without_the_totp_key,
	a_totp_enrollment_is_pending_until_a_valid_code_confirms_it,
	confirming_without_an_enrollment_and_enrolling_twice_are_refused,
	a_new_enrollment_replaces_the_pending_secret,
	the_current_code_is_valid_and_a_stale_or_future_one_is_not,
	the_window_accepts_one_step_before_and_after,
	an_accepted_login_code_cannot_be_reused,
	the_enrollment_confirming_code_cannot_be_reused,
	a_confirmed_totp_is_stored_with_its_used_code,
	only_active_accounts_use_factors,
	the_secret_is_stored_encrypted_and_bound_to_its_account,
	without_the_key_totp_fails_closed,
	ten_backup_codes_are_generated_and_stored_only_as_hashes,
	a_backup_code_works_once,
	regenerating_invalidates_the_previous_codes,
	an_unknown_or_foreign_code_changes_nothing,
	every_code_attempt_compares_all_ten_hashes,
	the_same_backup_code_twice_at_once_is_accepted_once,
	the_same_totp_code_twice_at_once_is_accepted_once,
	nothing_secret_appears_in_debug_output,
);

#[test]
fn the_key_from_the_environment_is_validated_and_never_echoed() {
	let adapters = IdentityAdapters::in_memory();
	// Ausente o vacía: TOTP deshabilitado, sin error.
	assert!(adapters.clone().with_totp_key_from_lookup(|_| None).is_ok());
	assert!(
		adapters
			.clone()
			.with_totp_key_from_lookup(|_| Some("  ".into()))
			.is_ok()
	);
	for (raw, expected) in [
		("no es base64!", TotpKeyError::NotBase64),
		("AAECAwQFBgcICQoLDA0ODw==", TotpKeyError::WrongLength),
	] {
		let error = adapters
			.clone()
			.with_totp_key_from_lookup(|_| Some(raw.to_owned()))
			.map(|_| ())
			.unwrap_err();
		assert_eq!(error, expected);
		assert!(!format!("{error} {error:?}").contains(raw));
	}
	assert!(
		adapters
			.with_totp_key_from_lookup(|_| Some(KEY_B64.to_owned()))
			.is_ok()
	);
}
