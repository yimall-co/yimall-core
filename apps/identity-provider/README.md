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
    infrastructure/               # memory/, postgres/, crypto/, jwks_http/, admin_auth/, config/
    interface/http/               # axum: /register, /register/{id}, /admin/...; un único mapeo de errores
migrations/                       # SQL versionado (PostgreSQL)
tests/                            # aceptación (US-xxx), HTTP, contrato de almacenamiento
```

Reglas de dependencia (verificadas con `rg`, 0 hallazgos): `domain` no importa `application`/`infrastructure`/`interface` ni axum/ureq/tokio/postgres; `application` no importa `infrastructure`/`interface`. No hay setters públicos en el dominio.

Excepción documentada (D-1): el registro con token abre **una** transacción (`UnitOfWork`) que cubre cliente + initial access token + auditoría + intento de registro, porque el SPEC exige atomicidad (sección 13). Cada agregado sigue protegiendo sus propias invariantes.

## Alineación pendiente con ADR-002 y ADR-003 (bloqueante antes del 2.º contexto)

La implementación actual (`v0.3.1`) de `client_registry` —basada en el cliente síncrono `postgres` + `r2d2` con `spawn_blocking` y migraciones SQL en `migrations/` sobre el esquema por defecto— es anterior a la aceptación de [ADR-002](../../docs/adr/ADR-002-use-shared-postgresql-with-schema-isolation-and-cqrs-evolution.md) y [ADR-003](../../docs/adr/ADR-003-use-seaorm-in-rust-backend-services.md). Antes de integrar el segundo *Bounded Context* del servicio, `client_registry` debe completar tres ajustes obligatorios:

1. Migrar su persistencia PostgreSQL y migraciones desde `postgres` + `r2d2` (`spawn_blocking`) hacia **`SeaORM` (`sea-orm` + `sea-orm-migration`) asíncrono**, confinado estrictamente a `infrastructure` ([ADR-003](../../docs/adr/ADR-003-use-seaorm-in-rust-backend-services.md)).
2. Aislar sus tablas y control de migraciones fuera de `public`, bajo el esquema dedicado **`idp_client_registry`** con rol SQL y `search_path` propios ([ADR-002](../../docs/adr/ADR-002-use-shared-postgresql-with-schema-isolation-and-cqrs-evolution.md)).
3. Ejecutar las consultas y verificaciones sin mutación por puertos de lectura sin bloqueo `SELECT ... FOR UPDATE` ([ADR-002](../../docs/adr/ADR-002-use-shared-postgresql-with-schema-isolation-and-cqrs-evolution.md)).

## Ejecutar

Variables de entorno (los valores secretos nunca se imprimen):

En desarrollo se pueden definir en `.env.local` (ver `.env.example`; está en `.gitignore`). El binario y las pruebas de Postgres lo cargan con `dotenvy`; las variables ya presentes en el entorno tienen prioridad y un archivo ausente se ignora.

| Variable | Obligatoria | Descripción |
|---|---|---|
| `IDP_TLS_CERT_PATH`, `IDP_TLS_KEY_PATH` | sí | Certificado y clave PEM. Sin ellas el binario no arranca: solo se sirve con TLS (NFR-004). |
| `IDP_REGISTRATION_ENDPOINT` | sí | URL pública `https` de `/register` (base de `registration_client_uri`). |
| `IDP_BIND_ADDR` | no | Por defecto `0.0.0.0:8443`. |
| `IDP_ADMIN_TOKEN` | no | Token estático **provisional** para `/admin/*` (hasta que exista `identity-and-accounts`). Sin él, la administración deniega todo. |
| `IDP_MAX_BODY_BYTES` | no | Límite de cuerpo; 64 KiB por defecto. |
| `IDP_DATABASE_URL` | no | `postgres://…`. Si falta, se usa almacenamiento **en memoria** (volátil, solo desarrollo) con aviso en stderr. Con ella se ejecutan las migraciones al arrancar. |

```bash
cargo run
cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test
TEST_DATABASE_URL=postgres://… cargo test --test storage_contract   # contra Postgres real (ver "No verificado")
```

## Estado frente al SPEC

- **Implementado y probado** (a nivel de caso de uso y HTTP): US-001…US-006, US-008…US-012, US-014…US-021. Cada FR/BR/NFR con prueba se cita por ID en el nombre o comentario de la prueba; solo **FR-064, NFR-001, NFR-006 y NFR-008** no tienen referencia en el código (bloqueados u ocupan infraestructura de medición).
- **Parcial / bloqueado por preguntas abiertas:**
  - US-007: FR-045/FR-047 (OQ-003) y FR-049 (OQ-004) con política configurable (conjuntos de cifrado vacíos por defecto → todo cifrado se rechaza); FR-093 (OQ-030) rechaza `http` por defecto.
  - US-013 / FR-064 (OQ-007): no se expone la rotación del secreto por el cliente; el comportamiento de dominio existe y lo usa el administrador (US-019).
  - US-022 / NFR-001, NFR-006, NFR-008 (OQ-013, OQ-019): sin pruebas de carga ni suite de conformidad.
- **Provisionales** (ver tabla D-xx del documento de feature): códigos HTTP de administración (D-11), formas JSON de administración (D-53), `Authorization` malformado en `POST /register` → 401 (D-51), `Retry-After` (D-9), expiración exacta de las 24 h (D-10), sin auditoría de operaciones rechazadas (D-13), etc. Cada una está aislada en un único lugar para cambiarla sin tocar el modelo.

## No verificado (importante)

- **PostgreSQL:** en el entorno de desarrollo no hubo servidor Postgres ni Docker. El adaptador `infrastructure/postgres` y las migraciones **compilan y pasan clippy, pero nunca se ejecutaron contra una base real**. Las 29 pruebas de Postgres se **omiten con éxito aparente** si `TEST_DATABASE_URL` no está definida (el aviso `OMITIDA:` solo sale con `-- --nocapture`). Primera tarea pendiente: ejecutar `storage_contract` contra una base de pruebas.
- Conexión a Postgres **sin TLS** (`NoTls`): decisión abierta.
- Handshake TLS **saliente** de `HttpJwksFetcher` contra un `https` real (las pruebas usan HTTP local con los relajamientos de prueba).
- Carga, concurrencia del servidor bajo estrés y objetivos de rendimiento/disponibilidad (NFR-001/NFR-008).

## Seguridad: notas

- Secretos y tokens (`client_secret`, initial/registration access tokens) solo se guardan como hash SHA-256 (valores de 256 bits generados por el sistema), nunca en auditoría ni logs; los tipos en claro son opacos y su `Debug` está redactado.
- `jwks_uri` del cliente se consulta solo tras autenticar el token y comprobar el límite, con defensa SSRF (solo `https`, sin redirecciones ni proxy, rechazo de IP privadas/loopback/link-local con un resolver propio, límites de tamaño y tiempo).
- La IP del límite sale del socket; `X-Forwarded-For` se ignora (D-21). Detrás de un proxy inverso hay que revisarlo al desplegar.
