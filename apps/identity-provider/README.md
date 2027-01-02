# identity-provider

Servidor de autorización / OpenID Provider de Yimall (Rust + Cargo). Este crate implementa por ahora estos bounded contexts:

- **`client-registry`**: registro dinámico de clientes OAuth 2.0 / OIDC (RFC 7591, RFC 7592 y OIDC Dynamic Client Registration 1.0).
- **`key-management`**: generación, custodia cifrada, publicación (JWKS y descubrimiento), rotación y revocación de las claves del Identity Provider (MVP salvo US-014; ver "Estado frente al SPEC").
- **`audit-and-security`**: copia central, detecciones, alertas, bloqueo de IP y SSF.
- **`identity-and-accounts`**: autorregistro de cuentas, credenciales, segundos factores y su auditoría local (ver su sección).
- **`authentication`**: inicio de sesión, segundo factor, sesiones, cierre de sesión y recuperación de contraseña (primer corte; ver su sección).
- **`authorization`**: servidor de autorización OAuth 2.0 / OpenID Connect (ver su sección).

Fuente de verdad: `docs/brain/identity-provider/client-registry/SPEC.md` (v0.10.3) y sus historias `US-001…US-025`; `docs/brain/identity-provider/key-management/SPEC.md` y sus historias. El plan, las decisiones técnicas y la evidencia de cada tarea están en `odd/tasks/identity-provider-client-registry.md` (D-1…D-59), `odd/tasks/identity-provider-client-registry-spec-gap.md` (paso a la v0.10.x) y `odd/tasks/identity-provider-key-management.md` (decisiones 1…29).

## Arquitectura (DDD hexagonal)

```
src/
  main.rs, app.rs                 # composition root (config → adaptadores → router → servidor TLS)
  shared_kernel/                  # errores de dominio, Timestamp, comparación en tiempo constante, Bearer
  client_registry/
    domain/                       # sin dependencias hacia afuera
      client/                     # agregado Client, ClientMetadata, value objects, eventos, ClientRepository
      initial_access_token/       # agregado InitialAccessToken
      audit/                      # AuditEvent inmutable + AuditLog (append-only)
      registration_rate_limit.rs  # servicio de dominio (5 registros/hora/IP)
    application/                  # casos de uso, DTOs, puertos (UnitOfWork, Clock, JwksFetcher, …), consultas
    infrastructure/               # memory/, postgres/ (SeaORM: entity/, migration/), crypto/, jwks_http/, admin_auth/, config/
    interface/http/               # axum: /register, /register/{id}, /admin/...; un único mapeo de errores
  key_management/
    domain/                       # agregado Key (estados e invariantes), eventos de auditoría, VOs
    application/                  # casos de uso (publicar JWKS, firmar, descifrar, rotar, revocar, descubrimiento), programador, puertos
    infrastructure/               # postgres/ y memory/, crypto/ (RustCrypto + JOSE mínimo), config/, admin_auth/, scheduler.rs
    interface/http/               # axum: /jwks.json, /.well-known/*, /admin/keys*, /admin/key-events
  consent_and_grants/
    domain/                       # agregado Grant, resultado del consentimiento, permisos (scopes y claims), auditoría
    application/                  # decisión, pantalla, aceptar/rechazar, API, avisos de cuentas y clientes, publicación
    infrastructure/               # postgres/ y memory/, acl/ (authentication, authorization, client_registry), límite de espera, purga
    interface/http/               # axum: /consent/*, /admin/consent/*
  outbox/                         # Transactional Outbox transversal (ADR-004): puertos, relay en proceso, MemoryOutbox
tests/                            # aceptación (US-xxx), HTTP, contrato de almacenamiento
```

Reglas de dependencia (verificadas con `rg`, 0 hallazgos): `domain` no importa `application`/`infrastructure`/`interface` ni axum/ureq/tokio/sea_orm; `application` no importa `infrastructure`/`interface`; `sea_orm` solo aparece en `infrastructure` ([ADR-003](../../docs/adr/ADR-003-use-seaorm-in-rust-backend-services.md)). No hay setters públicos en el dominio.

Excepción documentada (D-1): el registro con token abre **una** transacción (`UnitOfWork`) que cubre cliente + initial access token + auditoría + intento de registro, porque el SPEC exige atomicidad (sección 13). Cada agregado sigue protegiendo sus propias invariantes.

## Persistencia PostgreSQL (ADR-002, ADR-003)

`infrastructure/postgres/` usa **SeaORM asíncrono** (`sea-orm` + `sea-orm-migration`, runtime `tokio`), confinado a `infrastructure`: las entidades (`entity/`) se traducen a agregados y DTOs en `codec.rs`; el dominio y la aplicación no conocen SeaORM.

- **Esquema aislado `idp_client_registry`** (`<app>_<contexto>`): contiene las tablas (`clients`, `initial_access_tokens`, `audit_events`, `registration_attempts`, `outbox`, `outbox_confirmations`, `outbox_failed_events`), sus índices, el trigger de auditoría **y la tabla de migraciones `seaql_migrations`**. No se crea nada en `public`.
- **`search_path` fijo**: cada conexión del pool ejecuta `SET search_path = "idp_client_registry"`. Las migraciones usan nombres sin calificar y se apoyan en esa ruta; la primera migración se niega a ejecutarse si el esquema activo es `public`.
- **Migraciones** (`infrastructure/postgres/migration/`): `m20261209_000001` (clientes e initial access tokens), `…_000002` (auditoría append-only con triggers), `…_000003` (intentos de registro por IP), `m20261223_000004` (corte de tokens del cliente) y `m20261230_000005` (outbox). Se aplican al arrancar, dentro de **una transacción con candado consultivo** (dos instancias arrancando a la vez no se pisan; un fallo no deja migraciones a medias). Si el esquema no existe, se crea antes de instalar `seaql_migrations` (que vive en él) y la primera migración repite `CREATE SCHEMA IF NOT EXISTS` de forma idempotente. **El rol SQL y sus privilegios no los crea ninguna migración: son responsabilidad de operación.**
- **Lecturas sin bloqueo**: `ClientQueries` (listados, detalle, auditoría) ejecuta sentencias sueltas, sin transacción ni `FOR UPDATE`. Los repositorios de escritura (dentro de `UnitOfWork`) bloquean la fila con `SELECT … FOR UPDATE` solo cuando el caso de uso va a mutar.
- **Errores**: un fallo de la base se convierte en `DomainError::Unavailable` con solo el SQLSTATE; nunca el SQL ni los valores (NFR-003).

### Aprovisionamiento de los roles (operación)

Cada contexto tiene su rol SQL, dueño solo de su esquema (ADR-002). `scripts/provision_database.sql` crea los siete roles y esquemas en una base nueva; lo ejecuta el administrador de la base, **antes del primer arranque**, con las contraseñas en el entorno (la cabecera del script las enumera). Se puede repetir: actualiza las contraseñas.

```bash
psql "<URL del administrador>" -f scripts/provision_database.sql
```

Después, cada contexto se conecta con su variable `IDP_DATABASE_URL_<CONTEXTO>` y el rol `idp_<contexto>_app`. El rol aplica las migraciones de su esquema al arrancar. El script no cambia el dueño de tablas que ya existan: en una base creada con un solo rol, como la de desarrollo, sigue valiendo `IDP_DATABASE_URL`, y el servicio avisa al arrancar de que los contextos comparten rol.

### `key-management`: esquema, migraciones y rol

Mismo patrón que `client-registry` (SeaORM, `search_path` fijo por conexión, migraciones con candado consultivo, lecturas sin bloqueo y `SELECT … FOR UPDATE` solo al mutar):

