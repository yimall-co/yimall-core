//! Las páginas «Mi cuenta» (US-006 a US-009): un cliente OpenID Connect propio
//! servido por el mismo proceso (BR-018).
//!
//! Rutas: `GET /account` (datos y aplicaciones), `GET /account/callback`,
//! `POST /account/profile`, `GET` y `POST /account/email`, `…/email/code` y
//! `POST …/email/resend`, `GET` y `POST /account/password`, `GET` y
//! `POST /account/deletion` y `…/deletion/cancel`,
//! `POST /account/applications/revoke` y `GET /account/style.css`.
//!
//! Un envío correcto responde 303 a una página que se puede recargar; un error
//! del formulario se muestra en la misma respuesta.

mod api;
mod markup;
mod session;
mod view;

use std::net::SocketAddr;
use std::sync::Arc;

use axum::Router;
use axum::extract::{ConnectInfo, DefaultBodyLimit, FromRequestParts, RawForm, RawQuery, State};
use axum::http::request::Parts;
use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use axum::middleware;
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use url::form_urlencoded;

pub use session::{LOGIN_COOKIE, SESSION_COOKIE};

use self::session::{AllowedOrigin, Login, Target};
use self::view::{Done, Home, ProfileProblem};
use super::security_headers::{apply_common_headers, no_store};
use super::user_agent_of;
use crate::identity_and_accounts::application::ports::{
	AccountSignIn, Clock, ConnectedApplications, PageSession, RedeemError, SENSITIVE_MAX_AGE_SECS,
};
use crate::identity_and_accounts::application::{
	EmailChangeError, EmailConfirmationError, ListSecondFactors, MyAccount, MyAccountError,
	OwnDeletionError, PasswordChangeError, ProfileEdit, ProfileEditError,
};
use crate::identity_and_accounts::domain::{
	DELETION_GRACE_SECS, RequestContext, SecretText, SourceIp,
};
use crate::shared_kernel::DomainError;

pub const ACCOUNT_PATH: &str = "/account";
/// La `redirect_uri` del cliente, tras el emisor.
pub const CALLBACK_PATH: &str = "/account/callback";
/// La página del enlace de cancelación, tras el emisor.
pub const CANCEL_DELETION_PATH: &str = "/account/deletion/cancel";
pub(super) const STYLESHEET_PATH: &str = "/account/style.css";

const MAX_BODY_BYTES: usize = 64 * 1024;

pub struct AccountPagesPorts {
	pub my_account: MyAccount,
	pub sign_in: Arc<dyn AccountSignIn>,
	pub applications: Arc<dyn ConnectedApplications>,
	pub factors: ListSecondFactors,
	pub clock: Arc<dyn Clock>,
}

#[derive(Clone)]
pub struct AccountPagesState {
	ports: Arc<AccountPagesPorts>,
	origin: AllowedOrigin,
}

impl AccountPagesState {
	pub fn new(ports: AccountPagesPorts, issuer: &str) -> Self {
		Self {
			ports: Arc::new(ports),
			origin: AllowedOrigin::from_issuer(issuer),
		}
	}
}

pub fn build_account_pages_router(state: AccountPagesState) -> Router {
	let api = api::routes()
		.layer(DefaultBodyLimit::max(MAX_BODY_BYTES))
		.layer(middleware::map_response(no_store));
	let pages = Router::new()
		.route(ACCOUNT_PATH, get(home))
		.route(CALLBACK_PATH, get(callback))
		.route("/account/profile", post(save_profile))
		.route("/account/email", get(email).post(request_email))
		.route("/account/email/code", get(email_code).post(confirm_email))
		.route("/account/email/resend", post(resend_email))
		.route("/account/password", get(password).post(change_password))
		.route("/account/deletion", get(deletion).post(delete_account))
		.route(CANCEL_DELETION_PATH, get(cancel_page).post(cancel))
		.route("/account/applications/revoke", post(revoke_access))
		.layer(DefaultBodyLimit::max(MAX_BODY_BYTES))
		.layer(middleware::map_response(no_store));
	Router::new()
		.route(STYLESHEET_PATH, get(stylesheet))
		.merge(pages)
		.merge(api)
		.layer(middleware::map_response(apply_common_headers))
		.with_state(state)
}

