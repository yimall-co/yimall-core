//! US-001, US-002 y US-003 (FR-002 a FR-013, BR-003 a BR-007): los casos de
//! uso `RegisterAccount`, `VerifyEmail` y `ResendVerificationCode` con
//! reloj manual, hasher rápido y buzón de desarrollo, ejecutados **siempre**
//! contra memoria y, con `TEST_DATABASE_URL`, contra PostgreSQL (cada prueba
//! en un esquema propio). Sin la variable, las de PostgreSQL se omiten.
//!
//! Por qué hay hashes: el hasher de pruebas solo ahorra el coste de Argon2id;
//! la prueba `with_real_argon2id` usa el hasher real.

#[allow(dead_code)]
#[path = "identity_storage_contract/backends.rs"]
mod backends;
#[path = "identity_storage_contract/harness.rs"]
mod harness;

use std::sync::Arc;
use std::sync::atomic::Ordering;

use backends::{MemoryBackend, PgBackend};
use harness::{Harness, OTHER_PASSWORD, PASSWORD, T0};
use identity_provider::identity_and_accounts::application::{RegisterError, VerifyError};
use identity_provider::identity_and_accounts::domain::{
	AccountId, AccountOrigin, AccountState, BrowserToken, VerificationCode,
};

const ANA: &str = "ana@yimall.co";
const IP: &str = "203.0.113.7";
const OTHER_IP: &str = "198.51.100.9";

mod flows {
	use super::*;

	macro_rules! rejected {
		($result:expr) => {
			assert!(
				matches!($result, Err(VerifyError::Rejected)),
				"debía rechazarse"
			)
		};
	}

	/// Registra `email` y devuelve su token y su código.
	async fn registered(h: &Harness, email: &str) -> (BrowserToken, String) {
		let accepted = h.register(email, None, IP).await.expect("alta");
		(accepted.browser_token, h.last_code(email))
	}

	// US-001 @FR-002 @FR-003 @BR-003 @BR-017
	pub async fn a_valid_registration_creates_a_pending_account_and_sends_a_six_digit_code(
		h: Harness,
	) {
		let accepted = h.register(ANA, Some("ana.gomez"), IP).await.expect("alta");
		let account = h.account(ANA).await.expect("cuenta creada");
		assert_eq!(account.state(), AccountState::Pending);
		assert_eq!(account.origin(), AccountOrigin::SelfRegistration);
		assert!(!account.email_verified());
		assert_eq!(account.id().as_str().as_bytes()[14], b'4');
		assert!(AccountId::restore(account.id().as_str()).is_ok());
		assert_eq!(account.terms().version(), "2026-12");
		assert_eq!(account.terms().accepted_at().epoch_secs(), T0);

		let codes = h.codes_to(ANA);
		assert_eq!(codes.len(), 1);
		assert!(VerificationCode::is_well_formed(&codes[0]));

		// NFR-004, NFR-008: ni la contraseña ni el código ni el token se guardan
		// en claro
		assert!(!account.password_hash().as_phc().contains(PASSWORD));
		let mut tx = h.unit_of_work.begin().await.unwrap();
		let stored = tx
			.verifications()
			.find_by_browser_token(&accepted.browser_token.hash())
			.await
			.unwrap()
			.expect("verificación");
		assert!(!stored.code_hash().as_phc().contains(&codes[0]));
		assert_ne!(
			stored.browser_token_hash().as_str(),
			accepted.browser_token.expose()
		);
	}

	// US-001 @FR-013 @BR-015
	pub async fn registering_without_accepting_the_terms_is_rejected_and_creates_nothing(
		h: Harness,
	) {
		let mut command = Harness::command(ANA, None, PASSWORD, IP);
		command.accept_terms = false;
		let Err(RegisterError::Invalid(rejection)) = h.register_account.execute(command).await
		else {
			panic!("debía rechazarse");
		};
		assert!(rejection.terms_not_accepted);
		assert!(h.account(ANA).await.is_none());
		assert!(h.mail.sent().is_empty());
	}

