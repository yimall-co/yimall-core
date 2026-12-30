# Feature: identity-provider / client-registry (implementación en Rust)

| Campo | Valor |
|---|---|
| Ubicación del código | `apps/identity-provider` |
| Fuente de verdad | `docs/brain/identity-provider/client-registry/SPEC.md` (esta feature implementó la v0.3.1; el paso a la v0.10.x está en `identity-provider-client-registry-spec-gap.md`) y `user-stories/US-001…US-022` |
| Stack | Rust (edition 2024) + Cargo (README del Identity Provider) |
| Espejo Engram | `odd/identity-provider-client-registry/tasks` — **PENDIENTE** (no hay herramienta de memoria disponible en esta sesión) |
| Regla del proyecto | **No se hacen commits**: todo cambio lo revisa y aprueba una persona antes. Esto reemplaza la regla ODD de "un commit por tarea". |
| Estrategia de entrega | `ask-on-risk` (sin commits; la persona decide slices al revisar) |

## Objetivo

Implementar en código el bounded context `client-registry` del Identity Provider (registro dinámico de clientes OAuth 2.0 / OIDC: RFC 7591, RFC 7592, OIDC Dynamic Client Registration 1.0), siguiendo DDD hexagonal: dominio → casos de uso → puertos → adaptadores.

## Alcance autorizado

- Todo el código vive en `apps/identity-provider/`. Nada fuera de esa carpeta salvo este documento (`odd/tasks/`).
- Historias en alcance: US-001 a US-006, US-008 a US-012, US-014 a US-021.
- Historias **parcialmente** en alcance (partes bloqueadas por preguntas abiertas, ver "Decisiones y supuestos"): US-007 (OQ-003, OQ-004, OQ-030), US-013 (OQ-007), US-022 (OQ-013, OQ-019).
- Fuera de alcance: PROP-001…PROP-005, consola web, otros bounded contexts (se modelan solo como puertos/ACL).

## Modelo de dominio (resumen)

**Lenguaje ubicuo** (nombres en inglés, tomados del glosario del SPEC): `Client`, `ClientId`, `ClientSecret`, `TrustLevel {FirstParty(propio), ThirdParty(tercero)}`, `ClientStatus {Active, Suspended, Revoked}`, `RegistrationOrigin {Open, Token}`, `InitialAccessToken`, `RegistrationAccessToken`, `ScopeCatalog`, `AuditEvent`.

**Agregados**

| Agregado | Raíz | Invariantes que protege |
|---|---|---|
| `Client` | `Client` | Metadatos válidos (FR-012…FR-052) en creación y en actualización; transiciones de estado (BR-009); nivel de confianza solo cambia por admin (BR-001); `client_credentials` solo para confidenciales y con origen `Token` (BR-002/003, FR-040); secreto solo existe para `client_secret_basic`/`client_secret_post` (FR-003/004/062/063); un único registration access token vigente que rota en cada actualización (BR-008); revocado es terminal; suspendido bloquea la gestión RFC 7592 (BR-011); scopes recortados al nivel de confianza (BR-006/021, FR-082). |
| `InitialAccessToken` | `InitialAccessToken` | Un solo uso, aunque el intento falle (BR-004); expira a las 24 h; revocable solo si no está usado (FR-090). |
| `AuditEvent` | `AuditEvent` (inmutable, append-only) | Tipo, instante, actor y sujeto afectado (FR-089); nunca contiene secretos (NFR-003). |

**Value objects**: `ClientId` (alfanumérico 30–36), `ClientSecretHash`, `TokenHash`, `RedirectUri(s)` (reglas por `ApplicationType`), `GrantType`, `ResponseType`, `TokenEndpointAuthMethod`, `SigningAlg {RS256, ES256}` (+ `none` solo donde el SPEC lo permite), `ApplicationType`, `SubjectType {Public}`, `Scope`/`ScopeSet`, `AbsoluteUrl`, `Jwks`/`JwksSource {Inline, Uri}`, `Timestamp`, `ClientMetadata` (compuesto e inmutable).