async fn stylesheet() -> impl IntoResponse {
	(
		[
			(header::CONTENT_TYPE, "text/css; charset=utf-8"),
			(header::CACHE_CONTROL, "public, max-age=3600"),
		],
		include_str!("style.css"),
	)
}

/// Lo que toda página mira de la petición.
struct Visit {
	headers: HeaderMap,
	address: Option<SocketAddr>,
}

impl<S: Send + Sync> FromRequestParts<S> for Visit {
	type Rejection = std::convert::Infallible;

	async fn from_request_parts(parts: &mut Parts, _: &S) -> Result<Self, Self::Rejection> {
		Ok(Self {
			headers: parts.headers.clone(),
			address: parts
				.extensions
				.get::<ConnectInfo<SocketAddr>>()
				.map(|ConnectInfo(address)| *address),
		})
	}
}

impl Visit {
	fn context(&self) -> RequestContext {
		let mut context = RequestContext::none();
		if let Some(address) = self.address {
			context = context.with_ip(SourceIp::from_socket(address));
		}
		match user_agent_of(&self.headers) {
			Some(raw) => context.with_user_agent(&raw),
			None => context,
		}
	}
}

/// Quien abrió la página, ya comprobado en `authorization`.
struct Signed {
	token: SecretText,
	session: PageSession,
}

impl Signed {
	fn csrf(&self) -> String {
		session::csrf_token(&self.token)
	}
}

/// Los campos de un formulario; el primero de uno repetido.
struct Fields(Vec<(String, String)>);

impl Fields {
	fn read(body: &[u8]) -> Self {
		Self(form_urlencoded::parse(body).into_owned().collect())
	}

	fn get(&self, name: &str) -> &str {
		self.0
			.iter()
			.find(|(known, _)| known == name)
			.map_or("", |(_, value)| value)
	}
}

fn see_other(location: &str) -> Response {
	let mut response = StatusCode::SEE_OTHER.into_response();
	match HeaderValue::from_str(location) {
		Ok(location) => {
			response.headers_mut().insert(header::LOCATION, location);
			response
		}
		Err(_) => view::unavailable(),
	}
}

fn with_cookies<const N: usize>(mut response: Response, cookies: [HeaderValue; N]) -> Response {
	for cookie in cookies {
		response.headers_mut().append(header::SET_COOKIE, cookie);
	}
	response
}

fn unavailable<E: std::fmt::Display>(_: E) -> Response {
	// Sin el detalle: podría llevar datos de una dependencia.
	eprintln!("identity-and-accounts: una página de cuenta no está disponible");
	view::unavailable()
}

// Un rechazo es la respuesta que ve el navegador.
#[allow(clippy::result_large_err)]
impl AccountPagesState {
	/// FR-020, FR-132: otra vuelta por `authorization`.
	fn sign_in(&self, target: Target, recent: bool, second_factor: bool) -> Response {
		let Ok(login) = Login::start(target) else {
			return view::unavailable();
		};
		let location = self
			.ports
			.sign_in
			.authorization_location(&login.attempt(recent, second_factor));
		with_cookies(see_other(&location), [login.set_cookie()])
	}

	/// La sesión de la cookie, si sigue activa (FR-131).
	async fn open_session(&self, visit: &Visit) -> Result<Option<Signed>, DomainError> {
		let Some(token) = session::session_token(&visit.headers) else {
			return Ok(None);
		};
		let session = self.ports.sign_in.session(&token).await?;
		Ok(session.map(|session| Signed { token, session }))
	}

	async fn has_factor(&self, signed: &Signed) -> Result<bool, DomainError> {
		let factors = self
			.ports
			.factors
			.execute(&signed.session.sub)
			.await
			.map_err(|error| DomainError::unavailable(error.to_string()))?;
		Ok(!factors.is_empty())
	}

	/// BR-011: con 300 segundos exactos todavía vale.
	fn is_recent(&self, signed: &Signed, has_factor: bool) -> bool {
		let age = self.ports.clock.now().epoch_secs() - signed.session.auth_time.epoch_secs();
		age <= SENSITIVE_MAX_AGE_SECS && (signed.session.second_factor || !has_factor)
	}

	/// La sesión, o la respuesta que lleva a iniciarla.
	async fn signed(&self, visit: &Visit, target: Target) -> Result<Signed, Response> {
		match self.open_session(visit).await {
			Ok(Some(signed)) => Ok(signed),
			Ok(None) => Err(self.sign_in(target, false, false)),
			Err(error) => Err(unavailable(error)),
		}
	}

