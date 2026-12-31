-- Rol y esquemas del identity-provider (ver su README, "Aprovisionamiento del rol").
-- Un solo rol es dueño de los siete esquemas porque el servicio usa una única
-- IDP_DATABASE_URL. Las tablas las crean las migraciones al arrancar.
\set ON_ERROR_STOP on
\getenv idp_password IDP_DB_PASSWORD

CREATE ROLE idp_app LOGIN PASSWORD :'idp_password'
	NOSUPERUSER NOCREATEDB NOCREATEROLE NOREPLICATION;

REVOKE ALL ON DATABASE yimall FROM PUBLIC;
GRANT CONNECT ON DATABASE yimall TO idp_app;
REVOKE ALL ON SCHEMA public FROM PUBLIC;

CREATE SCHEMA idp_client_registry AUTHORIZATION idp_app;
CREATE SCHEMA idp_key_management AUTHORIZATION idp_app;
CREATE SCHEMA idp_audit_and_security AUTHORIZATION idp_app;
CREATE SCHEMA idp_identity_and_accounts AUTHORIZATION idp_app;
CREATE SCHEMA idp_authentication AUTHORIZATION idp_app;
CREATE SCHEMA idp_authorization AUTHORIZATION idp_app;
CREATE SCHEMA idp_consent_and_grants AUTHORIZATION idp_app;
