//! Domain <-> SeaORM models. Structures without their own columns are stored
//! as `jsonb`. A row that cannot be read is a storage failure
//! (`Unavailable`), never an error of the caller.

use sea_orm::ActiveValue::{NotSet, Set};
use sea_orm::prelude::DateTimeUtc;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use super::entity::{
	access_token, audit_event, authorization_code, logout_request, outbox_failed_event,
	outbox_message, pending_request, refresh_family, token_attempt,
};
use super::error::corrupt;
use crate::authorization::domain::{
	AccessToken, AccessTokenData, AccessTokenOrigin, AccountState, Acr, AdminOperation, Amr,
	AttemptKey, Audience, AuditEvent, AuditFact, AuthenticationProgress, AuthorizationCode,
	AuthorizationCodeData, BrowserBindingHash, ClientId, CodeChallenge, CodeHash, FamilyId, Jti,
	LogoutRequest, LogoutRequestData, MaxAge, NewAccessToken, NewRefreshFamily, NoUserOutcome,
	Nonce, PendingAuthorizationRequest, PendingRequestData, PendingRequestHash, PromptSet,
	RedirectUri, RefreshFamily, RefreshFamilyData, RefreshTokenHash, RequestParameters,
	RequestedClaim, RequestedClaims, ResourceSet, ResourceUri, Revocation, RevocationCause,
	ScopeSet, SessionId, State, Subject, TokenAttempts, TokenFilter, TokenSubject,
	UserAuthentication,
};
use crate::outbox::{EventId, FailedEvent, OutboxMessage};
use crate::shared_kernel::{DomainError, Timestamp};

pub(super) fn to_datetime(at: Timestamp) -> Result<DateTimeUtc, DomainError> {
	DateTimeUtc::from_timestamp(at.epoch_secs(), 0)
		.ok_or_else(|| DomainError::unavailable("instant out of the range of the storage"))
}

pub(super) fn to_timestamp(at: DateTimeUtc) -> Timestamp {
	Timestamp::from_epoch_secs(at.timestamp())
}

fn optional_datetime(at: Option<Timestamp>) -> Result<Option<DateTimeUtc>, DomainError> {
	at.map(to_datetime).transpose()
}

/// `text` cannot hold NUL, and some of these values are whatever a request
/// claimed.
pub(super) fn storable(raw: &str) -> String {
	raw.replace('\0', "\u{fffd}")
}

pub(super) fn sha256_hex(raw: &str) -> String {
	Sha256::digest(raw.as_bytes())
		.iter()
		.map(|byte| format!("{byte:02x}"))
		.collect()
}

// ---- JSON ------------------------------------------------------------------

fn text(value: &Value, key: &str) -> Result<String, DomainError> {
	value[key].as_str().map(str::to_owned).ok_or_else(corrupt)
}

fn optional_text(value: &Value, key: &str) -> Result<Option<String>, DomainError> {
	match &value[key] {
		Value::Null => Ok(None),
		Value::String(text) => Ok(Some(text.clone())),
		_ => Err(corrupt()),
	}
}

fn list(value: &Value) -> Result<&Vec<Value>, DomainError> {
	value.as_array().ok_or_else(corrupt)
}

pub(super) fn strings(value: &Value) -> Result<Vec<String>, DomainError> {
	list(value)?
		.iter()
		.map(|item| item.as_str().map(str::to_owned).ok_or_else(corrupt))
		.collect()
}

fn scope_set(raw: &str) -> Result<ScopeSet, DomainError> {
	ScopeSet::parse(raw).map_err(|_| corrupt())
}

fn resources(value: &Value) -> Result<ResourceSet, DomainError> {
	let uris = strings(value)?
		.iter()
		.map(|raw| ResourceUri::parse(raw))
		.collect::<Result<Vec<_>, _>>()
		.map_err(|_| corrupt())?;
	ResourceSet::new(uris).map_err(|_| corrupt())
}

fn claims_to_json(claims: &RequestedClaims) -> Value {
	let part = |claims: &[RequestedClaim]| {
		claims
			.iter()
			.map(|c| json!({"name": c.name, "essential": c.essential, "values": c.values}))
			.collect::<Vec<_>>()
	};
	json!({"userinfo": part(&claims.userinfo), "id_token": part(&claims.id_token)})
}

