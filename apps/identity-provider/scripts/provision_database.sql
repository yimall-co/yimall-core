-- Roles y esquemas del identity-provider para una base nueva (ADR-002): cada
-- Bounded Context tiene su rol, dueño solo de su esquema. Se ejecuta con psql y
-- el usuario administrador de la base, antes del primer arranque. Se puede
-- repetir: actualiza las contraseñas.
--
-- Las contraseñas llegan por el entorno, una por contexto:
--   IDP_DB_PASSWORD_CLIENT_REGISTRY, IDP_DB_PASSWORD_KEY_MANAGEMENT,
--   IDP_DB_PASSWORD_AUDIT_AND_SECURITY, IDP_DB_PASSWORD_IDENTITY_AND_ACCOUNTS,
--   IDP_DB_PASSWORD_AUTHENTICATION, IDP_DB_PASSWORD_AUTHORIZATION,
--   IDP_DB_PASSWORD_CONSENT_AND_GRANTS
--
--   psql "<URL del administrador>" -f scripts/provision_database.sql
--
-- Necesita psql 15 o posterior y PostgreSQL 16 o posterior. Las contraseñas no
-- aparecen en errores; aun así, no lo ejecutes con log_statement = mod o all.
\set ON_ERROR_STOP on
\set QUIET on
\getenv client_registry IDP_DB_PASSWORD_CLIENT_REGISTRY
\getenv key_management IDP_DB_PASSWORD_KEY_MANAGEMENT
\getenv audit_and_security IDP_DB_PASSWORD_AUDIT_AND_SECURITY
\getenv identity_and_accounts IDP_DB_PASSWORD_IDENTITY_AND_ACCOUNTS
\getenv authentication IDP_DB_PASSWORD_AUTHENTICATION
\getenv authorization IDP_DB_PASSWORD_AUTHORIZATION
\getenv consent_and_grants IDP_DB_PASSWORD_CONSENT_AND_GRANTS

-- Antes de enviar nada: una sentencia rechazada queda entera en el registro del
-- servidor, con las demás contraseñas.
\set missing false
\if :{?client_registry}
\else
	\warn falta IDP_DB_PASSWORD_CLIENT_REGISTRY
	\set missing true
\endif
\if :{?key_management}
\else
	\warn falta IDP_DB_PASSWORD_KEY_MANAGEMENT
	\set missing true
\endif
\if :{?audit_and_security}
\else
	\warn falta IDP_DB_PASSWORD_AUDIT_AND_SECURITY
	\set missing true
\endif
\if :{?identity_and_accounts}
\else
	\warn falta IDP_DB_PASSWORD_IDENTITY_AND_ACCOUNTS
	\set missing true
\endif
\if :{?authentication}
\else
	\warn falta IDP_DB_PASSWORD_AUTHENTICATION
	\set missing true
\endif
\if :{?authorization}
\else
	\warn falta IDP_DB_PASSWORD_AUTHORIZATION
	\set missing true
\endif
\if :{?consent_and_grants}
\else
	\warn falta IDP_DB_PASSWORD_CONSENT_AND_GRANTS
	\set missing true
\endif
\if :missing
	DO $$ BEGIN RAISE EXCEPTION 'faltan contraseñas: no se cambió nada'; END $$;
\endif

BEGIN;

CREATE TEMPORARY TABLE contexts (name text PRIMARY KEY, password text NOT NULL) ON COMMIT DROP;
INSERT INTO contexts VALUES
	('client_registry', :'client_registry'),
	('key_management', :'key_management'),
	('audit_and_security', :'audit_and_security'),
	('identity_and_accounts', :'identity_and_accounts'),
	('authentication', :'authentication'),
	('authorization', :'authorization'),
	('consent_and_grants', :'consent_and_grants');

DO $$
DECLARE
	context record;
	role_name text;
	schema_name text;
BEGIN
	EXECUTE format('REVOKE ALL ON DATABASE %I FROM PUBLIC', current_database());
	REVOKE ALL ON SCHEMA public FROM PUBLIC;
	IF EXISTS (SELECT FROM contexts WHERE password = '') THEN
		RAISE EXCEPTION 'hay una contraseña vacía';
	END IF;
	FOR context IN SELECT name, password FROM contexts LOOP
		schema_name := 'idp_' || context.name;
		role_name := schema_name || '_app';
		IF NOT EXISTS (SELECT FROM pg_roles WHERE rolname = role_name) THEN
			EXECUTE format('CREATE ROLE %I LOGIN NOCREATEDB NOCREATEROLE', role_name);
		END IF;
		BEGIN
			EXECUTE format('ALTER ROLE %I PASSWORD %L', role_name, context.password);
		EXCEPTION WHEN OTHERS THEN
			-- El error original cita la sentencia, con la contraseña.
			RAISE EXCEPTION 'no se pudo cambiar la contraseña de % (SQLSTATE %)', role_name, SQLSTATE;
		END;
		EXECUTE format('GRANT CONNECT ON DATABASE %I TO %I', current_database(), role_name);
		-- Un administrador que no es superusuario solo crea esquemas para roles
		-- a los que pertenece.
		IF NOT pg_has_role(current_user, role_name, 'SET') THEN
			EXECUTE format('GRANT %I TO CURRENT_USER', role_name);
		END IF;
		EXECUTE format('CREATE SCHEMA IF NOT EXISTS %I AUTHORIZATION %I', schema_name, role_name);
	END LOOP;
END
$$;

COMMIT;
\echo 'identity-provider: siete roles y esquemas listos'
