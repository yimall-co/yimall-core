//! Domain invariants of `authorization` (T-02).

use std::net::IpAddr;

use identity_provider::authorization::domain::*;
use identity_provider::shared_kernel::Timestamp;

const T0: i64 = 1_800_000_000;
const SUB: &str = "7d4f0c1e-3b52-4a0e-9a53-0c4b1f5f2a10";
const SID: &str = "s-1";
const API: &str = "https://api.yimall.co";
const BILLING: &str = "https://billing.yimall.co";
const REDIRECT: &str = "https://app.yimall.co/callback";
// RFC 7636, appendix B.
const VERIFIER: &str = "dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk";
const CHALLENGE: &str = "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM";

fn at(offset: i64) -> Timestamp {
	Timestamp::from_epoch_secs(T0 + offset)
}

fn client(raw: &str) -> ClientId {
	ClientId::parse(raw).unwrap()
}

fn scopes(raw: &str) -> ScopeSet {
	ScopeSet::parse(raw).unwrap()
}

fn catalog() -> ResourceCatalog {
	ResourceCatalog::new(
		vec![
			ResourceServer::new(ResourceUri::parse(API).unwrap(), client("rs-api")),
			ResourceServer::new(ResourceUri::parse(BILLING).unwrap(), client("rs-billing")),
		],
		&ResourceUri::parse(API).unwrap(),
	)
	.unwrap()
}

fn authentication(auth_time: i64, acr: Acr) -> UserAuthentication {
	UserAuthentication {
		sub: Subject::parse(SUB).unwrap(),
		auth_time: at(auth_time),
		acr,
		amr: Amr::new(vec!["pwd".to_owned()]).unwrap(),
		sid: SessionId::parse(SID).unwrap(),
	}
}

fn parameters() -> RequestParameters {
	RequestParameters {
		client_id: client("app-web"),
		redirect_uri: RedirectUri::matching(REDIRECT, &[REDIRECT.to_owned()]).unwrap(),
		state: Some(State::parse("xyz").unwrap()),
		nonce: None,
		code_challenge: CodeChallenge::parse(Some(CHALLENGE), Some("S256")).unwrap(),
		scopes: scopes("openid profile offline_access"),
		resources: catalog().resolve(&[]).unwrap(),
		claims: RequestedClaims::default(),
		prompt: PromptSet::default(),
		max_age: None,
		acr_values: Vec::new(),
		login_hint: None,
		id_token_hint_sub: None,
	}
}

fn pending(parameters: RequestParameters) -> PendingAuthorizationRequest {
	let id = PendingRequestId::from_entropy([1; 32]);
	let binding = BrowserBinding::from_entropy([2; 32]);
	PendingAuthorizationRequest::open(id.hash(), binding.hash(), parameters, at(0))
}

fn code() -> (AuthorizationCode, AuthorizationCodeValue) {
	let value = AuthorizationCodeValue::from_entropy([3; 32]);
	let mut request = pending(parameters());
	request
		.record_authentication(authentication(1, Acr::Pwd), at(1))
		.unwrap();
	let granted = scopes("openid profile offline_access");
	let code = request.issue_code(value.hash(), &granted, at(2)).unwrap();
	(code, value)
}

fn family() -> RefreshFamily {
	RefreshFamily::start(
		NewRefreshFamily {
			id: FamilyId::from_entropy([4; 16]),
			client_id: client("app-web"),
			scopes: scopes("openid profile offline_access"),
			resources: catalog().resolve(&[]).unwrap(),
			claims: RequestedClaims::default(),
			authentication: authentication(0, Acr::Mfa),
			code: AuthorizationCodeValue::from_entropy([3; 32]).hash(),
			token: RefreshTokenValue::from_entropy([5; 32]).hash(),
		},
		at(0),
	)
}