fn claims_from_json(value: &Value) -> Result<RequestedClaims, DomainError> {
	let part = |value: &Value| {
		list(value)?
			.iter()
			.map(|claim| {
				Ok(RequestedClaim {
					name: text(claim, "name")?,
					essential: claim["essential"].as_bool().ok_or_else(corrupt)?,
					values: strings(&claim["values"])?,
				})
			})
			.collect::<Result<Vec<_>, DomainError>>()
	};
	Ok(RequestedClaims {
		userinfo: part(&value["userinfo"])?,
		id_token: part(&value["id_token"])?,
	})
}

// ---- Authentication ----------------------------------------------------------

fn acr(raw: &str) -> Result<Acr, DomainError> {
	Acr::parse(raw).ok_or_else(corrupt)
}

fn authentication(
	sub: &str,
	auth_time: DateTimeUtc,
	acr_value: &str,
	amr: &Value,
	sid: &str,
) -> Result<UserAuthentication, DomainError> {
	Ok(UserAuthentication {
		sub: Subject::parse(sub).map_err(|_| corrupt())?,
		auth_time: to_timestamp(auth_time),
		acr: acr(acr_value)?,
		amr: Amr::new(strings(amr)?).map_err(|_| corrupt())?,
		sid: SessionId::parse(sid).map_err(|_| corrupt())?,
	})
}

// ---- Revocation --------------------------------------------------------------

fn account_state(raw: &str) -> Result<AccountState, DomainError> {
	[
		AccountState::Deactivated,
		AccountState::PendingDeletion,
		AccountState::Deleted,
	]
	.into_iter()
	.find(|state| state.as_str() == raw)
	.ok_or_else(corrupt)
}

type RevocationColumns = (Option<String>, Option<String>, Option<DateTimeUtc>);

fn revocation_columns(revocation: Option<Revocation>) -> Result<RevocationColumns, DomainError> {
	let Some(Revocation { cause, at }) = revocation else {
		return Ok((None, None, None));
	};
	let state = match cause {
		RevocationCause::AccountDeactivation(state) => state.map(|s| s.as_str().to_owned()),
		_ => None,
	};
	Ok((
		Some(cause.as_str().to_owned()),
		state,
		Some(to_datetime(at)?),
	))
}

fn revocation(
	cause: Option<String>,
	state: Option<String>,
	at: Option<DateTimeUtc>,
) -> Result<Option<Revocation>, DomainError> {
	let (Some(cause), Some(at)) = (cause, at) else {
		return Ok(None);
	};
	let deactivation =
		RevocationCause::AccountDeactivation(state.as_deref().map(account_state).transpose()?);
	let cause = [
		RevocationCause::ClientRequest,
		RevocationCause::Administrator,
		RevocationCause::ClientSuspension,
		deactivation,
		RevocationCause::Logout,
		RevocationCause::PasswordRecovery,
		RevocationCause::PasswordChange,
		RevocationCause::SessionExpiration,
		RevocationCause::GrantRevocation,
		RevocationCause::CodeReuse,
		RevocationCause::RefreshTokenReuse,
	]
	.into_iter()
	.find(|known| known.as_str() == cause)
	.ok_or_else(corrupt)?;
	Ok(Some(Revocation {
		cause,
		at: to_timestamp(at),
	}))
}

// ---- Pending requests --------------------------------------------------------

const NO_USER_OUTCOMES: [(NoUserOutcome, &str); 4] = [
	(NoUserOutcome::Cancelled, "cancelled"),
	(NoUserOutcome::LoginRequired, "login_required"),
	(
		NoUserOutcome::AccountSelectionRequired,
		"account_selection_required",
	),
	(NoUserOutcome::InteractionRequired, "interaction_required"),
];

fn parameters_to_json(p: &RequestParameters) -> Value {
	json!({
		"client_id": p.client_id.as_str(),
		"redirect_uri": p.redirect_uri.as_str(),
		"state": p.state.as_ref().map(State::as_str),
		"nonce": p.nonce.as_ref().map(Nonce::as_str),
		"code_challenge": p.code_challenge.as_str(),
		"scopes": p.scopes.to_string(),
		"resources": p.resources.to_strings(),
		"claims": claims_to_json(&p.claims),
		"prompt": p.prompt.iter().map(|v| v.as_str()).collect::<Vec<_>>().join(" "),
		"max_age": p.max_age.map(|v| v.secs()),
		"acr_values": p.acr_values.iter().map(Acr::as_str).collect::<Vec<_>>(),
		"login_hint": p.login_hint,
		"id_token_hint_sub": p.id_token_hint_sub.as_ref().map(Subject::as_str),
	})
}

