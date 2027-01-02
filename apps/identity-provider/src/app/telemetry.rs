//! Logs del proceso (IDP-ADR-002, OP-006 a OP-009): una línea JSON por suceso
//! y un identificador que une las de una misma petición.

use std::fmt::Write as _;
use std::io::IsTerminal;
use std::panic::PanicHookInfo;
use std::time::Instant;

use axum::Router;
use axum::extract::{MatchedPath, Request};
use axum::http::{HeaderName, HeaderValue};
use axum::middleware::{Next, from_fn};
use axum::response::Response;
use thiserror::Error;
use tracing::level_filters::LevelFilter;
use tracing::{Instrument, Level, Subscriber};
use tracing_subscriber::filter::Targets;
use tracing_subscriber::fmt::{self, MakeWriter};
use tracing_subscriber::layer::SubscriberExt;
use tracing_subscriber::{Layer, Registry};

/// `json` (por omisión) o `text`, más cómodo en desarrollo.
pub const LOG_FORMAT_VAR: &str = "IDP_LOG_FORMAT";
/// `error`, `warn`, `info` (por omisión) o `debug`.
pub const LOG_LEVEL_VAR: &str = "IDP_LOG_LEVEL";

const REQUEST_ID: HeaderName = HeaderName::from_static("x-request-id");
/// Prefijo del origen de los logs propios.
const OWN_TARGET: &str = "identity_provider";
/// Consultadas cada pocos segundos: solo se registran en `debug`.
const HEALTH_PREFIX: &str = "/health/";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LogFormat {
	Json,
	Text,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LogConfig {
	pub format: LogFormat,
	pub level: LevelFilter,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum LogError {
	#[error("{LOG_FORMAT_VAR} debe ser json o text")]
	Format,
	#[error("{LOG_LEVEL_VAR} debe ser error, warn, info o debug")]
	Level,
	#[error("los logs ya estaban configurados")]
	AlreadySet,
}

impl LogConfig {
	pub fn from_lookup(lookup: impl Fn(&str) -> Option<String>) -> Result<Self, LogError> {
		let read = |name| lookup(name).map(|raw| raw.trim().to_owned());
		Ok(Self {
			format: match read(LOG_FORMAT_VAR).as_deref() {
				None | Some("" | "json") => LogFormat::Json,
				Some("text") => LogFormat::Text,
				Some(_) => return Err(LogError::Format),
			},
			level: match read(LOG_LEVEL_VAR).as_deref() {
				None | Some("" | "info") => LevelFilter::INFO,
				Some("error") => LevelFilter::ERROR,
				Some("warn") => LevelFilter::WARN,
				Some("debug") => LevelFilter::DEBUG,
				Some(_) => return Err(LogError::Level),
			},
		})
	}
}

/// Activa los logs de todo el proceso, en la salida estándar.
pub fn init_logs(config: LogConfig) -> Result<(), LogError> {
	tracing::subscriber::set_global_default(log_subscriber(config, std::io::stdout))
		.map_err(|_| LogError::AlreadySet)?;
	if config.format == LogFormat::Json {
		std::panic::set_hook(Box::new(log_panic));
	}
	Ok(())
}

/// Lo que recibe y escribe los logs en `writer`.
pub fn log_subscriber<W>(config: LogConfig, writer: W) -> Box<dyn Subscriber + Send + Sync>
where
	W: for<'w> MakeWriter<'w> + Send + Sync + 'static,
{
	// Las bibliotecas escriben cabeceras en sus niveles de detalle (OP-009).
	let filter = Targets::new()
		.with_target(OWN_TARGET, config.level)
		.with_default(config.level.min(LevelFilter::WARN));
	match config.format {
		LogFormat::Json => Box::new(
			Registry::default().with(
				fmt::layer()
					.json()
					.flatten_event(true)
					.with_span_list(false)
					.with_writer(writer)
					.with_filter(filter),
			),
		),
		LogFormat::Text => Box::new(
			Registry::default().with(
				fmt::layer()
					.with_ansi(std::io::stdout().is_terminal())
					.with_writer(writer)
					.with_filter(filter),
			),
		),
	}
}

/// Sin el mensaje del pánico: puede citar el valor que lo causó.
fn log_panic(info: &PanicHookInfo<'_>) {
	let location = info.location().map(ToString::to_string);
	tracing::error!(location, "pánico en el proceso");
}

/// Registra cada petición de `app`. Debe ser la capa más externa.
pub fn with_request_logs(app: Router) -> Router {
	app.layer(from_fn(log_request))
}

async fn log_request(request: Request, next: Next) -> Response {
	let id = new_request_id();
	let method = request.method().clone();
	// La plantilla, nunca la ruta: lleva códigos y enlaces de un solo uso.
	let route = request
		.extensions()
		.get::<MatchedPath>()
		.map_or("unmatched", MatchedPath::as_str)
		.to_owned();
	let span = tracing::info_span!("request", request_id = %id);
	async move {
		let started = Instant::now();
		let mut response = next.run(request).await;
		let status = response.status();
		let level = if status.is_server_error() {
			Level::WARN
		} else if route.starts_with(HEALTH_PREFIX) {
			Level::DEBUG
		} else {
			Level::INFO
		};
		let duration_ms = u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX);
		let status = status.as_u16();
		// El nivel de un suceso es fijo en cada punto del código.
		macro_rules! record {
			($level:expr) => {
				tracing::event!($level, %method, route, status, duration_ms, "petición atendida")
			};
		}
		match level {
			Level::WARN => record!(Level::WARN),
			Level::DEBUG => record!(Level::DEBUG),
			_ => record!(Level::INFO),
		}
		if let Ok(value) = HeaderValue::from_str(&id) {
			response.headers_mut().insert(REQUEST_ID, value);
		}
		response
	}
	.instrument(span)
	.await
}

/// Aleatorio y propio: el del cliente podría falsear los logs (OP-008).
fn new_request_id() -> String {
	let mut bytes = [0_u8; 16];
	if getrandom::fill(&mut bytes).is_err() {
		return "unknown".to_owned();
	}
	bytes
		.iter()
		.fold(String::with_capacity(32), |mut id, byte| {
			let _ = write!(id, "{byte:02x}");
			id
		})
}
