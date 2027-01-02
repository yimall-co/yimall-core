#!/usr/bin/env bash
# Prueba de humo de la imagen, en condiciones parecidas a producción: PostgreSQL
# con TLS, un administrador que no es superusuario, un rol por contexto
# (ADR-002), salud (OP-004) y apagado ordenado (OP-002). Necesita Docker y
# openssl; no toca el entorno de desarrollo y borra lo que crea.
#
#   docker build -t idp:smoke . && bash scripts/smoke_test.sh idp:smoke
set -euo pipefail
export MSYS_NO_PATHCONV=1 # Git Bash no debe reescribir las rutas del contenedor.

image="${1:?uso: smoke_test.sh <imagen>}"
here="$(cd "$(dirname "$0")" && pwd)"
id="idp-smoke-$$"
contexts="client_registry key_management audit_and_security identity_and_accounts \
authentication authorization consent_and_grants"

cleanup() {
	docker rm -f -v "$id-idp" "$id-plain" "$id-db" >/dev/null 2>&1 || true
	docker network rm "$id" >/dev/null 2>&1 || true
}
trap cleanup EXIT

fail() {
	echo "FALLA: $1" >&2
	docker logs "$id-idp" 2>&1 | tail -n 20 >&2 || true
	exit 1
}

secret() { openssl rand -hex 16; }

docker network create "$id" >/dev/null

# --- PostgreSQL con un certificado autofirmado ---
docker run -d --name "$id-db" --network "$id" -e POSTGRES_PASSWORD="$(secret)" \
	--entrypoint bash postgres:19 -c '
		openssl req -x509 -newkey rsa:2048 -nodes -days 1 -subj /CN=db \
			-keyout /tmp/db.key -out /tmp/db.crt 2>/dev/null
		chown postgres /tmp/db.key /tmp/db.crt && chmod 600 /tmp/db.key
		exec docker-entrypoint.sh postgres -c ssl=on \
			-c ssl_key_file=/tmp/db.key -c ssl_cert_file=/tmp/db.crt' >/dev/null
for _ in $(seq 60); do
	docker exec "$id-db" pg_isready -q -h 127.0.0.1 -U postgres && break
	sleep 1
done

query() { docker exec "$id-db" psql -qtAX -U postgres -d yimall -c "$1"; }

docker exec "$id-db" psql -qX -U postgres \
	-c "CREATE ROLE operator LOGIN CREATEROLE" -c "CREATE DATABASE yimall OWNER operator"

# --- Roles y esquemas, dos veces: el script se puede repetir ---
passwords=()
urls=()
for context in $contexts; do
	upper="$(echo "$context" | tr '[:lower:]' '[:upper:]')"
	password="$(secret)"
	passwords+=(-e "IDP_DB_PASSWORD_$upper=$password")
	urls+=(-e "IDP_DATABASE_URL_$upper=postgres://idp_${context}_app:$password@$id-db/yimall?sslmode=require")
done
for _ in 1 2; do
	docker exec -i "${passwords[@]}" "$id-db" psql -qX -U operator -d yimall \
		<"$here/provision_database.sql" >/dev/null
done

# Sin una contraseña no se envía nada, y ninguna llega al registro del servidor.
if docker exec -i "${passwords[@]:2}" "$id-db" psql -qX -U operator -d yimall \
	<"$here/provision_database.sql" >/dev/null 2>&1; then
	fail "el script de roles aceptó que falte una contraseña"
fi
for entry in "${passwords[@]}"; do
	[ "$entry" = -e ] && continue
	docker logs "$id-db" 2>&1 | grep -qF "${entry#*=}" && fail "una contraseña llegó al registro"
done
echo "ok: el script de roles se puede repetir y no filtra contraseñas"