fn parameters_from_json(v: &Value) -> Result<RequestParameters, DomainError> {
	Ok(RequestParameters {
		client_id: ClientId::parse(&text(v, "client_id")?).map_err(|_| corrupt())?,
		redirect_uri: RedirectUri::restore(&text(v, "redirect_uri")?).map_err(|_| corrupt())?,
		state: optional_text(v, "state")?
			.map(|raw| State::parse(&raw))
			.transpose()
			.map_err(|_| corrupt())?,
		nonce: optional_text(v, "nonce")?
			.map(|raw| Nonce::parse(&raw))
			.transpose()
			.map_err(|_| corrupt())?,
		code_challenge: CodeChallenge::restore(&text(v, "code_challenge")?)
			.map_err(|_| corrupt())?,
		scopes: scope_set(&text(v, "scopes")?)?,
		resources: resources(&v["resources"])?,
		claims: claims_from_json(&v["claims"])?,
		prompt: PromptSet::parse(&text(v, "prompt")?).map_err(|_| corrupt())?,
		max_age: match &v["max_age"] {
			Value::Null => None,
			secs => Some(MaxAge::new(secs.as_u64().ok_or_else(corrupt)?)),
		},
		acr_values: strings(&v["acr_values"])?
			.iter()
			.map(|raw| acr(raw))
			.collect::<Result<_, _>>()?,
		login_hint: optional_text(v, "login_hint")?,
		id_token_hint_sub: optional_text(v, "id_token_hint_sub")?
			.map(|raw| Subject::parse(&raw))
			.transpose()
			.map_err(|_| corrupt())?,
	})
}

fn progress_to_json(progress: &AuthenticationProgress) -> Result<Value, DomainError> {
	Ok(match progress {
		AuthenticationProgress::Waiting => json!({"status": "waiting"}),
		AuthenticationProgress::Authenticated(a) => json!({
			"status": "authenticated",
			"sub": a.sub.as_str(),
			"auth_time": a.auth_time.epoch_secs(),
			"acr": a.acr.as_str(),
			"amr": a.amr.values(),
			"sid": a.sid.as_str(),
		}),
		AuthenticationProgress::NoUser(outcome) => {
			let name = NO_USER_OUTCOMES
				.iter()
				.find(|(known, _)| known == outcome)
				.map(|(_, name)| *name)
				.ok_or_else(corrupt)?;
			json!({"status": "no_user", "outcome": name})
		}
	})
}

fn progress_from_json(v: &Value) -> Result<AuthenticationProgress, DomainError> {
	Ok(match text(v, "status")?.as_str() {
		"waiting" => AuthenticationProgress::Waiting,
		"authenticated" => {
			let auth_time = v["auth_time"].as_i64().ok_or_else(corrupt)?;
			AuthenticationProgress::Authenticated(authentication(
				&text(v, "sub")?,
				to_datetime(Timestamp::from_epoch_secs(auth_time))?,
				&text(v, "acr")?,
				&v["amr"],
				&text(v, "sid")?,
			)?)
		}
		"no_user" => {
			let name = text(v, "outcome")?;
			let outcome = NO_USER_OUTCOMES
				.iter()
				.find(|(_, known)| *known == name)
				.map(|(outcome, _)| *outcome)
				.ok_or_else(corrupt)?;
			AuthenticationProgress::NoUser(outcome)
		}
		_ => return Err(corrupt()),
	})
}

pub(super) fn pending_to_active(
	request: &PendingAuthorizationRequest,
) -> Result<pending_request::ActiveModel, DomainError> {
	let data = request.data();
	Ok(pending_request::ActiveModel {
		id_hash: Set(data.id.as_str().to_owned()),
		browser_hash: Set(data.browser.as_str().to_owned()),
		parameters: Set(parameters_to_json(&data.parameters)),
		authentication: Set(progress_to_json(&data.authentication)?),
		created_at: Set(to_datetime(data.created_at)?),
		completed_at: Set(optional_datetime(data.completed_at)?),
	})
}