	/// Como `signed`, para **iniciar** una operación sensible (FR-023).
	async fn recently_signed(&self, visit: &Visit, target: Target) -> Result<Signed, Response> {
		let signed = self.signed(visit, target).await?;
		let has_factor = self.has_factor(&signed).await.map_err(unavailable)?;
		if !self.is_recent(&signed, has_factor) {
			return Err(self.sign_in(target, true, has_factor));
		}
		Ok(signed)
	}

	/// NFR-011: el formulario lo mostró esta sesión, en este sitio.
	fn checked(&self, visit: &Visit, signed: &Signed, fields: &Fields) -> Result<(), Response> {
		let valid = self.origin.sent(&visit.headers)
			&& session::csrf_matches(&signed.token, fields.get("csrf_token"));
		valid.then_some(()).ok_or_else(view::rejected_form)
	}

	fn account_error(&self, error: MyAccountError) -> Response {
		match error {
			// Dejó de estar activa: `authorization` dirá qué pasa.
			MyAccountError::NotActive => self.sign_in(Target::Home, false, false),
			MyAccountError::Unavailable(error) => unavailable(error),
		}
	}

	async fn home_page(
		&self,
		signed: &Signed,
		edited: Option<&ProfileEdit>,
		problem: &ProfileProblem,
		done: Option<Done>,
	) -> Response {
		let account = match self.ports.my_account.view(&signed.session.sub).await {
			Ok(account) => account,
			Err(error) => return self.account_error(error),
		};
		// FR-135: sin `consent-and-grants` se muestra lo demás.
		let applications = self.ports.applications.list(&signed.token).await.ok();
		view::home(&Home {
			csrf: &signed.csrf(),
			account: &account,
			edited,
			problem,
			applications: &applications,
			done,
		})
	}
}

/// Devuelve la respuesta de rechazo de un `Result`.
macro_rules! or_return {
	($outcome:expr) => {
		match $outcome {
			Ok(value) => value,
			Err(response) => return response,
		}
	};
}

async fn home(
	State(state): State<AccountPagesState>,
	RawQuery(query): RawQuery,
	visit: Visit,
) -> Response {
	let signed = or_return!(state.signed(&visit, Target::Home).await);
	let done = Done::parse(Fields::read(query.unwrap_or_default().as_bytes()).get("done"));
	state
		.home_page(&signed, None, &ProfileProblem::default(), done)
		.await
}

/// FR-131: la vuelta de `authorization`.
async fn callback(
	State(state): State<AccountPagesState>,
	RawQuery(query): RawQuery,
	visit: Visit,
) -> Response {
	let forget = || session::clear(LOGIN_COOKIE);
	let answer = Fields::read(query.unwrap_or_default().as_bytes());
	let Some(login) = Login::from_cookie(&visit.headers) else {
		return view::sign_in_failed();
	};
	let same = crate::shared_kernel::constant_time_eq(
		login.state().as_bytes(),
		answer.get("state").as_bytes(),
	);
	let code = answer.get("code");
	if !same || code.is_empty() {
		return with_cookies(view::sign_in_failed(), [forget()]);
	}
	let redeemed = state
		.ports
		.sign_in
		.redeem(
			code,
			&login.verifier(),
			&login.nonce(),
			visit.address.map(|address| address.ip()),
		)
		.await;
	match redeemed {
		Ok(token) => with_cookies(
			see_other(login.target().path()),
			[session::set_session(&token), forget()],
		),
		Err(RedeemError::Rejected) => with_cookies(view::sign_in_failed(), [forget()]),
		Err(RedeemError::Unavailable) => with_cookies(view::unavailable(), [forget()]),
	}
}