- **Esquema aislado `idp_key_management`**, con sus tablas (`keys`, `audit_events` append-only con triggers, `outbox`, `outbox_confirmations`, `outbox_failed_events`), sus índices y su propia tabla de migraciones `seaql_migrations`. Nada en `public` ni claves foráneas hacia otros esquemas.
- **Concurrencia entre instancias**: índices únicos parciales `keys_one_active_per_alg` y `keys_one_next_per_alg` garantizan como mucho una clave activa y una siguiente por algoritmo.
- **Migraciones** (`key_management/infrastructure/postgres/migration/`): `m20261209_000001` (claves), `…_000002` (auditoría), `…_000003` (outbox). Se aplican al arrancar.
- **Rol**: `idp_key_management_app` (ver «Aprovisionamiento de los roles»).

## Ejecutar

Variables de entorno (los valores secretos nunca se imprimen). `TEST_DATABASE_URL` apunta a una base de **pruebas**: cada prueba crea y borra su propio esquema temporal (`idp_test_<hex>`), así que el usuario necesita permiso para crear y borrar esquemas.

En desarrollo se pueden definir en `.env.local` (ver `.env.example`; está en `.gitignore`). El binario y las pruebas de Postgres lo cargan con `dotenvy`; las variables ya presentes en el entorno tienen prioridad y un archivo ausente se ignora.

Con Docker, desde la raíz del repositorio (requiere `.env.local` y los certificados `cert.pem` y `key.pem` en `~/.idp-dev-certs`):

```bash
docker compose up -d --build --wait     # IdP (https://localhost:8443), PostgreSQL y Mailpit
docker compose up -d --wait postgres mailpit   # base y buzón, para usar `cargo run`
docker compose up -d --wait postgres-test   # base desechable para `cargo test`
```

PostgreSQL publica `127.0.0.1:5435` y persiste en `.docker-data/postgres`. Al crearse, prepara la base `yimall` con el rol `idp_app` y los esquemas `idp_*`. En `.env.local`: `IDP_DATABASE_URL=postgres://idp_app:idp_local@127.0.0.1:5435/yimall` y `TEST_DATABASE_URL=postgres://postgres:test_local@127.0.0.1:5436/postgres`. El compose reemplaza la URL, la dirección y las rutas TLS por las del contenedor. `IDP_DB_PASSWORD` cambia la clave de desarrollo, pero solo al crear la base; después exige un `ALTER ROLE`.

Mailpit recibe todos los correos del entorno local y los muestra en <http://localhost:8025>; no reenvía nada a internet. El compose ya configura el contenedor del IdP; para `cargo run`, en `.env.local`:

```bash
IDP_SMTP_URL=smtp://127.0.0.1:1025
IDP_SMTP_FROM="Yimall <no-responder@yimall.localhost>"
IDP_SMTP_ALLOW_PLAINTEXT=true
```