**Eventos de dominio** (los registra el agregado, la aplicación los extrae y los publica tras el commit): `ClientRegistered`, `ClientMetadataUpdated`, `ClientSecretRotated`, `ClientSuspended`, `ClientReactivated`, `ClientRevoked`(admin o auto-eliminación), `ClientPromoted`, `ClientDemoted`, `InitialAccessTokenIssued`, `InitialAccessTokenUsed`, `InitialAccessTokenRevoked`.

**Errores de dominio** (categorías): `InvalidArgument{kind: InvalidClientMetadata | InvalidRedirectUri | InvalidSoftwareStatement}`, `NotFound`, `Conflict`, `Forbidden`, `Unauthenticated` (token inválido), `RateLimited{retry_after}`, `Unavailable` (fallo de almacenamiento). Un único adaptador del borde los traduce a HTTP.

**Puertos**

- Dominio (escritura): `ClientRepository`, `InitialAccessTokenRepository`.
- Aplicación: `UnitOfWork`/`Transaction` (alcance transaccional; ver decisión D-1), `AuditLog` (append-only), `RegistrationAttemptLog` (límite por IP), `Clock`, `SecretGenerator` (client_id, secretos, tokens), `SecretHasher`, `JwksFetcher` (FR-092), `AdminAuthenticator` (ACL hacia `identity-and-accounts`), `EventPublisher`, puertos de lectura que devuelven DTOs (`ClientQueries`: lista, detalle, auditoría).
- Configuración inyectada: `ScopeCatalog` (BR-017/021), `AlgorithmPolicy` (OQ-003/004/030), límites de IP/ventana.

## Estructura de módulos (crate único `identity_provider`)

```
apps/identity-provider/
  Cargo.toml  .gitignore  README.md
  src/
    main.rs                       # composition root (config, wiring, servidor TLS)
    lib.rs
    shared_kernel/                # errores de dominio, Timestamp, puertos genéricos mínimos
    client_registry/
      domain/{client,initial_access_token,audit}/   # raíz, VOs, eventos, errores, puerto de escritura
      application/                # comandos/queries, handlers, DTOs, puertos de aplicación
      infrastructure/             # memory (repos+UoW+audit), crypto (sha256/rand), jwks_http, config
      interface/http/             # axum: registro, RFC 7592, admin; mapeo de errores único
  tests/                          # pruebas de aceptación (flujos de las historias) con adaptadores en memoria
```

Regla de dependencias (se verifica con `rg` al cierre, ver skill `ddd-modeling/references/structure.md`): `domain` no importa `application`/`infrastructure`/`interface` ni axum/ureq; `application` no importa `infrastructure`/`interface`.

## Decisiones y supuestos (preguntas abiertas del SPEC que NO se resuelven en silencio)