pub(super) fn pending_from_model(
	row: pending_request::Model,
) -> Result<PendingAuthorizationRequest, DomainError> {
	PendingAuthorizationRequest::restore(PendingRequestData {
		id: PendingRequestHash::restore(&row.id_hash).map_err(|_| corrupt())?,
		browser: BrowserBindingHash::restore(&row.browser_hash).map_err(|_| corrupt())?,
		parameters: parameters_from_json(&row.parameters)?,
		authentication: progress_from_json(&row.authentication)?,
		created_at: to_timestamp(row.created_at),
		completed_at: row.completed_at.map(to_timestamp),
	})
	.map_err(|_| corrupt())
}

// ---- Logout requests ----------------------------------------------------------

pub(super) fn logout_to_active(
	request: &LogoutRequest,
) -> Result<logout_request::ActiveModel, DomainError> {
	let data = request.data();
	Ok(logout_request::ActiveModel {
		id_hash: Set(data.id.as_str().to_owned()),
		browser_hash: Set(data.browser.as_str().to_owned()),
		client_id: Set(data.client_id.as_ref().map(|id| id.as_str().to_owned())),
		redirect_uri: Set(data
			.redirect_uri
			.as_ref()
			.map(|uri| uri.as_str().to_owned())),
		state: Set(data.state.as_ref().map(|state| state.as_str().to_owned())),
		sub: Set(data.sub.as_ref().map(|sub| sub.as_str().to_owned())),
		logout_hint: Set(data.logout_hint.clone()),
		created_at: Set(to_datetime(data.created_at)?),
		done_at: Set(optional_datetime(data.done_at)?),
		completed_at: Set(optional_datetime(data.completed_at)?),
	})
}

pub(super) fn logout_from_model(row: logout_request::Model) -> Result<LogoutRequest, DomainError> {
	LogoutRequest::restore(LogoutRequestData {
		id: PendingRequestHash::restore(&row.id_hash).map_err(|_| corrupt())?,
		browser: BrowserBindingHash::restore(&row.browser_hash).map_err(|_| corrupt())?,
		client_id: row
			.client_id
			.map(|id| ClientId::parse(&id).map_err(|_| corrupt()))
			.transpose()?,
		redirect_uri: row
			.redirect_uri
			.map(|uri| RedirectUri::restore(&uri).map_err(|_| corrupt()))
			.transpose()?,
		state: row
			.state
			.map(|state| State::parse(&state).map_err(|_| corrupt()))
			.transpose()?,
		sub: row
			.sub
			.map(|sub| Subject::parse(&sub).map_err(|_| corrupt()))
			.transpose()?,
		logout_hint: row.logout_hint,
		created_at: to_timestamp(row.created_at),
		done_at: row.done_at.map(to_timestamp),
		completed_at: row.completed_at.map(to_timestamp),
	})
	.map_err(|_| corrupt())
}

// ---- Authorization codes -----------------------------------------------------

pub(super) fn code_to_active(
	code: &AuthorizationCode,
) -> Result<authorization_code::ActiveModel, DomainError> {
	let data = code.data();
	let user = &data.authentication;
	let (cause, state, revoked_at) = revocation_columns(data.revocation)?;
	Ok(authorization_code::ActiveModel {
		code_hash: Set(data.hash.as_str().to_owned()),
		client_id: Set(data.client_id.as_str().to_owned()),
		redirect_uri: Set(data.redirect_uri.as_str().to_owned()),
		code_challenge: Set(data.code_challenge.as_str().to_owned()),
		scopes: Set(data.scopes.to_string()),
		resources: Set(json!(data.resources.to_strings())),
		nonce: Set(data.nonce.as_ref().map(|n| n.as_str().to_owned())),
		claims: Set(claims_to_json(&data.claims)),
		sub: Set(user.sub.as_str().to_owned()),
		auth_time: Set(to_datetime(user.auth_time)?),
		acr: Set(user.acr.as_str().to_owned()),
		amr: Set(json!(user.amr.values())),
		sid: Set(user.sid.as_str().to_owned()),
		issued_at: Set(to_datetime(data.issued_at)?),
		expires_at: Set(to_datetime(data.expires_at)?),
		redeemed_at: Set(optional_datetime(data.redeemed_at)?),
		revocation_cause: Set(cause),
		revocation_account_state: Set(state),
		revoked_at: Set(revoked_at),
	})
}