Para enviar correos reales con Docker, define `IDP_SMTP_URL` e `IDP_SMTP_FROM` en `.env.local` y agrega el segundo archivo. Con la [retransmisión SMTP de Google Workspace](https://support.google.com/a/answer/2956491), autorizada por IP, no hay usuario ni clave; la ruta de la URL es el nombre con el que el motor se presenta (`EHLO`), que debe ser el dominio propio:

```bash
# IDP_SMTP_URL=smtp://smtp-relay.gmail.com:587/ejemplo.co?tls=required
# IDP_SMTP_FROM="Yimall <persona@ejemplo.co>"
docker compose -f docker-compose.yaml -f docker-compose.smtp.yaml up -d --wait server
```

En Render, las IP de salida se comparten entre todos los servicios de la región: autorizarlas dejaría enviar como el dominio a cualquiera de ellos. Ahí se usa la misma retransmisión con usuario y contraseña de aplicación:

```bash
IDP_SMTP_URL=smtp://persona%40ejemplo.co:CLAVE@smtp-relay.gmail.com:587/ejemplo.co?tls=required
```

En la regla de Google, activa *Require SMTP Authentication* y desactiva *Only accept mail from the specified IP addresses*: con ella activa, Render recibe un 550 aunque las credenciales sean correctas. `python scripts/test_smtp.py` prueba las credenciales y muestra la respuesta completa del servidor, pero desde la IP de tu equipo.

### Probar OpenID Connect y OAuth 2.0 completos

1. Con el IdP en marcha, `python scripts/register_dev_clients.py` registra un resource server, una aplicación web y el cliente de «Mi cuenta». Copia en `.env.local` las variables `IDP_AUTHZ_*` e `IDP_ACCOUNT_PAGES_CLIENT_ID` que imprime y recrea o reinicia el IdP (`docker compose up -d server`). Si `authorization` ya está habilitado, el token estático se ignora: comenta antes las variables `IDP_AUTHZ_*`, recrea el IdP, registra los clientes y reemplázalas por las nuevas.
2. `python scripts/oidc_flow.py --client-id <aplicación web>` recorre alta, código por correo, `authorize` con PKCE, inicio de sesión, segundo factor por correo, consentimiento, `token`, `userinfo`, refresh y revocación. Pide el secreto del cliente.
3. Para hacerlo a mano en el navegador, `python scripts/demo_app.py --client-id <aplicación web>` levanta una aplicación de prueba en <https://localhost:3000>: inicia sesión, pide el consentimiento, muestra los datos recibidos y cierra la sesión. Los códigos se leen en Mailpit. `python scripts/oidc_flow.py` sin argumentos crea una cuenta ya verificada.

Un cliente de terceros solo recibe refresh token si pide `offline_access` con `prompt=consent`.

Con `cargo run` contra el PostgreSQL local hace falta `IDP_DEV_MODE=true` en `.env.local`, porque esa base no ofrece TLS. El compose ya la define.

### Despliegue

Todo va en Render ([ADR-007](../../docs/adr/ADR-007-host-the-identity-stack-on-render.md)) y se describe en [`render.yaml`](../../render.yaml):

| Recurso | Qué es |
|---|---|
| `identity-gateway` | *Web service*, lo único público: Caddy con las pantallas de `identity-web` y el paso hacia el motor ([`render.caddy`](../../docker/caddy/render.caddy)). |
| `identity-provider` | *Private service*: este motor, sin acceso desde internet. |
| `yimall-db` | PostgreSQL, solo en la red privada. |

**Primera vez:**

1. En Render, **New > Blueprint** con este repositorio. Crea los tres recursos. El primer despliegue de los dos servicios falla: todavía no tienen sus secretos.
2. En `yimall-db`, agrega tu IP a **Access Control** y prepara la base y los secretos. Pide las URL externa e interna de la base y la del servidor de correo:

   ```bash
   python scripts/prepare_render.py
   ```

3. Con los archivos que deja en `~/.idp-render`, en **Environment** de cada servicio:

   | Servicio | Import from .env | Secret Files |
   |---|---|---|
   | `identity-provider` | `idp.env` | `idp.pem`, `idp.key` |
   | `identity-gateway` | — | `idp.pem` |

   Guarda una copia de la carpeta en un gestor de secretos: sin `IDP_KEY_MASTER_KEY` e `IDP_ACCOUNTS_TOTP_KEY` no se recuperan las claves de firma ni los TOTP.
4. Despliega `identity-provider` y, cuando esté en marcha, `identity-gateway`.
5. Crea en el DNS el CNAME de `idp.yimall.co` que indica `identity-gateway`. Con el certificado emitido, desactiva su subdominio `onrender.com`.
6. Registra los clientes, sin la aplicación de prueba. El token es el `IDP_ADMIN_TOKEN` de `idp.env`:

   ```bash
   python scripts/register_dev_clients.py --production --issuer https://idp.yimall.co \
     --resource https://api.yimall.co --api-name "API de Yimall"
   ```

   Agrega a `identity-provider` las tres variables que imprime, borra `IDP_ADMIN_TOKEN` y despliega.
7. Crea tu cuenta en `https://idp.yimall.co/account`, verifica el correo y nómbrala primer administrador. La URL es la externa, con el rol y la contraseña de `IDP_DATABASE_URL_IDENTITY_AND_ACCOUNTS`:

   ```bash
   docker build -t idp .
   read -rs IDP_DATABASE_URL_IDENTITY_AND_ACCOUNTS && export IDP_DATABASE_URL_IDENTITY_AND_ACCOUNTS   # pega la URL
   MSYS_NO_PATHCONV=1 docker run --rm -e IDP_DATABASE_URL_IDENTITY_AND_ACCOUNTS idp /bin/server grant-first-admin persona@ejemplo.co
   ```

8. Quita tu IP de **Access Control**.

**Comprobar antes de abrir a usuarios:** que `idp_client_registry.registration_attempts` guarde tu IP pública, también en un `POST /register` con la cabecera falsa `CF-Connecting-IP: 203.0.113.7`: si guarda esa, cualquiera puede esquivar los límites. Render no documenta `CF-Connecting-IP`, de donde la toma Caddy, ni el rango de su red privada (`IDP_TRUSTED_PROXIES`). Si guarda una IP interna, todos los usuarios comparten límites y un solo bloqueo los deja fuera a todos.

**Certificado interno.** Une a Caddy con el motor y vence a los 825 días. Para renovarlo, crea otro **fuera del repositorio**. Reemplaza `idp.pem` e `idp.key` en `identity-provider`, y solo `idp.pem` en `identity-gateway`: la clave nunca va en el servicio público. Despliega los dos; hay un corte breve.

```bash
MSYS_NO_PATHCONV=1 openssl req -x509 -newkey ec -pkeyopt ec_paramgen_curve:P-256 -nodes -days 825 \
  -keyout ~/.idp-render/idp.key -out ~/.idp-render/idp.pem -subj /CN=idp.internal -addext subjectAltName=DNS:idp.internal
```

**Salud.** `GET /health/live` responde 200 mientras el proceso atiende; `GET /health/ready`, 200 si la base contesta en 2 segundos y 503 si no. Render solo hace chequeos TCP a un servicio privado: el puerto se abre cuando las migraciones terminaron, así que una base caída se ve en los logs y en los errores 503, no en el estado del servicio. Caddy no publica `/health/*`; el suyo es `/gateway-health`. La imagen trae su `HEALTHCHECK`.

**Apagado.** Con `SIGTERM` deja de aceptar conexiones, espera las peticiones en curso hasta 20 segundos y las tareas periódicas hasta 5. Cabe en los 30 segundos que Render da por defecto.

**Base de datos.** La URL interna de Render admite `sslmode=require`, pero no `verify-ca` ni `verify-full`: cifra sin comprobar la identidad del servidor. Con 100 conexiones, `IDP_DATABASE_POOL_SIZE=5` deja lugar a dos instancias durante un despliegue (70).

**Logs.** Una línea JSON por suceso en la salida estándar ([IDP-ADR-002](../../docs/adr/identity-provider/IDP-ADR-002-emit-structured-logs-with-tracing.md)). Cada respuesta lleva `X-Request-Id`: con ese valor se encuentran todas las líneas de la petición (`span.request_id`). El registro de una petición tiene `method`, `route` (la plantilla, no la ruta recibida), `status` y `duration_ms`; los errores 5xx salen como `WARN` y las rutas de salud solo en `debug`.

**Comprobarlo antes de publicar:**

```bash
docker build -t idp:smoke . && bash scripts/smoke_test.sh idp:smoke
```

### Administración

Con `authorization` habilitado, toda API `/admin/*` exige el access token de una cuenta con el rol `admin`, activa y con `acr=mfa`, dirigido a este Identity Provider (`openid`). El rol y el estado se comprueban en cada petición; `IDP_ADMIN_TOKEN` se ignora.

Puesta en marcha:

1. Sin `authorization` no puede haber access tokens: `IDP_ADMIN_TOKEN` sirve para registrar el resource server y las aplicaciones (`scripts/register_dev_clients.py`).
2. Configura `IDP_AUTHZ_*`, reinicia y quita `IDP_ADMIN_TOKEN`.
3. La persona crea su cuenta y verifica su correo.
4. El operador la nombra primer administrador. Solo funciona si ninguna cuenta tiene el rol, y solo necesita `IDP_DATABASE_URL_IDENTITY_AND_ACCOUNTS` o `IDP_DATABASE_URL`, que también aquí debe exigir TLS fuera del modo de desarrollo:

```bash
cargo run -- grant-first-admin persona@ejemplo.co
MSYS_NO_PATHCONV=1 docker compose run --rm server /bin/server grant-first-admin persona@ejemplo.co
```

5. Al iniciar sesión con `acr_values=mfa` inscribe su segundo factor. A los demás administradores los nombra con `PUT /admin/accounts/{sub}/admin-role`.

### Mi cuenta

«Mi cuenta» es un cliente OpenID Connect del propio IdP, cuyas pantallas son de `identity-web`: público, `propio`, con PKCE, `scope` `openid` y `redirect_uri` `<IDP_ISSUER>/account/callback`. `scripts/register_dev_clients.py` lo registra; su `client_id` va en `IDP_ACCOUNT_PAGES_CLIENT_ID`. Sin esa variable, o sin `authorization`, su API (`/accounts/me*`) no existe y las pantallas no pueden mostrar la cuenta.

### Variables de entorno

| Variable | Obligatoria | Descripción |
|---|---|---|
| `IDP_TLS_CERT_PATH`, `IDP_TLS_KEY_PATH` | sí | Certificado y clave PEM. Sin ellas el binario no arranca: solo se sirve con TLS (NFR-004). |
| `IDP_REGISTRATION_ENDPOINT` | sí | URL pública `https` de `/register` (base de `registration_client_uri`). |
| `IDP_BIND_ADDR` | no | Por defecto `0.0.0.0:8443`. |
| `IDP_TRUSTED_PROXIES` | detrás de un proxy | Direcciones IP o rangos, separados por comas, de los proxies de confianza. Solo de ellos se acepta la IP del cliente en `X-Forwarded-For`, que el proxy debe **sobrescribir** con una sola IP. Sin ella la cabecera se ignora; detrás de un proxy, todos los usuarios compartirían límites y bloqueos. |
| `IDP_TERMS_URL`, `IDP_DATA_POLICY_URL` | no | URL `https` de los términos y de la política de datos. `GET /accounts/terms` las entrega al registro; sin ellas responde `null`. |
| `IDP_ADMIN_TOKEN` | no | Token estático solo para la **puesta en marcha**, mientras `authorization` está deshabilitado. Con `authorization` habilitado se ignora (ver «Administración»). |
| `IDP_MAX_BODY_BYTES` | no | Límite de cuerpo; 64 KiB por defecto. |
| `IDP_DATABASE_URL` | sí, salvo que todos los contextos tengan la suya | `postgres://…?sslmode=require`. La usan los contextos sin URL propia. Debe exigir TLS (`require`, `verify-ca` o `verify-full`); sin eso el binario no arranca. Solo en modo de desarrollo puede faltar (almacenamiento **en memoria**, se pierde al reiniciar) o ir sin TLS. |
| `IDP_DATABASE_URL_CLIENT_REGISTRY`, `…_KEY_MANAGEMENT`, `…_AUDIT_AND_SECURITY`, `…_IDENTITY_AND_ACCOUNTS`, `…_AUTHENTICATION`, `…_AUTHORIZATION`, `…_CONSENT_AND_GRANTS` | en producción | URL del rol dedicado de cada contexto (ADR-002). |
| `IDP_DATABASE_POOL_SIZE` | no | Conexiones máximas **por contexto**; 10 por defecto. El total por instancia es 7 veces este valor, y el doble durante un despliegue sin corte. |
| `IDP_DEV_MODE` | no | `true` permite arrancar sin base de datos ni correo, y con una base sin TLS. Solo para desarrollo. |
| `IDP_LOG_FORMAT` | no | `json` (por defecto) o `text`, más cómodo en desarrollo. |
| `IDP_LOG_LEVEL` | no | `error`, `warn`, `info` (por defecto) o `debug`. De las bibliotecas de terceros solo se emiten avisos y errores. |
| `IDP_SMTP_URL` | sí, salvo en modo de desarrollo | Servidor de correo: `smtps://usuario:clave@host`, `smtp://usuario:clave@host:587?tls=required` (STARTTLS) o, solo en desarrollo, `smtp://host:1025`. Los caracteres especiales de la clave van codificados (`@` → `%40`). Si falta, los correos se quedan en memoria y no llegan a nadie, con aviso en stderr. |
| `IDP_SMTP_FROM` | con `IDP_SMTP_URL` | Remitente: `Yimall <no-responder@yimall.co>`. |
| `IDP_SMTP_ALLOW_PLAINTEXT` | no | `true` admite un servidor sin TLS obligatorio. Solo para desarrollo: los códigos viajan en claro. |
| `IDP_ISSUER` | sí | URL pública `https` del Identity Provider, sin consulta ni fragmento (p. ej. `https://idp.yimall.co`). Es el `issuer` del descubrimiento y de ella sale el `jwks_uri` (`<IDP_ISSUER>/jwks.json`). Ausente o inválida: el binario no arranca. |
| `IDP_ACCOUNT_PAGES_CLIENT_ID` | no | `client_id` de «Mi cuenta» (ver «Mi cuenta»). Sin ella «Mi cuenta» no funciona. |
| `IDP_KEY_MASTER_KEY` | no (ver modo degradado) | Clave maestra de 32 bytes en base64 (`openssl rand -base64 32`) con la que se cifra el material privado (AES-256-GCM). Ausente o inválida: **modo degradado** (ver abajo), no error de arranque. Nunca se imprime. |

```bash
cargo run
cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test
TEST_DATABASE_URL=postgres://… cargo test   # incluye storage_contract contra Postgres real
```

## `client-registry`

### Administración (FR-070, FR-096, BR-022)

`/admin/initial-access-tokens*`, `/admin/clients*` y `/admin/audit-events`. Quién puede usarlas: ver «Administración».

| Error | Estado | Cuándo |
|---|---|---|
| `unauthenticated` | 401 | Sin credencial o con una inválida |
| `insufficient_user_authentication` | 401 | Administrador sin `mfa`; `WWW-Authenticate: Bearer error="insufficient_user_authentication", acr_values="mfa"` (RFC 9470) |
| `forbidden` | 403 | Cuenta que no es administradora, o token de un cliente |
| `invalid_request` | 400 | Petición mal formada |
| `not_found` | 404 | El cliente o el initial access token no existe |
| `invalid_state_transition` | 409 | Transición de estado no permitida |
| `client_has_no_secret` | 409 | Rotación en un cliente que no usa secreto |
| `temporarily_unavailable` | 503 | Una dependencia no responde |

### Outbox y avisos (ADR-004, FR-097 a FR-103)

`client_suspended`, `client_reactivated`, `client_revoked`, `client_promoted`, `client_demoted`, `client_deleted` y `client_secret_rotated` se guardan en el `outbox` de `idp_client_registry` **en la misma transacción** que el cliente y la auditoría. Carga: `event_type`, `client_id`, `occurred_at`, `actor` y, al cambiar de nivel, `trust_level`. El relay los entrega a:

- la copia central de `audit-and-security`;
- su suscriptor de ciclo de vida, que pausa, reanuda o elimina el stream SSF del cliente.

Con `authorization` habilitado, un tercer suscriptor (`ConsentNoticeSubscriber`) avisa a `consent-and-grants` de las revocaciones, las eliminaciones y los cambios de nivel (FR-097 a FR-099). Cada aviso espera como mucho 10 segundos. Mientras uno no se confirma, los eventos posteriores **del mismo cliente** esperan.

### IP bloqueada (FR-104, FR-105)

`POST /register` responde 429 con `Retry-After` a una IP bloqueada por `audit-and-security`, sin procesar la petición. Si la consulta falla o no responde a tiempo, el registro sigue. El resto de rutas no consulta el bloqueo.

## `key-management`

### Qué hace

Genera, custodia, publica y rota las claves del Identity Provider: RS256, ES256 y EdDSA (firma) y RSA-OAEP / RSA-OAEP-256 (cifrado de request objects), con JOSE (JWS/JWE/JWK) mínimo propio sobre RustCrypto (sin OpenSSL). El `kid` es la huella RFC 7638 (SHA-256 del JWK público canónico) en base64url. La firma y el descifrado son casos de uso internos para `authorization` (sin ruta HTTP).

### Custodia y modo degradado (FR-031, FR-033)

El material privado se guarda cifrado con AES-256-GCM (PKCS#8 DER, nonce aleatorio de 96 bits, AAD = `kid` + versión de formato) con la clave de `IDP_KEY_MASTER_KEY` (sin KDF). Si la clave maestra falta, no es base64 de 32 bytes o no descifra una muestra del material guardado, el servicio **arranca en modo degradado** (se informa por stdout con la causa, sin secretos):

- publica el JWKS y el descubrimiento con las claves ya guardadas;
- no genera, activa ni rota nada (el programador ni arranca) y firmar y descifrar se rechazan;
- la API de administración consulta, pero rotar o revocar una clave activa o siguiente responde 503 `temporarily_unavailable`; revocar una clave retirada se permite (no genera nada).

En el primer arranque con custodia disponible se genera una clave por algoritmo (si un algoritmo ya tiene claves pero ninguna activa, lo recupera el programador).

### Rutas públicas

| Ruta | Respuesta |
|---|---|
| `GET /jwks.json` | 200 con el JWKS (activas, siguientes y retiradas) y `Cache-Control: max-age=3600` (FR-027). Sin material privado. |
| `GET /.well-known/openid-configuration` | 200 con el documento compuesto con los campos que aporta cada contexto (`client-registry` y, habilitado, `authorization`) y el `jwks_uri` propio. 503 `temporarily_unavailable` si un contexto requerido nunca entregó sus campos (FR-038). Usa los últimos campos entregados si un contexto deja de entregarlos. |
| `GET /.well-known/ssf-configuration` | 200 con los metadatos del transmisor SSF si algún contexto los aporta; **404 `not_found` mientras ningún contexto aporte campos SSF** (decisión 28; hoy ninguno lo hace, así que responde 404 hasta que exista `audit-and-security`). |

Cada contexto aporta sus campos mediante el puerto `DiscoveryContributor`; solo `client-registry` lo implementa hoy y es el único contexto requerido para el descubrimiento (cada contexto nuevo pasa a requerido al implementarse).

### API de administración

Todas las rutas exigen un administrador (ver «Administración»), devuelven `Cache-Control: no-store` y las fechas van en segundos Unix. Los errores tienen el cuerpo `{"error", "error_description"}` común con `client-registry` (BR-014).

| Ruta | Éxito | Rechazos |
|---|---|---|
| `GET /admin/keys` | 200 `{"keys": [{kid, alg, use, status, generated_at, published_at?, activated_at?, retired_at?, expired_at?, revoked_at?, discarded_at?}]}` | 401 `unauthenticated` |
| `POST /admin/keys/rotate/{alg}` | 201 `{"key": {…}}` (la clave siguiente publicada; se activa 24 h después) | 400 `unsupported_algorithm`, 409 `rotation_in_progress`, 503 en modo degradado |
| `POST /admin/keys/{kid}/revoke` | 200 `{"revoked": {…}, "discarded"?: {…}, "replacement"?: {…}}` (`discarded` si se revocó la activa y había siguiente; `replacement` si se generó otra clave) | 404 `not_found` (incluido un `kid` mal formado), 409 `key_not_revocable` (expirada, revocada o descartada), 503 si es la activa o la siguiente en modo degradado |
| `GET /admin/key-events` | 200 `{"events": [{event_type, kid, alg, occurred_at, actor_kind, administrator_id?}]}` | 401 `unauthenticated` |

Cualquier fallo interno responde 503 `temporarily_unavailable` con un mensaje genérico. El actor de toda la cadena de una revocación (descarte, generación y activación del reemplazo) es el administrador.

**FR-039** se cumple con `authorization` habilitado. Durante la puesta en marcha, el actor de la auditoría es `static-admin-token`.

### Programador de rotación

Una tarea tokio por instancia sondea cada 60 s (fijo en código, sin configuración). Los plazos también son constantes de código: la siguiente se publica 24 h antes de los 90 días de la activa; se activa 24 h después de publicada (también si fue una rotación manual o el reemplazo de una siguiente revocada, sin esperar los 90 días de la activa); la retirada expira a los 24 h + 15 min (vida máxima de token de 15 min + 24 h); la activa que llega a 97 días sin rotar pasa a retirada con el evento `disabled_by_limit` y se restablece. Un intento fallido guarda `rotation_failed` y reintenta con espera exponencial de 1 min a 1 h (en memoria, por instancia). Con varias instancias, las transiciones usan `FOR UPDATE` y los índices únicos parciales: quien pierde la carrera no falla ni duplica.

### Outbox y relay (ADR-004, FR-042)

Las revocaciones de clave, los fallos de rotación y las deshabilitaciones por límite se guardan además en la tabla `outbox` de `idp_key_management`, **en la misma transacción** que el agregado y la auditoría (tipo, `kid`, `alg`, `occurred_at`, actor y `schema_version`; agregado `key`/`kid`; identificador de evento UUID único). El módulo transversal `src/outbox/` aporta el relay en proceso, una tarea por instancia que sondea cada 1 s, entrega por orden de agregado con reclamo `FOR UPDATE … SKIP LOCKED`, reintenta con backoff de 1 s a 5 min y aparta los errores permanentes en `outbox_failed_events`.

Notas de implementación:

- **Sin suscriptores, las filas quedan pendientes** (decisión 26): una fila cuyo tipo no tiene suscriptor registrado (`SubscriberRegistry`) permanece en `outbox` hasta que exista uno (el ADR no cambia). Hoy está suscrita la copia central de `audit-and-security`. Una fila solo se elimina cuando todos los suscriptores vigentes confirmaron.
- **El apartado es por suscriptor** (decisión 27): un evento envenenado para un suscriptor se aparta solo para él; los demás siguen recibiéndolo.
- La entrega es al menos una vez: los suscriptores deben ser idempotentes por identificador de evento.

### Cabeceras de seguridad comunes (FR-043)

Todas las respuestas de ambos routers (éxito, errores, 404, 405 y 413) llevan las cabeceras de FR-030 a FR-033 de `audit-and-security`: `Strict-Transport-Security: max-age=31536000; includeSubDomains`, `X-Content-Type-Options: nosniff`, `Referrer-Policy: no-referrer` y `Content-Security-Policy: frame-ancestors 'none'`. Los valores viven en `shared_kernel::security_headers` (solo texto, sin HTTP) y cada `interface` los aplica con su capa axum. `client-registry` conserva `Cache-Control: no-store` y `Pragma: no-cache` en todas sus respuestas; `key-management` añade `no-store` solo a la API de administración y el JWKS conserva su `max-age=3600`.

## `audit-and-security`

Copia central inmutable de eventos (90 dias), detecciones y alertas, bloqueo de IP por una hora, webhook de alertas, transmisor SSF (push y poll) y auditoria propia inmutable e indefinida. Esquema PostgreSQL `idp_audit_and_security` (11 migraciones; usa `IDP_DATABASE_URL`, o memoria volatil sin ella).

### Rutas (todas con `no-store` y las cabeceras comunes)

| Ruta | Quien |
| --- | --- |
| `GET /admin/security-events`, `GET /admin/alerts`, `GET /admin/ip-blocks`, `POST /admin/ip-blocks/{ip}/unblock`, `/admin/streams/...` | administrador |
| `GET /admin/security-audit-events` | administrador: auditoria propia (filtros `type`, `client_id`, `ip`, `from`, `to`; paginas de 100 con `?page=N` y `has_more`; cada consulta se audita) |
| `/ssf/stream`, `/ssf/status`, `/ssf/verify`, `/ssf/poll` | cliente receptor (access token `ssf.manage`; `IDP_SSF_CLIENTS` solo sin `authorization`) |
| `/.well-known/ssf-configuration` | publico (aporte al descubrimiento) |

**Colision de ruta (decision pendiente):** el SPEC pide `GET /admin/audit-events`, pero `client-registry` ya sirve esa ruta; la de este contexto se monta en `/admin/security-audit-events` (constante `AUDIT_SECURITY_EVENTS_PATH`) hasta que se decida el nombre.

### Variables

`IDP_ALERT_WEBHOOK_URL` + `IDP_ALERT_WEBHOOK_SECRET`, `IDP_SSF_CLIENTS`, `IDP_AUDIT_DELIVERY_INTERVAL_SECS`, `IDP_AUDIT_BLOCK_EXPIRY_INTERVAL_SECS`, `IDP_AUDIT_MAINTENANCE_INTERVAL_SECS` (ver `.env.example`). Una configuracion invalida impide el arranque y el error nombra solo la variable.

### Tareas periodicas

Se lanzan con `tokio::spawn` y se apagan con el mismo cierre ordenado del servidor: entrega al webhook (solo con webhook configurado), firma y envio push de SETs y barrido poll de 7 dias (solo con transmisor), purga de la copia central y cierre de bloqueos expirados (siempre). Los errores se registran sin datos sensibles.

### Auditoria propia

Alertas y bloqueos se auditan en la misma transaccion que el hecho; los intentos de webhook y los cambios de stream/SET se auditan tras confirmar (un fallo de auditoria ahi se registra y no deshace la operacion, a revisar con el SPEC). Una consulta de auditoria que no puede auditarse no devuelve datos (503).

### Desviaciones provisionales y pendientes

- FR-037: clientes SSF por token estatico mientras `authorization` esta deshabilitado.
- `reject_blocked_ip` se aplica a `POST /register` de `client-registry`, a `POST /accounts/register`, a los endpoints de inicio de sesion de `authentication` y a `POST /token` de `authorization` (ver sus secciones).
- La copia central recibe los eventos de `client-registry`, `key-management`, `identity-and-accounts`, `authentication`, `authorization` y `consent-and-grants`.
- «¿Qué clientes tienen relación con este usuario?» une los que tienen tokens activos (`authorization`) y los que tienen una concesión (`consent-and-grants`). Si uno de los dos no responde, la consulta falla y se reintenta.
- Las pruebas de PostgreSQL de este contexto requieren `TEST_DATABASE_URL`; sin ella se omiten.

## `identity-and-accounts`

Cuentas de personas: autorregistro con verificación de correo, verificación de credenciales y consulta de cuentas para otros contextos, segundos factores (TOTP y correo), códigos de respaldo y la auditoría local de todo ello. Esquema PostgreSQL `idp_identity_and_accounts` (12 migraciones: cuentas, verificaciones, cambios de correo y contadores, factores y códigos, `outbox` y `audit_events`; usa `IDP_DATABASE_URL`, o memoria volátil sin ella). Especificación: `docs/brain/identity-provider/identity-and-accounts/SPEC.md`; seguimiento: `odd/tasks/identity-provider-identity-and-accounts.md`.

### Rutas (todas con `no-store` y las cabeceras comunes)

| Ruta | Quién |
| --- | --- |
| `POST /accounts/register` (pasa por `reject_blocked_ip`: IP bloqueada → 429), `POST /accounts/verify-email`, `POST /accounts/resend-code` | público; la IP sale del socket |
| `PUT` y `DELETE /admin/accounts/{sub}/admin-role` | administrador: otorga o retira el rol `admin` a otra cuenta activa, 204. Cuenta no activa → 409 `invalid_state_transition`; a sí mismo o al último administrador activo → 409 `conflict` |
| `POST /admin/accounts/{sub}/deactivate`, `/reactivate` y `/cancel-deletion`; `DELETE /admin/accounts/{sub}` | administrador: 200 con `sub`, `state` y `deletion_due_at` (segundos Unix o `null`). Borrar da 30 días de gracia; una cuenta pendiente se elimina al instante. Estado que no lo permite → 409 `invalid_state_transition`; desactivarse o borrarse a sí mismo, o al último administrador activo → 409 `conflict`; inexistente o borrada → 404 |
| `GET /admin/accounts/audit-events` | administrador: filtros `type`, `sub`, `ip`, `from`, `to`; más reciente primero; páginas de 100 con `?page=N` y `has_more`; cada consulta se audita (`audit_queried`) y, si no puede auditarse, responde 503 sin datos |
| `/accounts/me*`, `/accounts/sign-in`, `/accounts/cancel-deletion` | la persona, con su sesión o con el enlace del correo (ver [«API para `identity-web`»](#api-para-identity-web)) |
| `GET /account/callback` | vuelta de `authorization`; si no puede terminar, lleva a `/account/sign-in-failed`, de la interfaz |

La sesión de «Mi cuenta» es el access token, en la cookie `__Host-idp_account`: se comprueba en cada petición y dura 15 minutos; se renueva sin pedir credenciales mientras siga abierta la sesión de `authentication`. Pedir el cambio de correo, cambiar la contraseña y borrar la cuenta exigen una autenticación de 300 segundos o menos, con el segundo factor si la cuenta tiene uno.

Los casos de uso de credenciales, consulta de cuentas y factores no tienen ruta HTTP: son puertos de entrada en proceso para `authentication` y `authorization` (`IdentityAdapters::verify_credentials()`, `query_account()`, `verify_totp()`…).

### Eventos publicados (ADR-004, FR-107)

En la misma transacción que el hecho se escriben la auditoría local y el mensaje del `outbox` con estos literales: `admin_role_granted`, `admin_role_revoked`, `account_deactivated`, `account_reactivated`, `account_deletion_requested`, `account_deletion_canceled`, `account_deleted`, `account_registered`, `email_verified`, `registration_code_sent`, `registration_code_failed`, `second_factor_enrolled`, `second_factor_confirmed`, `backup_codes_generated`, `backup_code_used`, `email_changed`, `password_changed`, `totp_verified`, `totp_rejected`, `credentials_verified`, `credentials_rejected`, `account_queried`. La carga útil de primer nivel lleva `event_type`, `sub`, `actor`, `occurred_at` y, si se conocen, `ip` y `user_agent` (saneado, ≤ 256 caracteres); nunca perfil, credenciales, códigos ni secretos. El identificador único del evento es el `event_id` que asigna el `outbox` (se guarda también como `source_event_id` en la auditoría). `audit_queried` (consulta del administrador) y `profile_updated` son solo locales: no se publican. Un relay propio entrega al suscriptor de copia central de `audit-and-security` (origen `identity-and-accounts`).

Las lecturas y los rechazos (`credentials_*`, `totp_rejected`, `account_queried`) se auditan en una transacción mínima y, si eso falla, **no se niega el acceso** (se registra sin datos); las escrituras (alta, verificación, factores, código aceptado) fallan si no se puede dejar el evento.

### Variables

`IDP_DATABASE_URL`, `IDP_ADMIN_TOKEN`, `IDP_ACCOUNTS_TOTP_KEY` (opcional; sin ella el TOTP falla cerrado), `IDP_PASSWORD_ARGON2_MEMORY_KIB` / `_ITERATIONS` / `_PARALLELISM`, `IDP_ACCOUNTS_HOUSEKEEPING_INTERVAL_SECS`, `IDP_ACCOUNT_PAGES_CLIENT_ID`, `IDP_SMTP_*` (ver «Ejecutar»). Un valor presente pero inválido impide el arranque y el error nombra solo la variable.

### Tareas periódicas

Relay del `outbox` (una tarea por instancia), limpieza de intentos, envíos, verificaciones y cambios de correo vencidos, y eliminación de los datos de las cuentas cuya gracia terminó (FR-034). Se apagan con el cierre ordenado del servidor. `IDP_ACCOUNTS_HOUSEKEEPING_INTERVAL_SECS` admite como máximo 43200 (12 horas), para eliminar los datos dentro de las 24 horas.

Al eliminar los datos se borra la fila de `accounts` con sus factores y códigos; en `erased_accounts` quedan solo el `sub` y la aceptación de los términos.

### Avisos de baja (FR-049, FR-050)

Al desactivar, borrar o eliminar una cuenta, el relay avisa a `authorization` (revoca sus tokens), a `authentication` (cierra sus sesiones) y a `consent-and-grants` (elimina sus concesiones, solo con la cuenta eliminada). Reintenta solo a quien no confirmó, a 1 segundo y duplicando hasta 5 minutos; mientras tanto retiene los eventos posteriores de esa cuenta para todos.

Al cambiar la contraseña, el mismo relay pide a `authentication` cerrar todas las sesiones de la cuenta, y `authentication` avisa a la persona por correo.

### Contraseñas filtradas (FR-082)

Una contraseña nueva se rechaza si está en la lista local o en la API de `IDP_AUTHN_HIBP_URL`, cuando está configurada; si la API no responde en 2 segundos, decide la lista local. Esa lista va dentro del binario y se genera en cada versión desde una lista pública ya descargada:

```bash
python scripts/build_leaked_passwords.py lista-publica.txt --source <URL>
```

La actual es provisional, escrita a mano.

### Desviaciones provisionales y pendientes

- `second_factor_enrolled`/`second_factor_confirmed`/`backup_codes_generated` se señalan a SSF como cambio de credencial `totp` (`CredentialType` no distingue factor por correo ni códigos de respaldo); los `credentials_rejected` y `totp_rejected` alimentan la detección de «una IP, muchas cuentas»/«una cuenta, muchas IP», pero el selector de inicios fallidos admite un solo origen, así que los fallos de `authentication` no se cuentan junto con ellos.
- Un código de respaldo rechazado no tiene literal en el catálogo y no se audita ni se cuenta.
- La foto de perfil (US-005) no se guarda: espera un almacén de objetos ([IDP-ADR-001](../../docs/adr/identity-provider/IDP-ADR-001-store-profile-pictures-in-an-object-store.md), propuesto).
- Sin probar: NFR-001 a NFR-003 (rendimiento y disponibilidad), NFR-007 (homogeneidad estadística de tiempos) y NFR-009 a NFR-012 y NFR-015 (pantallas y copias de seguridad).

## `authentication`

Sesiones SSO, inicio de sesión con contraseña y segundo factor, inscripción de factor, cierre de sesión, recuperación de contraseña, avisos de seguridad y auditoría propia. Esquema PostgreSQL `idp_authentication` (usa `IDP_DATABASE_URL_AUTHENTICATION` o, sin ella, `IDP_DATABASE_URL`, y aplica sus migraciones al arrancar). Especificación: `docs/brain/identity-provider/authentication/SPEC.md`; seguimiento: `odd/tasks/identity-provider-authentication.md`. Consume `identity-and-accounts` solo por sus ACL (casos de uso en proceso).

### Sin `authorization` (adaptador provisional)

Con `authorization` habilitado (ver su sección) el contrato es el real: la solicitud pendiente, el resultado y la revocación de las sesiones cerradas van a ese contexto. Deshabilitado, queda **en memoria** (`InMemoryAuthorization`, decisión 2): nadie crea solicitudes pendientes, así que las rutas `/authn/requests/…` no encuentran ninguna, y los avisos de sesiones terminadas se dan por entregados dentro del proceso.

### Rutas (API JSON; todas con `no-store` y las cabeceras comunes)

| Ruta | Quién |
| --- | --- |
| `GET /authn/csrf`; `POST /authn/requests/{id}/resolve`, `/account`, `/cancel`, `/self-registration`, `/registration-return`; `POST /authn/logout/resolve`, `/confirm`, `/reject` | usuario final |
| Inicio de sesión (pasan por `reject_blocked_ip`): `POST /authn/requests/{id}/login`; `…/second-factor` (GET, POST) y `…/second-factor/email-code`; `…/enrollment`, `…/enrollment/totp`, `…/enrollment/email-code`; `…/recovery`, `…/recovery/code`, `…/recovery/second-factor` (GET, POST), `…/recovery/second-factor/email-code`, `…/recovery/password` | usuario final |
| `GET /admin/authn/audit-events` | administrador |

Toda petición que cambia estado exige `X-CSRF-Token` y un `Origin` igual al de `IDP_ISSUER`. Una IP bloqueada recibe 429 con `Retry-After` en los endpoints de inicio de sesión; si la consulta falla o tarda más de 2 s, la petición se atiende (FR-108).

### Pantallas (BR-021)

Son de [`identity-web`](../identity-web/README.md) (ADR-006): este contexto entrega por su API el paso que sigue. Las rutas de recuperación pasan por `reject_blocked_ip`; las de cierre de sesión, no. El rechazo del cierre de sesión no se comunica a `authorization` (decisión D-07).

### Variables

`IDP_AUTHN_HIBP_URL` (opcional, solo `https`; sin ella no se llama a ningún tercero y decide solo la lista local de `identity-and-accounts`) e `IDP_AUTHN_MAINTENANCE_INTERVAL_SECS` (por defecto 60), además de `IDP_DATABASE_URL`, `IDP_ADMIN_TOKEN`, `IDP_SMTP_*`, `IDP_ISSUER` e `IDP_MAX_BODY_BYTES`. Un valor presente pero inválido impide el arranque y el error nombra solo la variable.

### Tareas periódicas

Cuando una ruta asigna el identificador de navegador (`GET /authn/csrf`, `POST …/login`, `…/recovery` y `…/recovery/code` sin la cookie `__Host-idp_browser`), las sesiones válidas que la petición demuestra con sus cookies de ranura se asocian al nuevo identificador (FR-110) sin cambiar `sid`, instantes, ranura ni cookie; si no se puede, responde 503 sin fijar la cookie.

Relay del `outbox` hacia la copia central y mantenimiento de sesiones (cierra las vencidas, FR-053, y avisa a `authorization`); ambas se apagan con el cierre ordenado. El mantenimiento purga además, en lotes y sin generar eventos, lo que ya no puede decidir nada: fallos fuera de la ventana de 5 minutos y bloqueos terminados, logins pendientes y recuperaciones vencidos (10 minutos), códigos de correo vencidos o agotados, envíos fuera de la ventana de 15 minutos y navegadores conocidos pasados 90 días desde la última autenticación.

### Desviaciones provisionales y pendientes

- La recuperación espera a que el servidor SMTP acepte el código (hasta 2 s) solo si la cuenta existe: el tiempo de respuesta puede revelarlo (NFR-006). Hay que resolverlo antes de producción.
- Un envío que supere 2 s se da por fallido, aunque el correo pueda llegar.
- Sin probar: NFR-001, NFR-002 (rendimiento), NFR-003 (disponibilidad), NFR-004 (rechazo de HTTP en claro, solo por construcción del servidor), NFR-006 (homogeneidad de tiempos), NFR-008 (accesibilidad: sin revisión manual ni herramienta automática) y NFR-009 (solo inspección); NFR-007 sin búsqueda automática sobre los logs; el arranque completo contra PostgreSQL y la red real contra la API de contraseñas filtradas.

## `authorization`

Servidor de autorización OAuth 2.0 / OpenID Connect. Esquema PostgreSQL `idp_authorization` (usa `IDP_DATABASE_URL_AUTHORIZATION` o, sin ella, `IDP_DATABASE_URL`, y aplica sus migraciones al arrancar). Especificación: `docs/brain/identity-provider/authorization/SPEC.md`; seguimiento y decisiones para revisar: `odd/tasks/identity-provider-authorization.md`.

**Habilitarlo:** `IDP_AUTHZ_RESOURCE_SERVERS` (`client_id=uri,…`) e `IDP_AUTHZ_DEFAULT_RESOURCE_SERVER`. Sin ambas no existe ninguna de sus rutas ni sus campos del descubrimiento. `IDP_AUTHZ_MAINTENANCE_INTERVAL_SECS` (por defecto 60).

### Rutas

| Ruta | Quién |
| --- | --- |
| `GET`/`POST /authorize`, `GET /authorize/resume/{id}`, `GET /authorize/consent/{id}` | navegador del usuario |
| `POST /token` (`authorization_code`, `refresh_token`, `client_credentials`; pasa por `reject_blocked_ip`) | cliente |
| `GET`/`POST /userinfo` | access token |
| `POST /revoke` | cliente |
| `POST /introspect` | resource server del catálogo |
| `GET`/`POST /logout`, `GET /logout/resume/{id}` | navegador del usuario |
| `GET /admin/tokens`, `POST /admin/tokens/revoke` | administrador (access token con `acr=mfa`; **no** `IDP_ADMIN_TOKEN`) |

### Con los demás contextos

- `client-registry`, `identity-and-accounts`, `key-management`, `authentication` y `consent-and-grants`: por ACL en proceso.
- `audit-and-security`: outbox propio y relay hacia la copia central (revocaciones y rechazos), detección «reuso de credenciales» y señales `session-revoked`, `credential-change` y `account-*`; a su vez autentica por introspección a los receptores SSF y responde qué clientes tienen tokens activos de un usuario.
- Tareas periódicas: relay, barrido de clientes suspendidos y purga de registros vencidos.

### Dependencias que no responden (US-022)

Cada llamada de `authorization` a `client-registry`, `identity-and-accounts`, `key-management`, `authentication` y al consentimiento se abandona a los **2 segundos** (la SPEC no fija el valor; es el mismo de `authentication` y de FR-143) y se trata como caída: 503 `temporarily_unavailable` en los endpoints de API; en `/authorize` y en la vuelta, redirección con ese error si la `redirect_uri` ya se validó y página de error si no. El código o el refresh token presentado no se gasta. La descarga de `jwks_uri` usa el tiempo límite de `client-registry` y la consulta «¿IP bloqueada?» falla abierta a los 2 segundos (FR-143).

### Estado frente al SPEC de `authorization`

- **Sin medir ni verificar:** NFR-001 (rendimiento), NFR-002 (disponibilidad) y NFR-006 (conformidad OpenID; además, PKCE obligatorio probablemente haga fallar «Basic OP» y «Dynamic OP»).
- **Solo por inspección:** NFR-005 (el binario solo sirve TLS) y NFR-007 (valores de 256 bits del generador del sistema).
- **Parcial:** FR-039 (no se pide re-aceptar términos), FR-106 (por consulta y barrido), FR-112 (no filtra por estado de la cuenta), FR-137 (solo en proceso), FR-140 (si el aviso de sesión cerrada llega antes que el de baja, ningún evento lleva el estado), NFR-004 (los registros de operación no se examinan en pruebas).

### Pendiente

- `authorization` no se suscribe a los avisos de `client-registry`: la suspensión de un cliente se aplica por consulta y barrido.

## `consent-and-grants`

Pide el consentimiento del usuario para los clientes de terceros, guarda una concesión por usuario y cliente, y permite consultarla y revocarla. Esquema PostgreSQL `idp_consent_and_grants` (usa `IDP_DATABASE_URL_CONSENT_AND_GRANTS` o, sin ella, `IDP_DATABASE_URL`, y aplica sus migraciones al arrancar). Especificación: `docs/brain/identity-provider/consent-and-grants/SPEC.md`; seguimiento y decisiones para revisar: `odd/tasks/identity-provider-consent-and-grants.md`.

**Habilitarlo:** se habilita junto con `authorization`; no tiene variables propias. Un cliente propio no pide consentimiento.

### Rutas (todas con `no-store` y las cabeceras comunes)

| Ruta | Quién |
| --- | --- |
| `GET`/`POST /consent/interactions/{id}` | navegador del usuario, con su sesión (`decision`: `accept` o `reject`, con token CSRF). La pantalla es `/consent/requests/{id}`, de `identity-web` |
| `GET /consent/grants` (`?page=N`), `DELETE /consent/grants/{client_id}` | usuario final (access token dirigido a este Identity Provider y emitido para un cliente `propio`; otro → 403) |
| `GET /admin/consent/grants` (`sub`, `client_id` o ambos; `?page=N`) | administrador (access token con `acr=mfa`; **no** `IDP_ADMIN_TOKEN`) |
| `DELETE /admin/consent/grants/{sub}/{client_id}` | administrador, igual que arriba |
| `GET /admin/consent/audit-events` | administrador, igual que arriba |

Las páginas son de 100 elementos e incluyen `has_more`.

### Con los demás contextos

- `authorization` pide la decisión y lee el resultado en proceso. Revocar una concesión le avisa por el outbox, y ese aviso revoca los tokens del par usuario y cliente; se reintenta sin límite.
- `client-registry` avisa de revocaciones y cambios de nivel; `audit-and-security` recibe `grant_revoked`, `grant_trimmed` y `grant_deleted`.
- Cada llamada a otro contexto se abandona a los **2 segundos** y se trata como caída: sin respuesta no hay consentimiento.
- Tareas periódicas: relay del outbox y purga de resultados vencidos (cada 5 minutos).

### Pendiente

- Flujo de dispositivo (FR-009, US-012): bloqueado por OQ-001.
- Sin verificar: disponibilidad (NFR-003) y una revisión manual de accesibilidad.

## Estado frente al SPEC

- **Implementado y probado** (a nivel de caso de uso y HTTP): US-001…US-006, US-008…US-012, US-014…US-021 y US-023…US-025. Cada FR/BR/NFR con prueba se cita por ID en el nombre o comentario de la prueba; solo **FR-064, NFR-001, NFR-006 y NFR-008** no tienen referencia en el código (bloqueados u ocupan infraestructura de medición).
- **`key-management`**: implementado el MVP salvo **US-014**; la copia central de `audit-and-security` está suscrita a su outbox. El descubrimiento OpenID incluye los campos de `authorization` cuando está habilitado y el SSF los de `audit-and-security`.
- **Parcial / bloqueado por preguntas abiertas:**
  - US-007: FR-045/FR-047 (OQ-003) y FR-049 (OQ-004) con política configurable (los conjuntos de cifrado salen del catálogo de `key-management`).
  - US-013 / FR-064 (OQ-007): no se expone la rotación del secreto por el cliente; el comportamiento de dominio existe y lo usa el administrador (US-019).
  - US-022 / NFR-001, NFR-006, NFR-008 (OQ-013, OQ-019): sin pruebas de carga ni suite de conformidad.
- **Provisionales** (ver tabla D-xx del documento de feature): formas JSON de administración (D-53), `Authorization` malformado en `POST /register` → 401 (D-51), `Retry-After` (D-9), expiración exacta de las 24 h (D-10), sin auditoría de operaciones rechazadas (D-13), etc. Cada una está aislada en un único lugar para cambiarla sin tocar el modelo.

## No verificado (importante)

- **PostgreSQL:** las pruebas de `storage_contract` (memoria vs. PostgreSQL) y las exclusivas de PostgreSQL se ejecutaron contra un `postgres:17` efímero. Sin `TEST_DATABASE_URL` las de PostgreSQL se **omiten con éxito aparente** (el aviso `OMITIDA:` solo sale con `-- --nocapture`).
- Conexión a Postgres **sin TLS** (`sqlx` sin backend TLS, igual que antes con `NoTls`): decisión abierta.
- Handshake TLS **saliente** de `HttpJwksFetcher` contra un `https` real (las pruebas usan HTTP local con los relajamientos de prueba).
- Carga, concurrencia del servidor bajo estrés y objetivos de rendimiento/disponibilidad (NFR-001/NFR-008).

## Seguridad: notas

- Secretos y tokens (`client_secret`, initial/registration access tokens) solo se guardan como hash SHA-256 (valores de 256 bits generados por el sistema), nunca en auditoría ni logs; los tipos en claro son opacos y su `Debug` está redactado.
- `jwks_uri` del cliente se consulta solo tras autenticar el token y comprobar el límite, con defensa SSRF (solo `https`, sin redirecciones ni proxy, rechazo de IP privadas/loopback/link-local con un resolver propio, límites de tamaño y tiempo).
- La IP del límite sale del socket; `X-Forwarded-For` se ignora (D-21), salvo la de un proxy de `IDP_TRUSTED_PROXIES`, que resuelve una sola capa para toda la aplicación.

## API para `identity-web`

Todas las pantallas son de la interfaz separada (ADR-006); el único HTML de este servicio es la página de error de `authorization`. La interfaz usa estas rutas con la sesión del navegador. Las que cambian algo exigen el `Origin` de `IDP_ISSUER` y `X-CSRF-Token`.

| Ruta | Uso |
| --- | --- |
| `/authn/*` | Pasos de acceso, recuperación y cierre de sesión. El token CSRF sale de `GET /authn/csrf` |
| `GET`, `POST /consent/interactions/{id}` | Leer y decidir el consentimiento. El token CSRF viene en la lectura |
| `GET /accounts/me` | Cuenta propia, aplicaciones con acceso y token CSRF |
| `GET /accounts/me/sensitive` | Si ya se puede iniciar una operación sensible; si no, 401 `insufficient_user_authentication` |
| `PUT /accounts/me/profile`, `PUT /accounts/me/password` | Guardar el perfil o la contraseña |
| `POST /accounts/me/email`, `…/confirm`, `…/resend` | Cambio de correo |
| `POST /accounts/me/deletion`, `POST /accounts/cancel-deletion` | Borrar la cuenta y cancelar el borrado con el código del enlace |
| `DELETE /accounts/me/applications/{client_id}` | Retirar el acceso de una aplicación |
| `GET /` | Lleva a `/account`: la cuenta si hay sesión; si no, el inicio de sesión |
| `GET /accounts/sign-in?target=/account/email[&recent=true]` | Navegación que inicia sesión y vuelve a una pantalla de cuenta |
| `GET /accounts/terms` | Términos y política de datos vigentes |