| ID | Decisión técnica provisional | Cambiar en |
|---|---|---|
| D-1 | **Alcance transaccional del registro.** El SPEC exige atomicidad entre crear el cliente y consumir el initial access token (sección 13: fallo de almacenamiento no consume el token; concurrencia: solo un registro por token). Por eso un puerto `UnitOfWork` abre una transacción que cubre ambos agregados + auditoría + intento de registro; cada agregado sigue protegiendo sus propias invariantes. Es una excepción documentada a "un agregado por transacción". | `application/ports` |
| D-2 | **Persistencia**: el `CLAUDE.md` raíz fija Postgres como base de datos general (añadido durante esta sesión). Se implementan puertos + adaptador **en memoria** (hash-map tras `Mutex`, transacción por overlay) para pruebas y desarrollo, y un adaptador **PostgreSQL** (cliente síncrono `postgres` + migraciones SQL) en la tarea T6. En este entorno **no hay servidor Postgres ni daemon Docker**: las pruebas del adaptador Postgres se condicionan a `DATABASE_URL` y aquí solo se podrá verificar que compila. | `infrastructure/{memory,postgres}` |
| D-3 | OQ-003 (cifrado): `AlgorithmPolicy` con conjuntos admitidos **vacíos por defecto** (configurables). Con el conjunto vacío, cualquier `*_encrypted_response_alg`/`request_object_encryption_alg` se rechaza (FR-045). FR-047: si `alg` está admitido y falta `enc`, se asigna `A128CBC-HS256` (si `enc` no está admitido, se rechaza). | `infrastructure/config` |
| D-4 | OQ-004 (parcial): `userinfo_signed_response_alg` y `request_object_signing_alg` admiten `none`, `RS256`, `ES256`. | `domain/client/metadata` |
| D-5 | OQ-030 (`http` en `post_logout_redirect_uris` de confidenciales): política `allow_http_post_logout_for_confidential = false` por defecto (se rechaza). FR-093 sigue bloqueado. **Superada (2026-12-30):** FR-093 se cumple y la política desaparece. | `AlgorithmPolicy`/config |
| D-6 | OQ-007 (rotación del secreto por el cliente): el comportamiento de dominio (`Client::rotate_secret`) es el mismo que usa el administrador; **no se expone disparador RFC 7592** hasta resolver OQ-007. US-013 queda sin cablear al borde. | — |
| D-7 | OQ-021: si se recortan todos los scopes pedidos, la respuesta **omite** `scope`. | `application/dto` |
| D-8 | OQ-023: no se exige dominio invertido en esquemas privados; se acepta cualquier esquema distinto de `http`/`https` en clientes `native`. | `domain/client/redirect_uri` |
| D-9 | OQ-024: `Retry-After` = segundos hasta que el registro más antiguo de la ventana deje de contar (mínimo 1). | `application/register` |
| D-10 | OQ-025: el initial access token **ya no es válido** en `expires_at` (instante exacto de las 24 h): válido si `now < expires_at`. | `domain/initial_access_token` |
| D-11 | OQ-026 (códigos de la API de administración): sin autenticar → 401; `client_id`/token inexistente → 404; transición inválida, cliente revocado o rotación sin secreto → 409. **Superada (2026-12-30)** por BR-022. | `interface/http/errors` |
| D-12 | OQ-027: promover un cliente ya propio, degradar uno ya tercero, y rotar el secreto de un cliente suspendido/revocado o sin secreto → `Conflict` (rechazo sin cambios). | `domain/client` |
| D-13 | OQ-028: las operaciones rechazadas **no** generan evento de auditoría (solo FR-087/FR-088). El token usado en un intento que falla validación sí genera `InitialAccessTokenUsed` (FR-011). | `application` |
| D-14 | OQ-032: revocar un initial access token ya usado, expirado o ya revocado → `Conflict`. | `domain/initial_access_token` |
| D-15 | OQ-033: un `429` (límite) se decide **antes** de mirar el token, así que no lo consume; un `software_statement` (FR-014) se trata como fallo de validación de metadatos, por lo que **sí** consume un token válido. | `application/register` |
| D-16 | OQ-011/OQ-013: sin límites por número de elementos; se aplica un límite de tamaño de cuerpo configurable (64 KiB por defecto) como defensa básica. NFR-001/NFR-008 sin verificar. | `interface/http` |
| D-17 | OQ-034: la consulta de auditoría devuelve todo, ordenado por instante, sin filtros ni paginación. | `application/queries` |
| D-18 | OQ-029 (¿suspender quita acceso a `authorization`?): el contrato de consulta devuelve el `status` vigente y deja la decisión a `authorization`. | — |
| D-19 | FR-070 / OQ-006: la autenticación del administrador es el puerto ACL `AdminAuthenticator`. Adaptador provisional: token estático configurado por variable de entorno (se compara su hash en tiempo constante); sin configurar, **deniega todo**. Se reemplaza cuando exista `identity-and-accounts`. | `infrastructure` |
| D-20 | FR-092 (SSRF): el adaptador `JwksFetcher` solo admite `https`, sin redirecciones, con timeouts, límite de tamaño y rechazo de direcciones privadas/loopback/link-local (configurable solo para pruebas). El SPEC no lo pide; es una defensa necesaria al consultar URLs del cliente. | `infrastructure/jwks_http` |
| D-21 | IP del cliente para el límite: dirección del socket (sin confiar en `X-Forwarded-For`). | `interface/http` |
| D-22 | NFR-004 (TLS): el binario solo escucha con TLS (rustls con proveedor `ring`; el entorno no tiene `cmake`); sin certificado configurado no arranca. | `main.rs` |