pub(super) fn code_from_model(
	row: authorization_code::Model,
) -> Result<AuthorizationCode, DomainError> {
	AuthorizationCode::restore(AuthorizationCodeData {
		hash: CodeHash::restore(&row.code_hash).map_err(|_| corrupt())?,
		client_id: ClientId::parse(&row.client_id).map_err(|_| corrupt())?,
		redirect_uri: RedirectUri::restore(&row.redirect_uri).map_err(|_| corrupt())?,
		code_challenge: CodeChallenge::restore(&row.code_challenge).map_err(|_| corrupt())?,
		scopes: scope_set(&row.scopes)?,
		resources: resources(&row.resources)?,
		nonce: row
			.nonce
			.map(|raw| Nonce::parse(&raw))
			.transpose()
			.map_err(|_| corrupt())?,
		claims: claims_from_json(&row.claims)?,
		authentication: authentication(&row.sub, row.auth_time, &row.acr, &row.amr, &row.sid)?,
		issued_at: to_timestamp(row.issued_at),
		expires_at: to_timestamp(row.expires_at),
		redeemed_at: row.redeemed_at.map(to_timestamp),
		revocation: revocation(
			row.revocation_cause,
			row.revocation_account_state,
			row.revoked_at,
		)?,
	})
	.map_err(|_| corrupt())
}

// ---- Access tokens -------------------------------------------------------------

pub(super) fn access_to_active(
	token: &AccessToken,
) -> Result<access_token::ActiveModel, DomainError> {
	let data = token.data();
	let t = &data.token;
	let user = t.authentication.as_ref();
	let (code, family) = match &t.origin {
		AccessTokenOrigin::AuthorizationCode { code, family } => (Some(code), family.as_ref()),
		AccessTokenOrigin::ClientCredentials => (None, None),
	};
	let (cause, state, revoked_at) = revocation_columns(data.revocation)?;
	Ok(access_token::ActiveModel {
		jti: Set(t.jti.as_str().to_owned()),
		client_id: Set(t.client_id.as_str().to_owned()),
		sub: Set(t.subject.user().map(|s| s.as_str().to_owned())),
		scopes: Set(t.scopes.to_string()),
		audience: Set(json!(t.audience.values())),
		code_hash: Set(code.map(|c| c.as_str().to_owned())),
		family_id: Set(family.map(|f| f.as_str().to_owned())),
		auth_time: Set(optional_datetime(user.map(|u| u.auth_time))?),
		acr: Set(user.map(|u| u.acr.as_str().to_owned())),
		amr: Set(user.map(|u| json!(u.amr.values()))),
		sid: Set(user.map(|u| u.sid.as_str().to_owned())),
		claims: Set(claims_to_json(&t.claims)),
		id_token_jti: Set(t.id_token_jti.as_ref().map(|j| j.as_str().to_owned())),
		issued_at: Set(to_datetime(data.issued_at)?),
		expires_at: Set(to_datetime(data.expires_at)?),
		revocation_cause: Set(cause),
		revocation_account_state: Set(state),
		revoked_at: Set(revoked_at),
	})
}

pub(super) fn access_from_model(row: access_token::Model) -> Result<AccessToken, DomainError> {
	let client_id = ClientId::parse(&row.client_id).map_err(|_| corrupt())?;
	let user = match (&row.sub, row.auth_time, &row.acr, &row.amr, &row.sid) {
		(Some(sub), Some(auth_time), Some(acr), Some(amr), Some(sid)) => {
			Some(authentication(sub, auth_time, acr, amr, sid)?)
		}
		(None, None, None, None, None) => None,
		_ => return Err(corrupt()),
	};
	let origin = match row.code_hash {
		Some(code) => AccessTokenOrigin::AuthorizationCode {
			code: CodeHash::restore(&code).map_err(|_| corrupt())?,
			family: row
				.family_id
				.map(|raw| FamilyId::parse(&raw))
				.transpose()
				.map_err(|_| corrupt())?,
		},
		None => AccessTokenOrigin::ClientCredentials,
	};
	AccessToken::restore(AccessTokenData {
		token: NewAccessToken {
			jti: Jti::parse(&row.jti).map_err(|_| corrupt())?,
			subject: user.as_ref().map_or_else(
				|| TokenSubject::Client(client_id.clone()),
				|u| TokenSubject::User(u.sub.clone()),
			),
			client_id,
			scopes: scope_set(&row.scopes)?,
			audience: Audience::restore(strings(&row.audience)?).map_err(|_| corrupt())?,
			origin,
			authentication: user,
			claims: claims_from_json(&row.claims)?,
			id_token_jti: row
				.id_token_jti
				.map(|raw| Jti::parse(&raw))
				.transpose()
				.map_err(|_| corrupt())?,
		},
		issued_at: to_timestamp(row.issued_at),
		expires_at: to_timestamp(row.expires_at),
		revocation: revocation(
			row.revocation_cause,
			row.revocation_account_state,
			row.revoked_at,
		)?,
	})
	.map_err(|_| corrupt())
}