	// US-001 @FR-014: cada campo inválido, sin crear nada
	pub async fn invalid_data_reports_every_failing_field_and_creates_nothing(h: Harness) {
		let mut command = Harness::command("sin-arroba", Some("ab"), "corta", IP);
		command.profile.given_name = String::new();
		let Err(RegisterError::Invalid(rejection)) = h.register_account.execute(command).await
		else {
			panic!("debía rechazarse");
		};
		let profile = rejection.profile.expect("campos del perfil");
		assert!(profile.issues().len() >= 3);
		assert!(rejection.password.is_some());
		assert!(h.mail.sent().is_empty());
	}

	// US-002 @FR-004
	pub async fn the_code_from_the_same_browser_activates_the_account(h: Harness) {
		let (token, code) = registered(&h, ANA).await;
		h.advance(300);
		h.verify(&token, &code).await.expect("verificado");
		let account = h.account(ANA).await.unwrap();
		assert_eq!(account.state(), AccountState::Active);
		assert!(account.email_verified());
	}

	// US-002 @FR-005 @BR-005
	pub async fn a_code_sent_from_another_browser_is_rejected_and_the_account_stays_pending(
		h: Harness,
	) {
		let (token, code) = registered(&h, ANA).await;
		rejected!(h.verify(&BrowserToken::generate().unwrap(), &code).await);
		rejected!(h.verify_email.execute(None, &code).await);
		assert_eq!(h.account(ANA).await.unwrap().state(), AccountState::Pending);
		// los intentos de otro navegador no gastan los del dueño
		h.verify(&token, &code).await.expect("el dueño verifica");
	}

	// US-002 @FR-006 @BR-004: «mismo mensaje en todos los casos»
	pub async fn every_invalid_code_gets_the_same_rejection(h: Harness) {
		// código incorrecto
		let (token, code) = registered(&h, "uno@yimall.co").await;
		let wrong = if code == "000000" { "000001" } else { "000000" };
		rejected!(h.verify(&token, wrong).await);
		rejected!(h.verify(&token, "12345").await);
		rejected!(h.verify(&token, "abcdef").await);
		// uno incorrecto no invalida el código bueno
		h.verify(&token, &code)
			.await
			.expect("el código sigue vigente");

		// caducado: a los 11 minutos y exactamente a los 10
		for (email, offset) in [("dos@yimall.co", 660), ("tres@yimall.co", 600)] {
			let (token, code) = registered(&h, email).await;
			h.advance(offset);
			rejected!(h.verify(&token, &code).await);
			assert_eq!(
				h.account(email).await.unwrap().state(),
				AccountState::Pending
			);
			h.advance(-offset);
		}
		// el último segundo todavía vale
		let (token, code) = registered(&h, "cuatro@yimall.co").await;
		h.advance(599);
		h.verify(&token, &code)
			.await
			.expect("a los 599 s todavía vale");

		// tras 5 fallos ni el correcto vale; con 4 todavía sí
		let (token, code) = registered(&h, "cinco@yimall.co").await;
		for _ in 0..5 {
			rejected!(h.verify(&token, wrong).await);
		}
		rejected!(h.verify(&token, &code).await);
		assert_eq!(
			h.account("cinco@yimall.co").await.unwrap().state(),
			AccountState::Pending
		);
		let (token, code) = registered(&h, "seis@yimall.co").await;
		for _ in 0..4 {
			rejected!(h.verify(&token, wrong).await);
		}
		h.verify(&token, &code)
			.await
			.expect("con 4 fallos todavía vale");

		// un solo uso
		let (token, code) = registered(&h, "siete@yimall.co").await;
		h.verify(&token, &code).await.expect("primera vez");
		rejected!(h.verify(&token, &code).await);
	}

	// US-002 @FR-007
	pub async fn resending_issues_a_new_code_and_the_previous_one_stops_working(h: Harness) {
		let (token, old) = registered(&h, ANA).await;
		h.resend.execute(Some(&token)).await.expect("reenvío");
		let codes = h.codes_to(ANA);
		assert_eq!(codes.len(), 2);
		let new = codes[1].clone();
		if old != new {
			rejected!(h.verify(&token, &old).await);
		}
		h.verify(&token, &new).await.expect("el código nuevo vale");
	}