## Tareas

Cada tarea cierra con `cargo test` verde, `cargo clippy -- -D warnings` limpio y `cargo fmt --check` (según `.editorconfig`: indentación con tabs, ancho 4). Ruta por tarea: **delegated direct** (escritor único; disparador: ≥2 archivos no triviales).

- [x] **T1 — Andamiaje + shared kernel + value objects.** `Cargo.toml`, módulos, errores de dominio, `Timestamp`, VOs de metadatos (`ClientId`, enums, `RedirectUri`, `Scope`/`ScopeSet`, `AbsoluteUrl`, `Jwks`). Cubre la base de FR-015…FR-036, FR-041…FR-044, FR-052.
- [x] **T2 — Agregado `Client`.** Creación con validación completa de metadatos (FR-012…FR-052 salvo FR-092), recorte de scopes, secretos y tokens como hash, ciclo de vida (suspender/reactivar/revocar, promover/degradar, rotar secreto, reemplazo de metadatos con rotación del registration access token), eventos. US-002…US-007 (partes sin bloqueo), US-010, US-012, US-014, US-017, US-018, US-019 (dominio).
- [x] **T3 — `InitialAccessToken`, `AuditEvent` y puertos + adaptadores en memoria.** Emisión/uso/revocación, expiración, auditoría inmutable, `UnitOfWork` en memoria, límite por IP. US-008, US-009, US-015, US-021.
- [x] **T4a — Aplicación: parseo, registro y RFC 7592.** Parser JSON→`ClientMetadataDraft` (FR-012/013/014, BR-020), DTO de respuesta, casos `RegisterClient` (abierto y con token, límite por IP, FR-092 vía `JwksFetcher`), `GetClientConfiguration`, `UpdateClientConfiguration`, `DeleteClientRegistration`, publicación de eventos tras el commit y pruebas de aceptación en `tests/` (US-001…US-006, US-008…US-012, US-014).
- [x] **T4b — Aplicación: administración, consulta interna y auditoría.** Emitir/revocar initial access token, suspender/reactivar/revocar, promover/degradar, rotar secreto (admin), consultas (lista, detalle, auditoría), `LookupClient`/`VerifyClientSecret`, autenticación vía `AdminAuthenticator` y pruebas de aceptación (US-015…US-021).
- [x] ~~**T4 — Aplicación.** Casos de uso: registrar (abierto y con token), leer/actualizar/eliminar (RFC 7592), emitir/revocar token, consultas de administración, estado/nivel/rotación admin, consulta interna (`lookup`, `verify_secret`), publicación de eventos tras el commit, `JwksFetcher` como puerto. Pruebas de aceptación en `tests/` que reproducen los escenarios Gherkin de las historias. US-001, US-008…US-012, US-014…US-021.~~ (dividida en T4a/T4b)
- [x] **T5 — Interfaz HTTP y composition root.** axum (`POST /register`, `GET|PUT|DELETE /register/{client_id}`, rutas `/admin/...`), mapeo único de errores, `JwksFetcher` HTTP, configuración, TLS, `main.rs`. Pruebas de integración sobre el router.
- [x] **T6 — Adaptador PostgreSQL.** Esquema SQL (migraciones), `UnitOfWork`/repositorios/auditoría/intentos sobre `postgres` síncrono con transacciones reales (`SELECT … FOR UPDATE` para el consumo del token), pruebas de integración condicionadas a `DATABASE_URL`, selección del adaptador en `main.rs` por configuración.
- [x] **T7 — Cierre.** README de la app, drift checks DDD, matriz de trazabilidad FR→código/prueba, lista final de preguntas abiertas.

## Criterios de aceptación globales