#[test]
fn secrets_are_redacted_and_only_their_hash_is_comparable() {
	let value = AuthorizationCodeValue::from_entropy([7; 32]);
	assert_eq!(value.expose().len(), 43);
	assert!(!format!("{value:?}").contains(value.expose()));
	let hash = value.hash();
	assert!(!format!("{hash:?}").contains(hash.as_str()));
	assert!(
		AuthorizationCodeValue::parse(value.expose())
			.unwrap()
			.hash()
			.matches(&hash)
	);
	assert!(AuthorizationCodeValue::parse("short").is_none());
	assert!(CodeHash::restore("zz").is_err());
}

// FR-011 to FR-013, FR-057, FR-058, BR-002
#[test]
fn pkce_admits_only_s256_and_verifies_the_verifier() {
	let challenge = CodeChallenge::parse(Some(CHALLENGE), Some("S256")).unwrap();
	assert!(challenge.is_met_by(&CodeVerifier::parse(VERIFIER).unwrap()));
	assert!(!challenge.is_met_by(&CodeVerifier::parse(&"a".repeat(43)).unwrap()));
	for method in [None, Some("plain"), Some("S512")] {
		assert!(CodeChallenge::parse(Some(CHALLENGE), method).is_err());
	}
	let padded = format!("{}=", "a".repeat(42));
	for bad in [
		"a".repeat(42),
		"a".repeat(44),
		padded,
		format!("{}+", "a".repeat(42)),
	] {
		assert!(
			CodeChallenge::parse(Some(&bad), Some("S256")).is_err(),
			"{bad}"
		);
	}
	assert!(CodeChallenge::parse(None, Some("S256")).is_err());
	for bad in [
		"a".repeat(42),
		"a".repeat(129),
		format!("{}+", "a".repeat(42)),
	] {
		assert!(CodeVerifier::parse(&bad).is_err());
	}
	assert!(CodeVerifier::parse(&"~".repeat(128)).is_ok());
}

// FR-017 to FR-019, BR-009
#[test]
fn scopes_are_trimmed_to_the_registered_ones() {
	let registered = scopes("openid profile");
	let requested = scopes("openid profile email");
	assert_eq!(
		ScopeSet::resolve(Some(&requested), &registered)
			.unwrap()
			.to_string(),
		"openid profile"
	);
	assert_eq!(ScopeSet::resolve(None, &registered).unwrap(), registered);
	assert_eq!(
		ScopeSet::resolve(Some(&scopes("email offline_access")), &registered),
		Err(ProtocolError::InvalidScope)
	);
	assert!(ScopeSet::parse("a\"b").is_err());
}

// FR-020 to FR-023, BR-011
#[test]
fn resources_come_from_the_catalog_and_can_only_narrow() {
	let catalog = catalog();
	let both = catalog
		.resolve(&[API.to_owned(), BILLING.to_owned()])
		.unwrap();
	assert_eq!(catalog.resolve(&[]).unwrap().to_strings(), [API]);
	for bad in [
		"/api",
		"https://api.yimall.co#x",
		"https://otro.example.com",
	] {
		assert_eq!(
			catalog.resolve(&[bad.to_owned()]),
			Err(ProtocolError::InvalidTarget)
		);
	}
	assert_eq!(
		both.narrow(&[BILLING.to_owned()]).unwrap().to_strings(),
		[BILLING]
	);
	assert_eq!(both.narrow(&[]).unwrap(), both);
	assert_eq!(
		catalog.resolve(&[]).unwrap().narrow(&[BILLING.to_owned()]),
		Err(ProtocolError::InvalidTarget)
	);
	assert!(catalog.is_resource_server(&client("rs-api")));
	assert!(!catalog.is_resource_server(&client("app-web")));
	// FR-075, BR-011
	let issuer = "https://idp.yimall.co";
	assert_eq!(
		Audience::of(&both, &scopes("openid"), issuer).values(),
		[API, BILLING, issuer]
	);
	assert_eq!(
		Audience::of(&both, &scopes("profile"), issuer).values(),
		[API, BILLING]
	);
}