	// US-002 @FR-008 @BR-004: 3 envíos cada 15 minutos por correo
	pub async fn at_most_three_codes_are_sent_per_email_every_fifteen_minutes(h: Harness) {
		let (token, _) = registered(&h, ANA).await; // envío 1 (10:00)
		h.advance(300);
		h.resend.execute(Some(&token)).await.unwrap(); // envío 2 (10:05)
		h.advance(300);
		h.resend.execute(Some(&token)).await.unwrap(); // envío 3 (10:10)
		let third = h.last_code(ANA);
		h.advance(60);
		h.resend
			.execute(Some(&token))
			.await
			.expect("misma pantalla"); // 10:11
		assert_eq!(h.codes_to(ANA).len(), 3, "no se envía un cuarto");
		// la pantalla limitada no cambia nada: el tercer código sigue vigente
		let _ = &third;
		// el primer envío sale de la ventana a los 15 minutos exactos
		h.advance(-60); // 10:10
		h.advance(299); // 10:14:59
		h.resend.execute(Some(&token)).await.unwrap();
		assert_eq!(
			h.codes_to(ANA).len(),
			3,
			"a los 14:59 aún hay 3 en la ventana"
		);
		h.advance(1); // 10:15:00
		h.resend.execute(Some(&token)).await.unwrap();
		assert_eq!(h.codes_to(ANA).len(), 4);
	}

	// FR-008: pedir otro código con el límite alcanzado no invalida el vigente
	pub async fn a_limited_resend_keeps_the_current_code_valid(h: Harness) {
		let (token, _) = registered(&h, ANA).await;
		h.resend.execute(Some(&token)).await.unwrap();
		h.resend.execute(Some(&token)).await.unwrap();
		let current = h.last_code(ANA);
		h.resend.execute(Some(&token)).await.unwrap(); // limitado
		assert_eq!(h.codes_to(ANA).len(), 3);
		h.verify(&token, &current)
			.await
			.expect("el vigente sigue valiendo");
	}

	// Reenvío sin cookie o con la de otro navegador: misma respuesta, sin envío
	pub async fn resending_without_the_registration_cookie_sends_nothing(h: Harness) {
		registered(&h, ANA).await;
		h.resend.execute(None).await.expect("misma pantalla");
		h.resend
			.execute(Some(&BrowserToken::generate().unwrap()))
			.await
			.expect("misma pantalla");
		assert_eq!(h.codes_to(ANA).len(), 1);
	}

	// Una cuenta ya verificada no recibe más códigos con su cookie
	pub async fn resending_after_the_email_is_verified_sends_nothing(h: Harness) {
		let (token, code) = registered(&h, ANA).await;
		h.verify(&token, &code).await.expect("verificado");
		h.resend
			.execute(Some(&token))
			.await
			.expect("misma pantalla");
		assert_eq!(h.codes_to(ANA).len(), 1);
		assert_eq!(h.account(ANA).await.unwrap().state(), AccountState::Active);
		rejected!(h.verify(&token, &code).await);
	}

	// FR-081 (primer corte): un fallo de envío no pierde la cuenta ni cuenta
	pub async fn a_failed_send_keeps_the_account_and_is_not_counted(h: Harness) {
		h.fail_sends.store(true, Ordering::SeqCst);
		let accepted = h.register(ANA, None, IP).await.expect("el alta no falla");
		assert!(h.account(ANA).await.is_some());
		assert!(h.codes_to(ANA).is_empty());
		h.fail_sends.store(false, Ordering::SeqCst);
		for _ in 0..4 {
			h.resend
				.execute(Some(&accepted.browser_token))
				.await
				.unwrap();
		}
		// el envío fallido no gastó ninguno de los 3
		assert_eq!(h.codes_to(ANA).len(), 3);
	}

	// US-003 @FR-009 @FR-010 @BR-006
	pub async fn an_existing_account_is_untouched_and_its_owner_is_warned(h: Harness) {
		for (index, state) in [
			AccountState::Active,
			AccountState::Deactivated,
			AccountState::PendingDeletion,
		]
		.into_iter()
		.enumerate()
		{
			let email = format!("u{index}@yimall.co");
			let before = h
				.seed(
					&email,
					Some(&format!("alias{index}")),
					state,
					AccountOrigin::SelfRegistration,
				)
				.await;
			let accepted = h
				.register(&email, Some("otro.alias"), IP)
				.await
				.expect("misma pantalla que un alta nueva");
			assert_eq!(h.notices_to(&email), 1, "{state:?}");
			assert!(h.codes_to(&email).is_empty(), "{state:?}");
			let after = h.account(&email).await.unwrap();
			assert_eq!(after.id(), before.id());
			assert_eq!(after.state(), state);
			assert_eq!(after.password_hash(), before.password_hash());
			assert_eq!(after.profile().alias(), before.profile().alias());
			// la cookie emitida no corresponde a ninguna verificación
			rejected!(h.verify(&accepted.browser_token, "000000").await);
		}
	}