# --- El servicio ---
common=(
	--network "$id"
	-e IDP_TLS_CERT_PATH=/tmp/tls/cert.pem -e IDP_TLS_KEY_PATH=/tmp/tls/key.pem
	-e IDP_ISSUER=https://idp.example -e IDP_REGISTRATION_ENDPOINT=https://idp.example/register
	-e IDP_SMTP_URL=smtps://user:password@mail.invalid -e "IDP_SMTP_FROM=IdP <idp@idp.example>"
	-e "IDP_KEY_MASTER_KEY=$(openssl rand -base64 32)"
	-e "IDP_ACCOUNTS_TOTP_KEY=$(openssl rand -base64 32)"
	-e IDP_AUTHZ_RESOURCE_SERVERS=smoke=https://api.example
	-e IDP_AUTHZ_DEFAULT_RESOURCE_SERVER=https://api.example
	-e IDP_DATABASE_POOL_SIZE=5
)
# Se genera en el contenedor: no depende de las rutas del sistema anfitrión.
docker exec "$id-db" bash -c 'mkdir /tmp/tls && cd /tmp/tls &&
	openssl req -x509 -newkey rsa:2048 -nodes -days 1 -subj /CN=idp.example \
		-keyout key.pem -out cert.pem 2>/dev/null && chmod 644 key.pem cert.pem'

start() { # nombre, variables…
	local name="$1"
	shift
	docker create --name "$name" "${common[@]}" "$@" "$image" >/dev/null
	docker exec "$id-db" tar -C /tmp -c tls | docker cp -q - "$name:/tmp"
	docker start "$name" >/dev/null
}

start "$id-plain" -e "IDP_DATABASE_URL=postgres://operator@$id-db/yimall"
[ "$(docker wait "$id-plain")" != 0 ] || fail "arrancó con una base sin TLS obligatorio"
docker logs "$id-plain" 2>&1 | grep -q sslmode || fail "el rechazo no explica la causa"
echo "ok: sin TLS hacia la base no arranca (OP-005)"

start "$id-idp" "${urls[@]}"
for _ in $(seq 60); do
	health="$(docker inspect -f '{{.State.Health.Status}}' "$id-idp")"
	[ "$health" = healthy ] && break
	sleep 1
done
[ "$health" = healthy ] || fail "no llegó a estar listo ($health)"
echo "ok: listo con un rol por contexto y migraciones aplicadas (OP-004)"

roles="$(query "SELECT count(DISTINCT usename) FROM pg_stat_activity WHERE usename LIKE 'idp\_%\_app'")"
[ "$roles" = 7 ] || fail "se esperaban 7 roles conectados y hay $roles"
plaintext="$(query "SELECT count(*) FROM pg_stat_activity JOIN pg_stat_ssl USING (pid)
	WHERE usename LIKE 'idp\_%\_app' AND NOT ssl")"
[ "$plaintext" = 0 ] || fail "$plaintext conexiones a la base van sin TLS"
echo "ok: siete roles, todas las conexiones con TLS (OP-005)"

for context in $contexts; do
	reachable="$(query "SELECT string_agg(nspname, ',') FROM pg_namespace
		WHERE nspname LIKE 'idp\_%' AND has_schema_privilege('idp_${context}_app', oid, 'USAGE')")"
	[ "$reachable" = "idp_$context" ] || fail "idp_${context}_app alcanza: $reachable"
done
[ "$(query "SELECT count(*) FROM pg_tables WHERE schemaname = 'public'")" = 0 ] ||
	fail "hay tablas en public"
echo "ok: cada rol solo alcanza su esquema (ADR-002)"

loose="$(docker logs "$id-idp" 2>&1 | grep -cv '^{.*}$' || true)"
[ "$loose" = 0 ] || fail "$loose líneas de log no son JSON"
echo "ok: todos los logs son JSON (OP-006)"

before="$(date +%s)"
docker stop -t 30 "$id-idp" >/dev/null
elapsed=$(($(date +%s) - before))
code="$(docker inspect -f '{{.State.ExitCode}}' "$id-idp")"
[ "$code" = 0 ] || fail "SIGTERM terminó con el código $code"
[ "$elapsed" -lt 26 ] || fail "tardó $elapsed s en apagarse"
docker logs "$id-idp" 2>&1 | grep -q "no terminó a tiempo" &&
	fail "una tarea periódica no se detuvo y la cortó el plazo"
echo "ok: SIGTERM apaga en orden en $elapsed s (OP-002)"