async fn save_profile(
	State(state): State<AccountPagesState>,
	visit: Visit,
	RawForm(body): RawForm,
) -> Response {
	let signed = or_return!(state.signed(&visit, Target::Home).await);
	let fields = Fields::read(&body);
	or_return!(state.checked(&visit, &signed, &fields));
	let edit = ProfileEdit {
		given_name: fields.get("given_name").to_owned(),
		family_name: fields.get("family_name").to_owned(),
		birth_date: fields.get("birth_date").to_owned(),
		alias: fields.get("alias").to_owned(),
		phone: fields.get("phone").to_owned(),
	};
	let saved = state
		.ports
		.my_account
		.update_profile(&signed.session.sub, &edit, &visit.context())
		.await;
	let problem = match saved {
		Ok(()) => return see_other("/account?done=profile"),
		Err(ProfileEditError::Invalid(invalid)) => ProfileProblem {
			invalid: Some(invalid),
			alias_taken: false,
		},
		Err(ProfileEditError::AliasTaken) => ProfileProblem {
			invalid: None,
			alias_taken: true,
		},
		Err(ProfileEditError::Account(error)) => return state.account_error(error),
	};
	state.home_page(&signed, Some(&edit), &problem, None).await
}

async fn email_page(
	state: &AccountPagesState,
	signed: &Signed,
	typed: &str,
	error: Option<&str>,
) -> Response {
	match state.ports.my_account.view(&signed.session.sub).await {
		Ok(account) => view::email(
			&signed.csrf(),
			account.profile.email().as_str(),
			typed,
			error,
		),
		Err(error) => state.account_error(error),
	}
}

async fn email(State(state): State<AccountPagesState>, visit: Visit) -> Response {
	let signed = or_return!(state.recently_signed(&visit, Target::Email).await);
	email_page(&state, &signed, "", None).await
}

async fn request_email(
	State(state): State<AccountPagesState>,
	visit: Visit,
	RawForm(body): RawForm,
) -> Response {
	let signed = or_return!(state.recently_signed(&visit, Target::Email).await);
	let fields = Fields::read(&body);
	or_return!(state.checked(&visit, &signed, &fields));
	let typed = fields.get("email");
	let requested = state
		.ports
		.my_account
		.request_email_change(&signed.session.sub, typed, &visit.context())
		.await;
	let error = match requested {
		Ok(()) => return see_other("/account/email/code"),
		Err(EmailChangeError::Invalid) => "Escribe un correo válido.",
		Err(EmailChangeError::Current) => "Ya es el correo de tu cuenta.",
		Err(EmailChangeError::Account(error)) => return state.account_error(error),
	};
	email_page(&state, &signed, typed, Some(error)).await
}

/// La pantalla del código, o la de pedirlo si no hay ningún cambio pendiente.
async fn code_page(state: &AccountPagesState, signed: &Signed, error: Option<&str>) -> Response {
	match state
		.ports
		.my_account
		.pending_email(&signed.session.sub)
		.await
	{
		Ok(Some(pending)) => view::email_code(&signed.csrf(), pending.as_str(), error),
		Ok(None) => see_other(Target::Email.path()),
		Err(error) => unavailable(error),
	}
}

async fn email_code(State(state): State<AccountPagesState>, visit: Visit) -> Response {
	let signed = or_return!(state.signed(&visit, Target::Email).await);
	code_page(&state, &signed, None).await
}

async fn confirm_email(
	State(state): State<AccountPagesState>,
	visit: Visit,
	RawForm(body): RawForm,
) -> Response {
	let signed = or_return!(state.signed(&visit, Target::Email).await);
	let fields = Fields::read(&body);
	or_return!(state.checked(&visit, &signed, &fields));
	let confirmed = state
		.ports
		.my_account
		.confirm_email_change(
			&signed.session.sub,
			fields.get("code").trim(),
			&visit.context(),
		)
		.await;
	match confirmed {
		Ok(()) => see_other("/account?done=email"),
		Err(EmailConfirmationError::Rejected) => {
			code_page(&state, &signed, Some("El código no es válido o caducó.")).await
		}
		// FR-101: el texto es el de la SPEC.
		Err(EmailConfirmationError::Taken) => {
			email_page(
				&state,
				&signed,
				"",
				Some("no se pudo cambiar el correo; inténtalo con otro"),
			)
			.await
		}
		Err(EmailConfirmationError::Account(error)) => state.account_error(error),
	}
}

/// FR-008: la misma pantalla, se envíe o no.
async fn resend_email(
	State(state): State<AccountPagesState>,
	visit: Visit,
	RawForm(body): RawForm,
) -> Response {
	let signed = or_return!(state.signed(&visit, Target::Email).await);
	or_return!(state.checked(&visit, &signed, &Fields::read(&body)));
	let resent = state
		.ports
		.my_account
		.resend_email_code(&signed.session.sub, &visit.context())
		.await;
	match resent {
		Err(EmailChangeError::Account(error)) => state.account_error(error),
		_ => see_other("/account/email/code"),
	}
}