	// US-003 @FR-009 @FR-010 @BR-005 @BR-006
	pub async fn a_pending_account_created_by_an_administrator_is_treated_as_existing(h: Harness) {
		for (index, origin) in [AccountOrigin::AdminCreated, AccountOrigin::Invitation]
			.into_iter()
			.enumerate()
		{
			let email = format!("luis{index}@yimall.co");
			let before = h.seed(&email, None, AccountState::Pending, origin).await;
			h.register(&email, None, IP).await.expect("misma pantalla");
			assert_eq!(h.notices_to(&email), 1);
			assert!(h.codes_to(&email).is_empty());
			let after = h.account(&email).await.unwrap();
			assert_eq!(after.origin(), origin);
			assert_eq!(after.password_hash(), before.password_hash());
			assert_eq!(after.state(), AccountState::Pending);
		}
	}

	// US-003 @FR-011 @BR-005: el alta nueva reemplaza a la pendiente
	pub async fn a_new_registration_replaces_a_self_registered_pending_account(h: Harness) {
		let attacker = h
			.register_account
			.execute(Harness::command(
				ANA,
				Some("intruso"),
				OTHER_PASSWORD,
				OTHER_IP,
			))
			.await
			.expect("alta del atacante");
		let attacker_code = h.last_code(ANA);
		let before = h.account(ANA).await.unwrap();

		let owner = h
			.register_account
			.execute(Harness::command(ANA, Some("ana.gomez"), PASSWORD, IP))
			.await
			.expect("alta de la dueña");
		let after = h.account(ANA).await.unwrap();
		assert_eq!(after.id(), before.id());
		assert_eq!(after.profile().alias().unwrap().as_str(), "ana.gomez");
		assert_ne!(after.password_hash(), before.password_hash());
		assert!(
			h.adapters
				.password_hasher
				.verify(
					&identity_provider::identity_and_accounts::domain::CandidatePassword::for_verification(
						PASSWORD
					),
					after.password_hash()
				)
				.await
				.unwrap(),
			"queda la contraseña de la dueña"
		);
		assert_eq!(h.codes_to(ANA).len(), 2, "se envía un código nuevo");
		let owner_code = h.last_code(ANA);

		// los códigos y enlaces anteriores dejan de valer
		rejected!(h.verify(&attacker.browser_token, &attacker_code).await);
		rejected!(h.verify(&attacker.browser_token, &owner_code).await);
		if attacker_code != owner_code {
			rejected!(h.verify(&owner.browser_token, &attacker_code).await);
		}
		h.verify(&owner.browser_token, &owner_code)
			.await
			.expect("la dueña verifica");

		// el alias «intruso» queda libre
		h.register("otra@yimall.co", Some("intruso"), IP)
			.await
			.expect("el alias liberado se puede usar");
	}

	// US-003 @FR-011: altas simultáneas con el mismo correo
	pub async fn simultaneous_registrations_with_one_email_leave_one_pending_account(h: Harness) {
		let h = Arc::new(h);
		let mut tasks = Vec::new();
		let mut tokens = Vec::new();
		for index in 0..8 {
			let h = Arc::clone(&h);
			tasks.push(tokio::spawn(async move {
				h.register(
					ANA,
					Some(&format!("alias{index}")),
					&format!("203.0.113.{index}"),
				)
				.await
			}));
		}
		for task in tasks {
			tokens.push(task.await.unwrap().expect("misma pantalla").browser_token);
		}
		let account = h.account(ANA).await.expect("una cuenta");
		assert_eq!(account.state(), AccountState::Pending);
		// una sola verificación vigente: solo el último token en confirmar
		let mut live = 0;
		for token in &tokens {
			let mut tx = h.unit_of_work.begin().await.unwrap();
			if tx
				.verifications()
				.find_by_browser_token(&token.hash())
				.await
				.unwrap()
				.is_some()
			{
				live += 1;
			}
		}
		assert_eq!(live, 1);
	}