// ---- Refresh families ----------------------------------------------------------

pub(super) fn family_to_active(
	family: &RefreshFamily,
) -> Result<refresh_family::ActiveModel, DomainError> {
	let data = family.data();
	let f = &data.family;
	let user = &f.authentication;
	let (cause, state, revoked_at) = revocation_columns(data.revocation)?;
	Ok(refresh_family::ActiveModel {
		id: Set(f.id.as_str().to_owned()),
		client_id: Set(f.client_id.as_str().to_owned()),
		scopes: Set(f.scopes.to_string()),
		resources: Set(json!(f.resources.to_strings())),
		claims: Set(claims_to_json(&f.claims)),
		sub: Set(user.sub.as_str().to_owned()),
		auth_time: Set(to_datetime(user.auth_time)?),
		acr: Set(user.acr.as_str().to_owned()),
		amr: Set(json!(user.amr.values())),
		sid: Set(user.sid.as_str().to_owned()),
		code_hash: Set(f.code.as_str().to_owned()),
		created_at: Set(to_datetime(data.created_at)?),
		expires_at: Set(to_datetime(data.expires_at)?),
		revocation_cause: Set(cause),
		revocation_account_state: Set(state),
		revoked_at: Set(revoked_at),
	})
}

/// `current` is the digest of the current token, kept in `refresh_tokens`.
pub(super) fn family_from_model(
	row: refresh_family::Model,
	current: &str,
) -> Result<RefreshFamily, DomainError> {
	RefreshFamily::restore(RefreshFamilyData {
		family: NewRefreshFamily {
			id: FamilyId::parse(&row.id).map_err(|_| corrupt())?,
			client_id: ClientId::parse(&row.client_id).map_err(|_| corrupt())?,
			scopes: scope_set(&row.scopes)?,
			resources: resources(&row.resources)?,
			claims: claims_from_json(&row.claims)?,
			authentication: authentication(&row.sub, row.auth_time, &row.acr, &row.amr, &row.sid)?,
			code: CodeHash::restore(&row.code_hash).map_err(|_| corrupt())?,
			token: RefreshTokenHash::restore(current).map_err(|_| corrupt())?,
		},
		created_at: to_timestamp(row.created_at),
		expires_at: to_timestamp(row.expires_at),
		revocation: revocation(
			row.revocation_cause,
			row.revocation_account_state,
			row.revoked_at,
		)?,
	})
	.map_err(|_| corrupt())
}

// ---- Token attempts ------------------------------------------------------------

pub(super) fn attempts_to_active(
	attempts: &TokenAttempts,
) -> Result<token_attempt::ActiveModel, DomainError> {
	let failures = attempts.failures();
	Ok(token_attempt::ActiveModel {
		client_id: Set(storable(attempts.key().client_id())),
		ip: Set(attempts.key().ip().to_string()),
		failures: Set(json!(
			failures
				.iter()
				.map(Timestamp::epoch_secs)
				.collect::<Vec<_>>()
		)),
		blocked_until: Set(optional_datetime(attempts.blocked_until())?),
		last_failure_at: Set(optional_datetime(failures.iter().max().copied())?),
	})
}

pub(super) fn attempts_from_model(
	key: &AttemptKey,
	row: token_attempt::Model,
) -> Result<TokenAttempts, DomainError> {
	let failures = list(&row.failures)?
		.iter()
		.map(|at| {
			at.as_i64()
				.map(Timestamp::from_epoch_secs)
				.ok_or_else(corrupt)
		})
		.collect::<Result<_, _>>()?;
	Ok(TokenAttempts::restore(
		key.clone(),
		failures,
		row.blocked_until.map(to_timestamp),
	))
}