async fn password(State(state): State<AccountPagesState>, visit: Visit) -> Response {
	let signed = or_return!(state.recently_signed(&visit, Target::Password).await);
	view::password(&signed.csrf(), None)
}

async fn change_password(
	State(state): State<AccountPagesState>,
	visit: Visit,
	RawForm(body): RawForm,
) -> Response {
	let signed = or_return!(state.recently_signed(&visit, Target::Password).await);
	let fields = Fields::read(&body);
	or_return!(state.checked(&visit, &signed, &fields));
	let changed = state
		.ports
		.my_account
		.change_password(
			&signed.session.sub,
			&SecretText::new(fields.get("password")),
			&visit.context(),
		)
		.await;
	match changed {
		// BR-013: también se cierra esta sesión.
		Ok(()) => with_cookies(view::password_changed(), [session::clear(SESSION_COOKIE)]),
		Err(PasswordChangeError::Rejected(rejection)) => {
			view::password(&signed.csrf(), Some(&rejection))
		}
		Err(PasswordChangeError::Account(error)) => state.account_error(error),
	}
}

async fn deletion(State(state): State<AccountPagesState>, visit: Visit) -> Response {
	let signed = or_return!(state.recently_signed(&visit, Target::Deletion).await);
	let due_at = state.ports.clock.now().plus_secs(DELETION_GRACE_SECS);
	match state.ports.my_account.view(&signed.session.sub).await {
		Ok(account) => view::deletion(&signed.csrf(), due_at, account.is_administrator),
		Err(error) => state.account_error(error),
	}
}

async fn delete_account(
	State(state): State<AccountPagesState>,
	visit: Visit,
	RawForm(body): RawForm,
) -> Response {
	let signed = or_return!(state.recently_signed(&visit, Target::Deletion).await);
	or_return!(state.checked(&visit, &signed, &Fields::read(&body)));
	let deleted = state
		.ports
		.my_account
		.request_deletion(&signed.session.sub, &visit.context())
		.await;
	match deleted {
		Ok(due_at) => with_cookies(view::deleted(due_at), [session::clear(SESSION_COOKIE)]),
		Err(OwnDeletionError::Administrator) => {
			view::deletion(&signed.csrf(), state.ports.clock.now(), true)
		}
		Err(OwnDeletionError::Account(error)) => state.account_error(error),
	}
}

/// Sin sesión: la cuenta ya no puede iniciarla. La credencial es el enlace.
async fn cancel_page(
	State(state): State<AccountPagesState>,
	RawQuery(query): RawQuery,
) -> Response {
	let fields = Fields::read(query.unwrap_or_default().as_bytes());
	let token = fields.get("token");
	match state.ports.my_account.can_cancel_deletion(token).await {
		Ok(true) => view::cancel_deletion(token),
		Ok(false) => view::invalid_link(),
		Err(error) => unavailable(error),
	}
}

async fn cancel(
	State(state): State<AccountPagesState>,
	visit: Visit,
	RawForm(body): RawForm,
) -> Response {
	if !state.origin.sent(&visit.headers) {
		return view::rejected_form();
	}
	let fields = Fields::read(&body);
	match state
		.ports
		.my_account
		.cancel_deletion(fields.get("token"), &visit.context())
		.await
	{
		Ok(true) => view::deletion_canceled(),
		Ok(false) => view::invalid_link(),
		Err(error) => unavailable(error),
	}
}

/// FR-134.
async fn revoke_access(
	State(state): State<AccountPagesState>,
	visit: Visit,
	RawForm(body): RawForm,
) -> Response {
	let signed = or_return!(state.signed(&visit, Target::Home).await);
	let fields = Fields::read(&body);
	or_return!(state.checked(&visit, &signed, &fields));
	let revoked = state
		.ports
		.applications
		.revoke(
			&signed.token,
			fields.get("client_id"),
			visit.address.map(|address| address.ip()),
		)
		.await;
	match revoked {
		Ok(()) => see_other("/account?done=access"),
		Err(error) => unavailable(error),
	}
}