	// US-003 @FR-012 @BR-007
	pub async fn the_eleventh_registration_from_an_ip_within_an_hour_is_limited(h: Harness) {
		for index in 0..10 {
			h.register(&format!("u{index}@yimall.co"), None, IP)
				.await
				.expect("hasta 10 se permiten");
			h.advance(1);
		}
		// el más antiguo (T0) vence en T0+3600; ahora es T0+10
		let Err(RegisterError::RateLimited { retry_after_secs }) =
			h.register("u10@yimall.co", None, IP).await
		else {
			panic!("el undécimo debía limitarse");
		};
		assert_eq!(retry_after_secs, 3_590);
		assert!(
			h.account("u10@yimall.co").await.is_none(),
			"no se crea nada"
		);
		// la IPv4 mapeada en IPv6 cuenta como la misma
		assert!(matches!(
			h.register("u11@yimall.co", None, "::ffff:203.0.113.7")
				.await,
			Err(RegisterError::RateLimited { .. })
		));
		// otra IP no se ve afectada
		h.register("u12@yimall.co", None, OTHER_IP)
			.await
			.expect("otra IP");
		// la ventana se desliza: a la hora exacta del primero vuelve a haber hueco
		h.advance(3_590);
		h.register("u13@yimall.co", None, IP)
			.await
			.expect("ventana liberada");
	}

	// FR-012: cuenta todo envío de autorregistro, también los inválidos
	pub async fn invalid_submissions_also_count_toward_the_ip_limit(h: Harness) {
		for _ in 0..10 {
			let mut command = Harness::command("mal", None, PASSWORD, IP);
			command.accept_terms = false;
			assert!(matches!(
				h.register_account.execute(command).await,
				Err(RegisterError::Invalid(_))
			));
		}
		assert!(matches!(
			h.register(ANA, None, IP).await,
			Err(RegisterError::RateLimited { .. })
		));
	}

	// FR-016, BR-003: el alias es único sin distinguir mayúsculas y la cuenta
	// pendiente lo ocupa; el de una cuenta borrada queda libre
	pub async fn an_alias_in_use_is_rejected_ignoring_case(h: Harness) {
		h.register(ANA, Some("Ana.Gomez"), IP).await.expect("alta");
		let Err(RegisterError::Invalid(rejection)) = h
			.register("luis@yimall.co", Some("ana.gomez"), OTHER_IP)
			.await
		else {
			panic!("el alias está ocupado");
		};
		assert!(rejection.alias_taken);
		assert!(h.account("luis@yimall.co").await.is_none());
		assert!(h.codes_to("luis@yimall.co").is_empty());

		h.seed(
			"viejo@yimall.co",
			Some("viejo"),
			AccountState::Deleted,
			AccountOrigin::SelfRegistration,
		)
		.await;
		h.register("nuevo@yimall.co", Some("viejo"), OTHER_IP)
			.await
			.expect("el alias de una cuenta borrada queda libre");
	}

	// Carrera de alias con correos distintos: gana una, la otra ve «ocupado»
	pub async fn simultaneous_registrations_with_one_alias_leave_one_account(h: Harness) {
		let h = Arc::new(h);
		let mut tasks = Vec::new();
		for index in 0..4 {
			let h = Arc::clone(&h);
			tasks.push(tokio::spawn(async move {
				h.register(
					&format!("u{index}@yimall.co"),
					Some("carrera"),
					&format!("203.0.113.{index}"),
				)
				.await
			}));
		}
		let mut accepted = 0;
		for task in tasks {
			match task.await.unwrap() {
				Ok(_) => accepted += 1,
				Err(RegisterError::Invalid(rejection)) => assert!(rejection.alias_taken),
				Err(other) => panic!("resultado inesperado: {other:?}"),
			}
		}
		assert_eq!(accepted, 1);
	}

	// NFR-007 (parcial): con o sin cuenta se hace el mismo trabajo caro
	pub async fn the_same_hashing_work_is_done_whether_or_not_the_email_exists(h: Harness) {
		let before = h.hasher.hashes.load(Ordering::SeqCst);
		h.register("nuevo@yimall.co", None, IP).await.unwrap();
		let new_account = h.hasher.hashes.load(Ordering::SeqCst) - before;
		h.seed(
			"viva@yimall.co",
			None,
			AccountState::Active,
			AccountOrigin::SelfRegistration,
		)
		.await;
		let before = h.hasher.hashes.load(Ordering::SeqCst);
		h.register("viva@yimall.co", None, IP).await.unwrap();
		let existing = h.hasher.hashes.load(Ordering::SeqCst) - before;
		assert_eq!(new_account, 2, "contraseña y código");
		assert_eq!(existing, new_account);
	}