#[test]
fn a_catalog_without_exactly_a_listed_default_is_refused() {
	let server = || ResourceServer::new(ResourceUri::parse(API).unwrap(), client("rs-api"));
	let other = ResourceUri::parse(BILLING).unwrap();
	assert!(ResourceCatalog::new(vec![server()], &other).is_err());
	assert!(ResourceCatalog::new(Vec::new(), &other).is_err());
	let api = ResourceUri::parse(API).unwrap();
	assert!(ResourceCatalog::new(vec![server(), server()], &api).is_err());
}

// FR-014, FR-015, FR-031, FR-123
#[test]
fn request_parameters_are_validated() {
	for bad in ["forzar", "none login", "none create", "none consent"] {
		assert_eq!(PromptSet::parse(bad), Err(ProtocolError::InvalidRequest));
	}
	assert!(
		PromptSet::parse("login consent")
			.unwrap()
			.contains(Prompt::Consent)
	);
	for bad in ["-1", "abc", "1.5", "+5", ""] {
		assert!(MaxAge::parse(bad).is_err(), "{bad}");
	}
	assert_eq!(MaxAge::parse("0").unwrap().secs(), 0);
	assert_eq!(Acr::filter_values("mfa gold"), [Acr::Mfa]);
	assert!(Acr::filter_values("gold silver").is_empty());
	assert!(State::parse(&"a".repeat(512)).is_ok());
	assert!(State::parse(&"a".repeat(513)).is_err());
	assert!(Nonce::parse(&"é".repeat(512)).is_ok());
	assert!(Nonce::parse(&"a".repeat(513)).is_err());
	assert!(
		RedirectUri::matching("https://app.yimall.co/callback/", &[REDIRECT.to_owned()]).is_none()
	);
}

// BR-026, FR-119
#[test]
fn a_pending_request_lives_ten_minutes_and_issues_one_code() {
	let request = pending(parameters());
	assert!(request.is_alive_at(at(599)));
	assert!(!request.is_alive_at(at(600)));

	let mut request = pending(parameters());
	let hash = AuthorizationCodeValue::from_entropy([3; 32]).hash();
	let granted = scopes("openid email");
	assert_eq!(
		request.issue_code(hash.clone(), &granted, at(2)),
		Err(PendingError::NotAuthenticated)
	);
	request
		.record_authentication(authentication(1, Acr::Pwd), at(1))
		.unwrap();
	let code = request.issue_code(hash.clone(), &granted, at(2)).unwrap();
	// FR-042: only what survived the trim and was consented
	assert_eq!(code.data().scopes.to_string(), "openid");
	assert_eq!(
		request.issue_code(hash, &granted, at(2)),
		Err(PendingError::Completed)
	);
	let mut late = pending(parameters());
	assert_eq!(
		late.record_authentication(authentication(1, Acr::Pwd), at(600)),
		Err(PendingError::Expired)
	);
}

// D-02, D-08, FR-034, FR-041
#[test]
fn the_authentication_is_revalidated_against_the_request() {
	let check = |parameters: RequestParameters, auth: UserAuthentication, now: i64| {
		pending(parameters).check_authentication(&auth, at(now))
	};
	assert_eq!(
		check(parameters(), authentication(-900, Acr::Pwd), 5),
		Ok(())
	);

	let mut login = parameters();
	login.prompt = PromptSet::parse("login").unwrap();
	assert_eq!(
		check(login.clone(), authentication(-1, Acr::Pwd), 5),
		Err(AuthenticationGap::Reauthentication)
	);
	assert_eq!(check(login, authentication(0, Acr::Pwd), 5), Ok(()));

	let mut aged = parameters();
	aged.max_age = Some(MaxAge::parse("300").unwrap());
	assert_eq!(
		check(aged.clone(), authentication(-295, Acr::Pwd), 5),
		Ok(())
	);
	assert_eq!(
		check(aged, authentication(-296, Acr::Pwd), 5),
		Err(AuthenticationGap::Reauthentication)
	);
	let mut zero = parameters();
	zero.max_age = Some(MaxAge::parse("0").unwrap());
	assert_eq!(check(zero, authentication(1, Acr::Pwd), 5), Ok(()));

	let mut essential = parameters();
	essential.claims.id_token.push(RequestedClaim {
		name: "acr".to_owned(),
		essential: true,
		values: vec!["mfa".to_owned()],
	});
	assert_eq!(
		check(essential.clone(), authentication(1, Acr::Pwd), 5),
		Err(AuthenticationGap::EssentialAcr)
	);
	assert_eq!(check(essential, authentication(1, Acr::Mfa), 5), Ok(()));

	let mut hinted = parameters();
	hinted.id_token_hint_sub =
		Some(Subject::parse("11111111-1111-4111-8111-111111111111").unwrap());
	assert_eq!(
		check(hinted, authentication(1, Acr::Pwd), 5),
		Err(AuthenticationGap::OtherUser)
	);
}