// ---- Audit ---------------------------------------------------------------------

pub(super) fn audit_to_active(event: &AuditEvent) -> Result<audit_event::ActiveModel, DomainError> {
	let mut client_id = None;
	let mut sub = None;
	let mut cause = None;
	let mut actor = None;
	let details = match event.fact() {
		AuditFact::Issued(token) => {
			client_id = Some(token.client_id.as_str().to_owned());
			sub = token.sub.as_ref().map(|s| s.as_str().to_owned());
			json!({
				"token_type": token.kind.as_str(),
				"id": token.identifier,
				"scopes": token.scopes.to_string(),
				"audience": token.audience,
			})
		}
		AuditFact::CodeIssued {
			client_id: client,
			sub: who,
			scopes,
			audience,
		} => {
			client_id = Some(client.as_str().to_owned());
			sub = Some(who.as_str().to_owned());
			json!({"scopes": scopes.to_string(), "audience": audience})
		}
		AuditFact::Revoked {
			cause: why,
			sub: who,
			tokens,
		} => {
			cause = Some(why.as_str().to_owned());
			sub = who.as_ref().map(|s| s.as_str().to_owned());
			client_id = tokens
				.first()
				.filter(|first| tokens.iter().all(|t| t.client_id == first.client_id))
				.map(|t| t.client_id.as_str().to_owned());
			let state = match why {
				RevocationCause::AccountDeactivation(state) => state.map(|s| s.as_str()),
				_ => None,
			};
			json!({
				"account_state": state,
				"tokens": tokens
					.iter()
					.map(|t| json!({
						"type": t.kind.as_str(),
						"id": t.identifier,
						"client_id": t.client_id.as_str(),
					}))
					.collect::<Vec<_>>(),
			})
		}
		AuditFact::Rejected {
			client_id: received,
			..
		} => {
			client_id = received.as_deref().map(storable);
			json!({})
		}
		AuditFact::AdministratorOperation {
			administrator,
			operation,
			filter,
		} => {
			actor = Some(storable(administrator));
			match filter {
				TokenFilter::Client(client) => client_id = Some(client.as_str().to_owned()),
				TokenFilter::User(user) => sub = Some(user.as_str().to_owned()),
			}
			let operation = match operation {
				AdminOperation::Query => "query",
				AdminOperation::Revoke => "revoke",
			};
			json!({"operation": operation})
		}
	};
	let context = event.context();
	Ok(audit_event::ActiveModel {
		id: NotSet,
		event_type: Set(event.event_type()),
		occurred_at: Set(to_datetime(event.occurred_at())?),
		client_id: Set(client_id),
		sub: Set(sub),
		cause: Set(cause),
		actor: Set(actor),
		ip: Set(context.ip.map(|ip| ip.to_canonical().to_string())),
		correlation_id: Set(context.correlation_id.as_deref().map(storable)),
		details: Set(details),
	})
}

// ---- Outbox --------------------------------------------------------------------

fn version(raw: i16) -> Result<u16, DomainError> {
	u16::try_from(raw).map_err(|_| corrupt())
}

pub(super) fn message_from_model(row: outbox_message::Model) -> Result<OutboxMessage, DomainError> {
	Ok(OutboxMessage {
		seq: row.seq,
		event_id: EventId::parse(&row.event_id).map_err(|_| corrupt())?,
		schema_version: version(row.schema_version)?,
		event_type: row.event_type,
		aggregate_type: row.aggregate_type,
		aggregate_id: row.aggregate_id,
		payload: row.payload,
		occurred_at: to_timestamp(row.occurred_at),
	})
}

pub(super) fn failed_from_model(
	row: outbox_failed_event::Model,
) -> Result<FailedEvent, DomainError> {
	Ok(FailedEvent {
		event_id: EventId::parse(&row.event_id).map_err(|_| corrupt())?,
		subscriber: row.subscriber,
		schema_version: version(row.schema_version)?,
		event_type: row.event_type,
		aggregate_type: row.aggregate_type,
		aggregate_id: row.aggregate_id,
		payload: row.payload,
		occurred_at: to_timestamp(row.occurred_at),
		reason: row.reason,
		failed_at: to_timestamp(row.failed_at),
	})
}