- Todo FR/BR/NFR no bloqueado tiene al menos una prueba que lo referencia por ID (`// FR-0xx` en el nombre o comentario de la prueba).
- Ningún secreto/token en claro en almacenamiento, auditoría ni logs (NFR-002/003/009): prueba que lo verifica.
- Drift checks DDD sin hallazgos (o documentados).

## Progreso y evidencia

_(se actualiza tarea por tarea con comandos y resultados observados)_

- **T1 (hecha, ruta delegada: escritor único):** RED observado = `cargo test` no compila (18 errores E0432) antes de implementar; GREEN = `cargo test`: 104 passed, 0 failed (re-ejecutado por el padre como spot check); `cargo fmt --check` y `cargo clippy --all-targets -- -D warnings` limpios; `rg` de dependencias prohibidas en dominio: 0 resultados. Sin commits.
  - Decisiones nuevas: D-23 `RedirectUris` elimina duplicados exactos; D-24 `"scope": ""` se trata como ausente (aplica scopes por defecto) — pendiente de confirmar; D-25 denylist de esquemas peligrosos (`javascript`, `data`, `file`, `vbscript`, `about`, `blob`) en redirect URIs `native` (defensa extra, OQ-023 sigue abierta).

- **T2 (hecha, escritor único):** RED por bloques (A: 52 errores de compilación, B: 145, C: 109) y GREEN final `cargo test`: 252 passed (spot check del padre re-ejecutado); fmt/clippy/`rg` de capas limpios. Sin commits.
  - Decisiones nuevas: D-26 `grant_types: []` se rechaza (provisional); D-27 `replace_metadata` rechaza `new_secret_hash` sobrante; D-28 el denylist de esquemas también aplica a `post_logout_redirect_uris`; D-29 FR-059/FR-060 (client_id/client_secret en el PUT) se resuelven en aplicación (T4); D-30 sin `from_primitives` (el adaptador en memoria clona `Client`; llamar `pull_events` antes de guardar).

- **T3 (hecha, escritor único):** RED por bloques (23/83/96/23/15 errores de compilación) y GREEN final `cargo test`: 358 passed (spot check del padre re-ejecutado); fmt/clippy/`rg` de capas limpios; tests concurrentes repetidos 10 veces. Sin commits.
  - Decisiones nuevas: D-31 puertos de lectura y `RegistrationAttemptLog` devuelven `Result`; D-32 `retry_after` generalizado al `(n-max)`-ésimo más antiguo; D-33 `InitialAccessTokenRepository::insert` da `Conflict` si el hash ya existe; D-34 `AdminAuthenticator` devuelve `Result<(), DomainError>` (sin identidad); D-35 `fail_next_commit()` es `pub` (lo usan las pruebas de aceptación); D-36 T6 necesitará constructores `restore(...)` para `Client` e `InitialAccessToken`; D-37 el patrón de registro es: pre-comprobación de lectura → (sin lock) fetch de `jwks_uri` → transacción final autoritativa que vuelve a verificar token, límite y unicidad.

- **T4a (hecha, escritor único):** RED = `cargo test --no-run` con 11 errores de compilación; GREEN (spot check del padre): fmt rc=0, clippy limpio, `cargo test` → 374 unitarias + 154 de aceptación (42+51+19+32+10), 0 fallos; concurrencia repetida 6 veces sin flakiness; 2 mutaciones manuales detectadas por las pruebas. Sin commits.
  - Decisiones nuevas: D-38 el POST ignora `client_id`/`client_secret`/campos de solo respuesta; D-39 PUT sin `client_id` en el cuerpo se acepta (manda la ruta); D-40 `software_statement` se detecta antes de errores de tipo y un tipo JSON equivocado (incluido `redirect_uris`) da `invalid_client_metadata`; D-41 `grant_types`/`response_types` siempre salen en la respuesta, listas vacías opcionales se omiten; D-42 cualquier error de `JwksFetcher` → `invalid_client_metadata`; D-43 `burn_token` re-comprueba el límite y si su commit falla devuelve `Unavailable`; D-44 colisión de `client_id` → reintento hasta 3 veces; D-45 GET no devuelve `registration_access_token`; el PUT re-valida en la transacción final con origen/nivel vigentes.