// FR-045, FR-055 to FR-059, BR-003, D-10
#[test]
fn a_code_is_single_use_and_bound_to_client_redirect_and_verifier() {
	let verifier = CodeVerifier::parse(VERIFIER).unwrap();
	let app = client("app-web");
	let attempt = |code: &mut AuthorizationCode, client: &ClientId, uri: &str, secs: i64| {
		code.redeem(client, uri, &verifier, None, at(secs))
	};
	let (mut code, _) = code();
	assert_eq!(code.data().expires_at, at(62));
	let other = client("app-otra");
	assert_eq!(
		attempt(&mut code, &other, REDIRECT, 3),
		Err(RedemptionError::ClientMismatch)
	);
	assert_eq!(
		attempt(&mut code, &app, "https://app.yimall.co/otra", 3),
		Err(RedemptionError::RedirectUriMismatch)
	);
	assert_eq!(
		attempt(&mut code, &app, REDIRECT, 62),
		Err(RedemptionError::Expired)
	);
	let wrong = CodeVerifier::parse(&"a".repeat(43)).unwrap();
	assert_eq!(
		code.redeem(&app, REDIRECT, &wrong, None, at(3)),
		Err(RedemptionError::PkceMismatch)
	);
	assert_eq!(
		code.redeem(&app, REDIRECT, &verifier, Some(at(2)), at(3)),
		Err(RedemptionError::Revoked)
	);
	assert_eq!(attempt(&mut code, &app, REDIRECT, 61), Ok(()));
	// reuse, even by another client and after expiry
	assert_eq!(
		attempt(&mut code, &other, REDIRECT, 900),
		Err(RedemptionError::Reused)
	);
}

// FR-060, FR-074, BR-004, D-05
#[test]
fn an_access_token_lives_fifteen_minutes_and_is_revoked_once() {
	let mut token = AccessToken::issue(
		NewAccessToken {
			jti: Jti::from_entropy([9; 16]),
			client_id: client("svc-sync"),
			subject: TokenSubject::Client(client("svc-sync")),
			scopes: scopes("ssf.manage"),
			audience: Audience::of(&catalog().resolve(&[]).unwrap(), &scopes("ssf.manage"), "i"),
			origin: AccessTokenOrigin::ClientCredentials,
			authentication: None,
			claims: RequestedClaims::default(),
			id_token_jti: None,
		},
		at(0),
	);
	assert_eq!(token.data().expires_at, at(900));
	assert!(token.is_active(at(899), None));
	assert!(!token.is_active(at(900), None));
	assert!(!token.is_active(at(1), Some(at(0))));
	assert!(token.is_active(at(1), Some(at(-1))));
	assert_eq!(token.pull_events().len(), 1);
	assert!(token.revoke(RevocationCause::ClientRequest, at(1)));
	assert!(!token.revoke(RevocationCause::Administrator, at(2)));
	assert!(!token.is_active(at(1), None));
	let events = token.pull_events();
	assert_eq!(events.len(), 1);
	assert!(matches!(&events[0], TokenEvent::Revoked(r) if r.sub.is_none()));
	assert!(AccessToken::restore(token.data().clone()).is_ok());
	let mut broken = token.data().clone();
	broken.expires_at = broken.issued_at;
	assert!(AccessToken::restore(broken).is_err());
}

