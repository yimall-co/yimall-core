use std::collections::HashMap;

use super::*;

fn lookup<'a>(vars: &'a HashMap<&'a str, &'a str>) -> impl Fn(&str) -> Option<String> + 'a {
	|name| vars.get(name).map(|value| (*value).to_owned())
}

fn minimal() -> HashMap<&'static str, &'static str> {
	HashMap::from([
		("IDP_TLS_CERT_PATH", "/etc/idp/cert.pem"),
		("IDP_TLS_KEY_PATH", "/etc/idp/key.pem"),
		(
			"IDP_REGISTRATION_ENDPOINT",
			"https://idp.yimall.co/register",
		),
	])
}

fn load(vars: &HashMap<&str, &str>) -> Result<AppConfig, ConfigError> {
	AppConfig::from_lookup(lookup(vars))
}

// D-22: la configuración mínima trae TLS y el endpoint; el resto tiene valores por defecto
#[test]
fn d22_the_minimal_configuration_uses_the_defaults() {
	let config = load(&minimal()).unwrap();
	assert_eq!(config.bind_addr, "0.0.0.0:8443".parse().unwrap());
	assert_eq!(config.tls_cert_path, PathBuf::from("/etc/idp/cert.pem"));
	assert_eq!(config.tls_key_path, PathBuf::from("/etc/idp/key.pem"));
	assert_eq!(
		config.registration_endpoint,
		"https://idp.yimall.co/register"
	);
	assert_eq!(config.max_body_bytes, 64 * 1024);
	assert!(config.admin_token.is_none());
}

#[test]
fn every_variable_can_be_overridden() {
	let mut vars = minimal();
	vars.insert("IDP_BIND_ADDR", "127.0.0.1:9443");
	vars.insert("IDP_ADMIN_TOKEN", "secreto-admin");
	vars.insert("IDP_MAX_BODY_BYTES", "1024");
	let config = load(&vars).unwrap();
	assert_eq!(config.bind_addr, "127.0.0.1:9443".parse().unwrap());
	assert_eq!(config.admin_token.as_deref(), Some("secreto-admin"));
	assert_eq!(config.max_body_bytes, 1024);
}

// D-22: sin certificado, clave o endpoint público no arranca
#[test]
fn d22_tls_and_the_public_endpoint_are_mandatory() {
	for name in [
		"IDP_TLS_CERT_PATH",
		"IDP_TLS_KEY_PATH",
		"IDP_REGISTRATION_ENDPOINT",
	] {
		let mut vars = minimal();
		vars.remove(name);
		assert_eq!(
			load(&vars).unwrap_err(),
			ConfigError::Missing(name),
			"{name}"
		);
		// Una variable vacía cuenta como ausente.
		vars.insert(name, "");
		assert_eq!(load(&vars).unwrap_err(), ConfigError::Missing(name));
	}
}

#[test]
fn an_empty_admin_token_counts_as_not_configured() {
	let mut vars = minimal();
	vars.insert("IDP_ADMIN_TOKEN", "");
	assert!(load(&vars).unwrap().admin_token.is_none());
}

#[test]
fn invalid_values_are_rejected_naming_the_variable() {
	let cases = [
		("IDP_BIND_ADDR", "no-es-una-direccion"),
		("IDP_MAX_BODY_BYTES", "abc"),
		("IDP_MAX_BODY_BYTES", "0"),
		("IDP_MAX_BODY_BYTES", "-5"),
		("IDP_REGISTRATION_ENDPOINT", "no es una url"),
		("IDP_REGISTRATION_ENDPOINT", "http://idp.yimall.co/register"),
		(
			"IDP_REGISTRATION_ENDPOINT",
			"https://idp.yimall.co/register?x=1",
		),
		(
			"IDP_REGISTRATION_ENDPOINT",
			"https://idp.yimall.co/register#f",
		),
	];
	for (name, value) in cases {
		let mut vars = minimal();
		vars.insert(name, value);
		match load(&vars) {
			Err(ConfigError::Invalid { variable, .. }) => assert_eq!(variable, name, "{value}"),
			other => panic!("{name}={value}: {other:?}"),
		}
	}
}

