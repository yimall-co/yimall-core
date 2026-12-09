# identity-provider

Servidor de autorización / OpenID Provider de Yimall (Rust + Cargo). Este crate implementa por ahora el bounded context **`client-registry`** (registro dinámico de clientes OAuth 2.0 / OIDC: RFC 7591, RFC 7592 y OIDC Dynamic Client Registration 1.0).

Fuente de verdad: `docs/brain/identity-provider/client-registry/SPEC.md` (v0.3.1) y sus historias `US-001…US-022`. El plan, las decisiones técnicas (D-1…D-59) y la evidencia de cada tarea están en `odd/tasks/identity-provider-client-registry.md`.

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
tests/                            # aceptación (US-xxx), HTTP, contrato de almacenamiento
```

Reglas de dependencia (verificadas con `rg`, 0 hallazgos): `domain` no importa `application`/`infrastructure`/`interface` ni axum/ureq/tokio/sea_orm; `application` no importa `infrastructure`/`interface`; `sea_orm` solo aparece en `infrastructure` ([ADR-003](../../docs/adr/ADR-003-use-seaorm-in-rust-backend-services.md)). No hay setters públicos en el dominio.

Excepción documentada (D-1): el registro con token abre **una** transacción (`UnitOfWork`) que cubre cliente + initial access token + auditoría + intento de registro, porque el SPEC exige atomicidad (sección 13). Cada agregado sigue protegiendo sus propias invariantes.

## Persistencia PostgreSQL (ADR-002, ADR-003)

`infrastructure/postgres/` usa **SeaORM asíncrono** (`sea-orm` + `sea-orm-migration`, runtime `tokio`), confinado a `infrastructure`: las entidades (`entity/`) se traducen a agregados y DTOs en `codec.rs`; el dominio y la aplicación no conocen SeaORM.

- **Esquema aislado `idp_client_registry`** (`<app>_<contexto>`): contiene las tablas (`clients`, `initial_access_tokens`, `audit_events`, `registration_attempts`), sus índices, el trigger de auditoría **y la tabla de migraciones `seaql_migrations`**. No se crea nada en `public`.
- **`search_path` fijo**: cada conexión del pool ejecuta `SET search_path = "idp_client_registry"`. Las migraciones usan nombres sin calificar y se apoyan en esa ruta; la primera migración se niega a ejecutarse si el esquema activo es `public`.
- **Migraciones** (`infrastructure/postgres/migration/`): `m20261209_000001` (clientes e initial access tokens), `…_000002` (auditoría append-only con triggers), `…_000003` (intentos de registro por IP). Se aplican al arrancar, dentro de **una transacción con candado consultivo** (dos instancias arrancando a la vez no se pisan; un fallo no deja migraciones a medias). Si el esquema no existe, se crea antes de instalar `seaql_migrations` (que vive en él) y la primera migración repite `CREATE SCHEMA IF NOT EXISTS` de forma idempotente. **El rol SQL y sus privilegios no los crea ninguna migración: son responsabilidad de operación.**
- **Lecturas sin bloqueo**: `ClientQueries` (listados, detalle, auditoría) ejecuta sentencias sueltas, sin transacción ni `FOR UPDATE`. Los repositorios de escritura (dentro de `UnitOfWork`) bloquean la fila con `SELECT … FOR UPDATE` solo cuando el caso de uso va a mutar.
- **Errores**: un fallo de la base se convierte en `DomainError::Unavailable` con solo el SQLSTATE; nunca el SQL ni los valores (NFR-003).

### Aprovisionamiento del rol dedicado (operación)

Ejemplo de DDL a ejecutar **una vez, como administrador de la base** (no forma parte de las migraciones; ajusta nombres y gestiona la contraseña fuera del repositorio). El rol es dueño del esquema porque el mismo servicio aplica sus migraciones al arrancar; con el esquema ya creado no necesita `CREATE` sobre la base.

```sql
-- Rol de login del contexto, sin privilegios globales.
CREATE ROLE idp_client_registry_app LOGIN PASSWORD '<definir-fuera-del-repositorio>'
    NOSUPERUSER NOCREATEDB NOCREATEROLE NOREPLICATION;

-- Esquema propio, con el rol como dueño (puede crear/alterar sus tablas, índices,
-- funciones y triggers y la tabla seaql_migrations, y nada fuera del esquema).
CREATE SCHEMA IF NOT EXISTS idp_client_registry AUTHORIZATION idp_client_registry_app;

-- Solo puede conectarse a la base del servicio y no usa `public`.
REVOKE ALL ON DATABASE <base> FROM PUBLIC;
GRANT CONNECT ON DATABASE <base> TO idp_client_registry_app;
REVOKE ALL ON SCHEMA public FROM idp_client_registry_app;