// FR-063 to FR-068, BR-006
#[test]
fn a_refresh_family_rotates_detects_reuse_and_never_extends() {
	let first = RefreshTokenValue::from_entropy([5; 32]).hash();
	let second = RefreshTokenValue::from_entropy([6; 32]).hash();
	let third = RefreshTokenValue::from_entropy([7; 32]).hash();
	let app = client("app-web");
	let mut family = family();
	assert_eq!(family.data().expires_at, at(30 * 86_400));
	let narrowed = scopes("openid");
	let wider = scopes("openid email");
	assert_eq!(
		family.rotate(&first, &app, Some(&wider), second.clone(), None, at(1)),
		Err(RefreshError::ScopeExceeded)
	);
	assert_eq!(
		family.rotate(
			&first,
			&client("app-otra"),
			None,
			second.clone(),
			None,
			at(1)
		),
		Err(RefreshError::ClientMismatch)
	);
	assert_eq!(
		family.rotate(&first, &app, Some(&narrowed), second.clone(), None, at(1)),
		Ok(narrowed)
	);
	assert_eq!(family.data().expires_at, at(30 * 86_400));
	assert_eq!(
		family.rotate(
			&first,
			&client("app-otra"),
			None,
			third.clone(),
			None,
			at(2)
		),
		Err(RefreshError::Reused)
	);
	assert_eq!(
		family.rotate(&second, &app, None, third.clone(), None, at(30 * 86_400)),
		Err(RefreshError::Expired)
	);
	assert_eq!(
		family.rotate(&second, &app, None, third.clone(), Some(at(0)), at(3)),
		Err(RefreshError::Revoked)
	);
	assert!(family.revoke(RevocationCause::RefreshTokenReuse, at(3)));
	assert_eq!(
		family.rotate(&second, &app, None, third, None, at(4)),
		Err(RefreshError::Revoked)
	);
	assert!(!family.is_active(at(4), None));
}

// BR-018, US-019
#[test]
fn ten_failures_in_five_minutes_block_the_pair_for_five_minutes() {
	let key = AttemptKey::new("app-web", "203.0.113.10".parse::<IpAddr>().unwrap());
	let mut attempts = TokenAttempts::new(key.clone());
	for index in 0..9 {
		assert!(!attempts.record_failure(at(index)));
	}
	assert!(attempts.record_failure(at(240)));
	assert_eq!(attempts.retry_after(at(539)), Some(300));
	assert_eq!(attempts.retry_after(at(540)), None);

	let mut spread = TokenAttempts::new(key);
	for _ in 0..5 {
		spread.record_failure(at(0));
	}
	for _ in 0..5 {
		assert!(!spread.record_failure(at(360)));
	}
}

// FR-116, FR-139, FR-140
#[test]
fn revocations_are_audited_once_per_user_with_their_clients() {
	let revoked = |client_id: &str, sub: Option<&str>, id: &str| RevokedToken {
		kind: TokenKind::Access,
		identifier: id.to_owned(),
		client_id: client(client_id),
		sub: sub.map(|raw| Subject::parse(raw).unwrap()),
		cause: RevocationCause::AccountDeactivation(Some(AccountState::Deleted)),
		at: at(1),
	};
	let events = AuditEvent::revocations(
		vec![
			revoked("app-web", Some(SUB), "a"),
			revoked("app-movil", Some(SUB), "b"),
			revoked("svc", None, "c"),
		],
		&AuditContext::default(),
	);
	assert_eq!(events.len(), 2);
	assert_eq!(
		events[0].event_type(),
		"tokens_revoked_account_deactivation"
	);
	assert!(events[0].is_published());
	assert!(
		!AuditEvent::new(
			AuditFact::AdministratorOperation {
				administrator: "admin-1".to_owned(),
				operation: AdminOperation::Query,
				filter: TokenFilter::Client(client("app-web")),
			},
			at(1),
			&AuditContext::default(),
		)
		.is_published()
	);
}