- **T4b (hecha, escritor único):** RED = `cargo test --no-run` con 19 errores (E0432) y un test de `Debug` fallido real; GREEN (spot check del padre): ver cifras abajo; 63 pruebas de aceptación nuevas; 4 mutaciones manuales detectadas. Sin commits.
  - Decisiones nuevas: D-46 los comandos con credenciales implementan `Debug` a mano con `<redacted>` (NFR-003; corrige un fallo real de T4a); D-47 `VerifyClientSecret`: inexistente → `NotFound`, sin secreto → `DoesNotMatch`, revocado → `DoesNotMatch`, suspendido compara normal; D-48 la revocación de initial access token se pide por **id**, no por valor; D-49 promover/degradar un cliente suspendido es válido (solo el revocado es terminal).

- **T5 (hecha, escritor único; se reanudó tras un corte por límite de uso):** RED = 40 errores de compilación (`--lib --no-run`) y suites HTTP sin `identity_provider::app`; GREEN (spot check del padre): fmt rc=0, clippy limpio, `cargo test` → 668 passed, 0 failed (ver cifra re-ejecutada abajo); 43 pruebas HTTP nuevas; 2 mutaciones detectadas. Verificación TLS manual (NFR-004): sin cert el binario sale con rc=1; handshake TLSv1.3 OK; HTTP en claro recibe alerta TLS; `POST /register` por TLS → 201; `/admin/clients` → 401 sin token y 200 con token. `cargo tree` sin `aws-lc` (proveedor `ring`). Sin commits.
  - Decisiones nuevas: D-50 forma del 401/mapeo de errores en un único módulo (`/register*` con `WWW-Authenticate: Bearer error="invalid_token"`; `/admin/*` con `{"error":"unauthorized"}`); D-51 `Authorization` mal formado en `POST /register` → 401 (no degrada a registro abierto); D-52 cuerpo sobre el límite → 413 `invalid_client_metadata`; D-53 formas JSON de administración elegidas por la implementación (`{"clients":[…]}`, `{"audit_events":[…]}`, detalle con `metadata` anidado) — **a confirmar antes de fijar contrato público**; D-54 IPv4 mapeada se normaliza; D-55 `Cache-Control: no-store` en toda respuesta; D-56 `HttpJwksFetcher` con resolver propio de ureq (sin TOCTOU), sin proxy ni redirecciones; D-57 `AppConfig` y `StaticTokenAdminAuthenticator`; D-58 `NoopEventPublisher` en producción; D-59 el borde ejecuta casos de uso en `spawn_blocking`.
  - No verificado: handshake TLS **saliente** de `HttpJwksFetcher` contra un `https` real; carga/concurrencia del servidor; NFR-001/NFR-008 (OQ-013).

- **T6 (hecha, escritor único):** RED observado en dominio (34 errores de compilación), config (E0609) y `storage_selection` (4 errores); el adaptador Postgres y la suite de contrato contra memoria se escribieron sin RED (compensado con 2 mutaciones manuales detectadas). GREEN (spot check del padre): fmt rc=0, clippy limpio, `cargo test` → 755 passed, 0 failed. **Postgres NO verificado contra una base real** (sin servidor ni Docker): 29 pruebas se omiten con éxito aparente sin `TEST_DATABASE_URL`; el SQL nunca se ejecutó ni se validó sintácticamente con herramienta. Sin commits.
  - Decisiones nuevas: D-60 columnas `used_at`/`revoked_at` (timestamptz NULL) en vez de booleanos; D-61 trigger append-only también rechaza TRUNCATE; D-62 `Client::restore`/`InitialAccessToken::restore` rechazan estados incoherentes y no reaplican políticas; D-63 `get` transaccional siempre con `FOR UPDATE` (propuesta pendiente: separar `get`/`get_for_update` para no serializar lecturas); D-64 `NoTls` hacia Postgres (abierta); D-65 pool de 10 conexiones / 5 s fijo; D-66 un `commit` tras error de sentencia devuelve `Unavailable` (Postgres acepta COMMIT sobre transacción abortada).