// NFR-003: ni `Debug` ni los errores muestran el token de administración
#[test]
fn nfr003_the_admin_token_is_never_printed() {
	let mut vars = minimal();
	vars.insert("IDP_ADMIN_TOKEN", "secreto-admin-xyz");
	let config = load(&vars).unwrap();
	let rendered = format!("{config:?}");
	assert!(!rendered.contains("secreto-admin-xyz"), "{rendered}");
	assert!(rendered.contains("redacted"), "{rendered}");

	vars.insert("IDP_MAX_BODY_BYTES", "abc");
	let error = load(&vars).unwrap_err().to_string();
	assert!(!error.contains("secreto-admin-xyz"), "{error}");
}

// T6: sin IDP_DATABASE_URL el almacenamiento es volátil (en memoria)
#[test]
fn t6_the_database_url_is_optional() {
	assert!(load(&minimal()).unwrap().database_url.is_none());
	let mut vars = minimal();
	vars.insert("IDP_DATABASE_URL", "");
	assert!(
		load(&vars).unwrap().database_url.is_none(),
		"vacía cuenta como ausente"
	);
}

#[test]
fn t6_the_database_url_is_read_from_the_environment() {
	for url in [
		"postgres://idp:clave@db.interna:5432/idp",
		"postgresql://idp@localhost/idp",
	] {
		let mut vars = minimal();
		vars.insert("IDP_DATABASE_URL", url);
		assert_eq!(load(&vars).unwrap().database_url.as_deref(), Some(url));
	}
}

#[test]
fn t6_a_database_url_that_is_not_postgres_is_rejected_without_echoing_it() {
	for url in [
		"mysql://u:clave-secreta@host/db",
		"host=localhost",
		"clave-secreta",
	] {
		let mut vars = minimal();
		vars.insert("IDP_DATABASE_URL", url);
		let error = load(&vars).unwrap_err();
		assert!(matches!(
			error,
			ConfigError::Invalid {
				variable: "IDP_DATABASE_URL",
				..
			}
		));
		assert!(!error.to_string().contains("clave-secreta"));
	}
}

// NFR-003: la URL de la base lleva la contraseña y no sale por Debug
#[test]
fn nfr003_debug_redacts_the_database_url() {
	let mut vars = minimal();
	vars.insert("IDP_DATABASE_URL", "postgres://idp:clave-secreta@db/idp");
	let shown = format!("{:?}", load(&vars).unwrap());
	assert!(!shown.contains("clave-secreta"));
	assert!(shown.contains("database_url"));
	assert!(shown.contains("<redacted>"));
}

// ADR-002: cada contexto usa la URL de su rol; sin ella, la general
#[test]
fn adr002_each_context_can_have_its_own_database_role() {
	let mut vars = minimal();
	vars.insert("IDP_DATABASE_URL", "postgres://shared@db/yimall");
	vars.insert(
		"IDP_DATABASE_URL_AUTHENTICATION",
		"postgres://authn@db/yimall",
	);
	vars.insert("IDP_DATABASE_URL_AUTHORIZATION", "");
	let config = load(&vars).unwrap();
	let url_of = |context| config.database_url_of(context).unwrap();
	assert_eq!(
		url_of(DatabaseContext::Authentication),
		"postgres://authn@db/yimall"
	);
	assert_eq!(
		url_of(DatabaseContext::Authorization),
		"postgres://shared@db/yimall"
	);
	vars.insert("IDP_DATABASE_URL_AUTHORIZATION", "mysql://clave@db");
	let error = load(&vars).err().unwrap().to_string();
	assert!(error.contains("IDP_DATABASE_URL_AUTHORIZATION") && !error.contains("clave"));
}

#[test]
fn the_pool_size_per_context_is_bounded() {
	let mut vars = minimal();
	assert_eq!(load(&vars).unwrap().context_databases.pool_size, 10);
	vars.insert("IDP_DATABASE_POOL_SIZE", "5");
	assert_eq!(load(&vars).unwrap().context_databases.pool_size, 5);
	for invalid in ["0", "101", "muchas"] {
		vars.insert("IDP_DATABASE_POOL_SIZE", invalid);
		assert!(load(&vars).is_err(), "{invalid}");
	}
}
