//! «Mi cuenta» (US-006 a US-009, US-026): un cliente OpenID Connect propio,
//! servido por el mismo proceso (BR-018). Las pantallas son de `identity-web`
//! (ADR-006): aquí están su API (`/accounts/me*`, ver [`api`]) y
//! `GET /account/callback`, la vuelta de `authorization`. La raíz del emisor
//! lleva a «Mi cuenta».

mod api;
mod session;

use std::net::SocketAddr;
use std::sync::Arc;

use axum::Router;
use axum::extract::{ConnectInfo, DefaultBodyLimit, FromRequestParts, RawQuery, State};
use axum::http::request::Parts;
use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use axum::middleware;
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use url::form_urlencoded;

pub use session::{LOGIN_COOKIE, SESSION_COOKIE};

use self::session::{AllowedOrigin, Login, Target};
use super::security_headers::{apply_common_headers, no_store};
use super::user_agent_of;
use crate::identity_and_accounts::application::ports::{
	AccountSignIn, Clock, ConnectedApplications, PageSession, RedeemError, SENSITIVE_MAX_AGE_SECS,
};
use crate::identity_and_accounts::application::{ListSecondFactors, MyAccount};
use crate::identity_and_accounts::domain::{RequestContext, SecretText, SourceIp};
use crate::shared_kernel::DomainError;

/// La `redirect_uri` del cliente, tras el emisor.
pub const CALLBACK_PATH: &str = "/account/callback";
/// La pantalla del enlace de cancelación, tras el emisor.
pub const CANCEL_DELETION_PATH: &str = "/account/deletion/cancel";
/// La pantalla que dice que el inicio de sesión no terminó.
const SIGN_IN_FAILED_PATH: &str = "/account/sign-in-failed";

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
	api::routes()
		.route("/", get(root))
		.route(CALLBACK_PATH, get(callback))
		.layer(DefaultBodyLimit::max(MAX_BODY_BYTES))
		.layer(middleware::map_response(no_store))
		.layer(middleware::map_response(apply_common_headers))
		.with_state(state)
}

/// Lo que se mira de toda petición.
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

/// Quien tiene la sesión, ya comprobado en `authorization`.
struct Signed {
	token: SecretText,
	session: PageSession,
}

impl Signed {
	fn csrf(&self) -> String {
		session::csrf_token(&self.token)
	}
}

/// Los parámetros de una consulta; el primero de uno repetido.
struct Fields(Vec<(String, String)>);

impl Fields {
	fn read(query: &[u8]) -> Self {
		Self(form_urlencoded::parse(query).into_owned().collect())
	}

	fn get(&self, name: &str) -> &str {
		self.0
			.iter()
			.find(|(known, _)| known == name)
			.map_or("", |(_, value)| value)
	}
}

/// FR-144: la interfaz muestra la cuenta o, sin sesión, inicia sesión (FR-139).
async fn root() -> Response {
	see_other(Target::Home.path())
}

fn see_other(location: &str) -> Response {
	match HeaderValue::from_str(location) {
		Ok(location) => (StatusCode::SEE_OTHER, [(header::LOCATION, location)]).into_response(),
		Err(_) => sign_in_failed(),
	}
}

/// La interfaz lo cuenta y deja intentarlo otra vez. No inicia sesión sola: un
/// fallo que se repite sería un ciclo.
fn sign_in_failed() -> Response {
	let location = HeaderValue::from_static(SIGN_IN_FAILED_PATH);
	(StatusCode::SEE_OTHER, [(header::LOCATION, location)]).into_response()
}

fn with_cookies<const N: usize>(mut response: Response, cookies: [HeaderValue; N]) -> Response {
	for cookie in cookies {
		response.headers_mut().append(header::SET_COOKIE, cookie);
	}
	response
}

impl AccountPagesState {
	/// FR-020, FR-132: otra vuelta por `authorization`.
	fn sign_in(&self, target: Target, recent: bool, second_factor: bool) -> Response {
		let Ok(login) = Login::start(target) else {
			return sign_in_failed();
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
		return sign_in_failed();
	};
	let same = crate::shared_kernel::constant_time_eq(
		login.state().as_bytes(),
		answer.get("state").as_bytes(),
	);
	let code = answer.get("code");
	if !same || code.is_empty() {
		return with_cookies(sign_in_failed(), [forget()]);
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
		Err(RedeemError::Rejected) => with_cookies(sign_in_failed(), [forget()]),
		Err(RedeemError::Unavailable) => {
			// Sin el detalle: podría llevar datos de una dependencia.
			tracing::warn!("no se pudo terminar el inicio de sesión de «Mi cuenta»");
			with_cookies(sign_in_failed(), [forget()])
		}
	}
}