	// FR-006: sin verificación también se gasta el tiempo de un hash
	pub async fn a_missing_verification_costs_the_same_hashing_as_a_wrong_code(h: Harness) {
		let (token, _) = registered(&h, ANA).await;
		let before =
			h.hasher.verifies.load(Ordering::SeqCst) + h.hasher.hashes.load(Ordering::SeqCst);
		rejected!(h.verify(&token, "000000").await);
		let wrong = h.hasher.verifies.load(Ordering::SeqCst)
			+ h.hasher.hashes.load(Ordering::SeqCst)
			- before;
		let before =
			h.hasher.verifies.load(Ordering::SeqCst) + h.hasher.hashes.load(Ordering::SeqCst);
		rejected!(h.verify(&BrowserToken::generate().unwrap(), "000000").await);
		let unknown = h.hasher.verifies.load(Ordering::SeqCst)
			+ h.hasher.hashes.load(Ordering::SeqCst)
			- before;
		assert_eq!(wrong, 1);
		assert_eq!(unknown, wrong);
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
	a_valid_registration_creates_a_pending_account_and_sends_a_six_digit_code,
	registering_without_accepting_the_terms_is_rejected_and_creates_nothing,
	invalid_data_reports_every_failing_field_and_creates_nothing,
	the_code_from_the_same_browser_activates_the_account,
	a_code_sent_from_another_browser_is_rejected_and_the_account_stays_pending,
	every_invalid_code_gets_the_same_rejection,
	resending_issues_a_new_code_and_the_previous_one_stops_working,
	at_most_three_codes_are_sent_per_email_every_fifteen_minutes,
	a_limited_resend_keeps_the_current_code_valid,
	resending_without_the_registration_cookie_sends_nothing,
	resending_after_the_email_is_verified_sends_nothing,
	a_failed_send_keeps_the_account_and_is_not_counted,
	an_existing_account_is_untouched_and_its_owner_is_warned,
	a_pending_account_created_by_an_administrator_is_treated_as_existing,
	a_new_registration_replaces_a_self_registered_pending_account,
	simultaneous_registrations_with_one_email_leave_one_pending_account,
	the_eleventh_registration_from_an_ip_within_an_hour_is_limited,
	invalid_submissions_also_count_toward_the_ip_limit,
	an_alias_in_use_is_rejected_ignoring_case,
	simultaneous_registrations_with_one_alias_leave_one_account,
	the_same_hashing_work_is_done_whether_or_not_the_email_exists,
	a_missing_verification_costs_the_same_hashing_as_a_wrong_code,
);

// Con el hasher real (Argon2id): el flujo completo funciona con el coste
// verdadero y el código se guarda como hash Argon2id.
#[tokio::test(flavor = "multi_thread")]
async fn with_real_argon2id_the_full_flow_works_and_hashes_are_argon2id() {
	use identity_provider::identity_and_accounts::infrastructure::Argon2idPasswordHasher;
	let backend = MemoryBackend::new();
	let mut h = Harness::new(backend.uow());
	let adapters = h
		.adapters
		.clone()
		.with_password_hasher(Arc::new(Argon2idPasswordHasher::default()));
	h.register_account = adapters.register_account();
	h.verify_email = adapters.verify_email();
	let accepted = h.register(ANA, None, IP).await.expect("alta");
	let code = h.last_code(ANA);
	let mut tx = h.unit_of_work.begin().await.unwrap();
	let stored = tx
		.verifications()
		.find_by_browser_token(&accepted.browser_token.hash())
		.await
		.unwrap()
		.unwrap();
	drop(tx);
	assert!(stored.code_hash().as_phc().starts_with("$argon2id$"));
	assert!(
		h.account(ANA)
			.await
			.unwrap()
			.password_hash()
			.as_phc()
			.starts_with("$argon2id$")
	);
	h.verify(&accepted.browser_token, &code)
		.await
		.expect("verificado");
	assert_eq!(h.account(ANA).await.unwrap().state(), AccountState::Active);
}