-- Defensa adicional: también por rol/base (la aplicación ya fija el search_path por conexión).
ALTER ROLE idp_client_registry_app IN DATABASE <base> SET search_path = idp_client_registry;
```

`IDP_DATABASE_URL` debe usar ese rol: `postgres://idp_client_registry_app:<clave>@<host>:5432/<base>`. Si prefieres separar quién migra de quién opera, usa un rol propietario para las migraciones y otro con solo `USAGE` en el esquema y `SELECT, INSERT, UPDATE, DELETE` sobre las tablas (más `USAGE` sobre sus secuencias) para el tiempo de ejecución; el servicio hoy aplica las migraciones con el rol de `IDP_DATABASE_URL`.

## Ejecutar

Variables de entorno (los valores secretos nunca se imprimen). `TEST_DATABASE_URL` apunta a una base de **pruebas**: cada prueba crea y borra su propio esquema temporal (`idp_test_<hex>`), así que el usuario necesita permiso para crear y borrar esquemas.

En desarrollo se pueden definir en `.env.local` (ver `.env.example`; está en `.gitignore`). El binario y las pruebas de Postgres lo cargan con `dotenvy`; las variables ya presentes en el entorno tienen prioridad y un archivo ausente se ignora.

| Variable | Obligatoria | Descripción |
|---|---|---|
| `IDP_TLS_CERT_PATH`, `IDP_TLS_KEY_PATH` | sí | Certificado y clave PEM. Sin ellas el binario no arranca: solo se sirve con TLS (NFR-004). |
| `IDP_REGISTRATION_ENDPOINT` | sí | URL pública `https` de `/register` (base de `registration_client_uri`). |
| `IDP_BIND_ADDR` | no | Por defecto `0.0.0.0:8443`. |
| `IDP_ADMIN_TOKEN` | no | Token estático **provisional** para `/admin/*` (hasta que exista `identity-and-accounts`). Sin él, la administración deniega todo. |
| `IDP_MAX_BODY_BYTES` | no | Límite de cuerpo; 64 KiB por defecto. |
| `IDP_DATABASE_URL` | no | `postgres://…` (rol dedicado, ver arriba). Si falta, se usa almacenamiento **en memoria** (volátil, solo desarrollo) con aviso en stderr. Con ella se abre el pool con `search_path = idp_client_registry` y se ejecutan las migraciones al arrancar. |

```bash
cargo run
cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test
TEST_DATABASE_URL=postgres://… cargo test   # incluye storage_contract contra Postgres real
```

## Estado frente al SPEC

- **Implementado y probado** (a nivel de caso de uso y HTTP): US-001…US-006, US-008…US-012, US-014…US-021. Cada FR/BR/NFR con prueba se cita por ID en el nombre o comentario de la prueba; solo **FR-064, NFR-001, NFR-006 y NFR-008** no tienen referencia en el código (bloqueados u ocupan infraestructura de medición).
- **Parcial / bloqueado por preguntas abiertas:**
  - US-007: FR-045/FR-047 (OQ-003) y FR-049 (OQ-004) con política configurable (conjuntos de cifrado vacíos por defecto → todo cifrado se rechaza); FR-093 (OQ-030) rechaza `http` por defecto.
  - US-013 / FR-064 (OQ-007): no se expone la rotación del secreto por el cliente; el comportamiento de dominio existe y lo usa el administrador (US-019).
  - US-022 / NFR-001, NFR-006, NFR-008 (OQ-013, OQ-019): sin pruebas de carga ni suite de conformidad.
- **Provisionales** (ver tabla D-xx del documento de feature): códigos HTTP de administración (D-11), formas JSON de administración (D-53), `Authorization` malformado en `POST /register` → 401 (D-51), `Retry-After` (D-9), expiración exacta de las 24 h (D-10), sin auditoría de operaciones rechazadas (D-13), etc. Cada una está aislada en un único lugar para cambiarla sin tocar el modelo.

## No verificado (importante)

- **PostgreSQL:** las pruebas de `storage_contract` (memoria vs. PostgreSQL) y las exclusivas de PostgreSQL se ejecutaron contra un `postgres:17` efímero. Sin `TEST_DATABASE_URL` las de PostgreSQL se **omiten con éxito aparente** (el aviso `OMITIDA:` solo sale con `-- --nocapture`).
- Conexión a Postgres **sin TLS** (`sqlx` sin backend TLS, igual que antes con `NoTls`): decisión abierta.
- Handshake TLS **saliente** de `HttpJwksFetcher` contra un `https` real (las pruebas usan HTTP local con los relajamientos de prueba).
- Carga, concurrencia del servidor bajo estrés y objetivos de rendimiento/disponibilidad (NFR-001/NFR-008).

## Seguridad: notas

- Secretos y tokens (`client_secret`, initial/registration access tokens) solo se guardan como hash SHA-256 (valores de 256 bits generados por el sistema), nunca en auditoría ni logs; los tipos en claro son opacos y su `Debug` está redactado.
- `jwks_uri` del cliente se consulta solo tras autenticar el token y comprobar el límite, con defensa SSRF (solo `https`, sin redirecciones ni proxy, rechazo de IP privadas/loopback/link-local con un resolver propio, límites de tamaño y tiempo).
- La IP del límite sale del socket; `X-Forwarded-For` se ignora (D-21). Detrás de un proxy inverso hay que revisarlo al desplegar.