- **T7 (hecha, inline: un solo archivo mecánico + comprobaciones):** `apps/identity-provider/README.md` creado; drift checks DDD: dependencias prohibidas en dominio/shared_kernel = 0, en aplicación = 0, `pub fn set_` en dominio = 0, `aws-lc` ausente de `Cargo.lock`; cobertura por ID en código/pruebas: solo FR-064, NFR-001, NFR-006 y NFR-008 sin referencia (bloqueados/medición). Total ~25 k líneas (código + pruebas + SQL).

## Cierre: decisiones que necesitan a una persona

1. **Postgres real:** la suite de contrato ya se ejecutó (ODD de alineación con ADR, 2026-12-09); falta decidir TLS hacia la base (D-64) y el tamaño de pool (D-65).
2. **Preguntas abiertas del SPEC resueltas provisionalmente:** OQ-003/004/030 (D-3/D-4/D-5), OQ-007 (D-6), OQ-011 (D-16), OQ-021 (D-7), OQ-023 (D-8, D-25), OQ-024 (D-9), OQ-025 (D-10), OQ-026 (D-11, D-53), OQ-027 (D-12), OQ-028 (D-13), OQ-032 (D-14), OQ-033 (D-15), OQ-034 (D-17). Confirmar o corregir cada una en el SPEC.
3. **Decisiones de modelado ambiguas:** `grant_types: []` rechazado (D-26), `Authorization` malformado → 401 (D-51), revocar token por id (D-48), `VerifyClientSecret` de revocado → no coincide (D-47).
4. **Adaptador provisional de administración** (D-19): reemplazar por `identity-and-accounts`.
5. **Optimización pendiente:** separar `get`/`get_for_update` en el puerto (D-63).
6. **Docs:** la matriz de trazabilidad del SPEC (sección 18) y los "Definición de terminado" de las historias no se editaron (alcance autorizado: solo `apps/identity-provider/`).

## Siguiente paso

Revisión humana del código (commit `f40de96`, 2026-11-23). La suite contra PostgreSQL real ya se ejecutó en `identity-provider-client-registry-adr-alignment.md`.

## Brecha con la SPEC vigente (2026-12-30)

**Cerrada el 2026-12-30** en `identity-provider-client-registry-spec-gap.md`. La tabla conserva lo que faltaba (este contexto se implementó contra la SPEC v0.3.1) y su resolución:

| Requisito | SPEC | Estado en el código |
| --- | --- | --- |
| FR-045, FR-047 (cifrado) | v0.4.0 | Cumplido mediante el catálogo de `key-management`; D-3 queda superada |
| FR-093 (`http` en `post_logout_redirect_uris` de clientes confidenciales) | v0.5.0 | **Contrario a la SPEC:** se rechazaba (D-5). Resuelto en T-01 |
| BR-022 (errores de administración) | v0.6.0 | **Distinto:** respondía `unauthorized` y `conflict`. Resuelto en T-02 |
| FR-096 (401 de RFC 9470) | v0.8.0 | **Faltaba.** Resuelto en T-02 y T-07; `IDP_ADMIN_TOKEN` se conserva como credencial provisional |
| FR-097 a FR-099 (avisos a `consent-and-grants`, US-023) | v0.9.0 | **Faltaba.** Resuelto en T-06; registrado en `serve` desde el 2026-12-30, con `consent-and-grants` |
| FR-100, FR-101, FR-107 (`ssf.manage`, origen del registro, US-025) | v0.10.x | Cumplido (T-01 de `authorization`) |
| FR-102, FR-103 (outbox y avisos a `audit-and-security`, US-024) | v0.10.0 | **Faltaba.** Resuelto en T-03 y T-04 |
| FR-104, FR-105 (bloqueo de IP en `POST /register`, US-024) | v0.10.0 | **Faltaba.** Resuelto en T-05 |
| FR-106 (cabeceras comunes) | v0.10.0 | Cumplido (T-05 de `key-management`) |
