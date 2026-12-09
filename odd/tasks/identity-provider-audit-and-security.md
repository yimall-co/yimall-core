# Feature: identity-provider · audit-and-security (implementación)

| Campo | Valor |
| --- | --- |
| Ubicación | `odd/tasks/identity-provider-audit-and-security.md` |
| Estado | En curso (T-01 y T-02 hechas y verificadas; T-03 pendiente) |
| Espejo Engram | `odd/identity-provider-audit-and-security/tasks` |
| Regla del proyecto | **No hacer commits** (`CLAUDE.md`): el usuario revisa y commitea; por eso no hay commits por tarea |
| Flujo | Spec-First & ADR → ODD → TDD |
| ADR aplicables | ADR-001, ADR-002, ADR-003, ADR-004 (Aceptado) |
| Fuente | `docs/brain/identity-provider/audit-and-security/SPEC.md` v0.2.4 y sus 23 US (todas `ready`) |

## Objetivo

Implementar el contexto `audit-and-security` (esquema `idp_audit_and_security`) siguiendo el patrón de `src/key_management`: capas `domain` / `application` / `infrastructure` / `interface`, adaptadores memoria y PostgreSQL (SeaORM solo en `infrastructure`), contract tests y cableado en `src/app.rs`.

## Decisiones del usuario (2026-12-09)

1. **Orden global:** ningún documento fija un orden; el usuario eligió `audit-and-security` como siguiente contexto (tras `client-registry` y `key-management`).
2. **Alcance:** las 23 US, con puertos y eventos sintéticos para los contextos inexistentes (`authentication`, `authorization`, `identity-and-accounts`, `consent-and-grants`). No se modifica `client-registry` (sin outbox, sin «¿IP bloqueada?», sin `ssf.manage`): queda como pendiente de integración. De `key-management` solo se registra el contributor SSF y el suscriptor.
3. **Auth admin:** token estático provisional (`IDP_ADMIN_TOKEN`, patrón de `key-management`) tras un puerto `AdminAuthenticator` propio del contexto. Desviación documentada de FR-008. El puerto modela 401, `insufficient_user_authentication`, 403 y 503.
4. **IP del cliente:** IP del socket (`ConnectInfo`, IPv4 mapeada normalizada), sin `X-Forwarded-For`. IPv6 se bloquea por /128.
5. **Copia central:** columnas comunes (`source_event_id` único, contexto de origen, tipo, `sub`, `client_id`, IP, `occurred_at`, `stored_at`) más `payload` JSONB opaco. Los tipos se toman literalmente de lo que publica cada origen (`key_revoked`, `rotation_failed`, `disabled_by_limit`); el mapeo con los nombres en español de BR-001 se documenta aquí.
6. **Webhook:** `IDP_ALERT_WEBHOOK_URL` e `IDP_ALERT_WEBHOOK_SECRET`, opcionales; el secreto va redactado (`<redacted>`). Documentar en `.env.example` y README.
7. **Metadatos SSF:** el contributor de `audit-and-security` aporta `issuer` (de `IDP_ISSUER`) y `jwks_uri` por configuración; `key-management` no se modifica salvo registrar el contributor.
8. **Rutas propuestas (aceptadas):** admin `GET /admin/security-events`, `GET /admin/alerts`, `GET /admin/ip-blocks`, `POST /admin/ip-blocks/{ip}/unblock`, `GET /admin/audit-events`, `GET /admin/streams/{client_id}`, `POST /admin/streams/{client_id}/disable`; cliente SSF `/ssf/stream`, `/ssf/status`, `/ssf/verify`, `/ssf/poll`. Tablas: `central_events`, `alerts`, `ip_blocks`, `webhook_deliveries`, `streams`, `pending_sets`, `account_client_ids`, `audit_events` e idempotencia de suscriptor.
9. **Cableado:** el suscriptor outbox se registra en `KeyManagementAdapters.subscribers` desde `app.rs`; `key_management` no importa `audit_and_security`.
10. **Deduplicación de alertas (ronda T-02, 2026-12-09):** ventana **fija desde la primera alerta**. Tras emitir una alerta por tipo y sujeto (IP o cuenta) no se emite otra igual hasta que pasen 15 o 60 minutos desde ella, según el tipo (FR-014, BR-005). Resuelve la ambigüedad «fija o deslizante».
11. **Contenido de la alerta:** *snapshot* mínimo: tipo, sujeto (IP, `sub`, `client_id` o `kid`), ventana, umbral, conteos observados e instante. No copia payloads ni referencia `source_event_id` (la copia central se purga a 90 días). Resuelve la ambigüedad «datos que conserva la alerta».
12. **Listas de alertas:** mismo criterio que la consulta unificada (T-01): `?page=N`, `has_more`, `page_size` 100, fechas `YYYY-MM-DD` o `YYYY-MM-DDTHH:MM:SSZ` UTC con `hasta` inclusivo. Autenticación de administrador: el `AdminAuthenticator` de T-01 (token estático, decisión 3).
13. **Contrato provisional de la carga:** `sub`, `client_id` e `ip` como claves opcionales de primer nivel de la carga del evento de origen. **Es un supuesto a validar** cuando `authentication`, `authorization` e `identity-and-accounts` publiquen sus eventos (misma suposición que T-01, ahora de la que dependen las detecciones).

## Ambigüedades de la SPEC no resueltas (no se infieren; se anotan)

- FR-081 figura en US-016 pero emite `account-enabled` (US-017).
- BR-015 («estado anterior») frente a «en ese momento» de FR-053, 056 y 057.
- FR-055 sin definir el caso de `sub` sin `client_id` guardados.
- Correlación y espera entre `credential-change` y la revocación del mismo cambio (agregados distintos, ADR-004).
- FR-061 (poll, RFC 8936) sin límites de `maxEvents`, `returnImmediately` ni acuse de errores.
- ~~Ventana de deduplicación de alertas (fija o deslizante) entre FR-014 y BR-005~~: resuelta, decisión 10.
- ~~Datos que la alerta conserva tras la purga a 90 días de la copia~~: resuelta, decisión 11.

Si una tarea las toca, el writer devuelve la duda al padre; no decide.

## Tareas

| ID | Tarea | US | Ruta | Estado |
| --- | --- | --- | --- | --- |
| T-01 | Fundación: esqueleto del contexto, migraciones, UoW, `AdminAuthenticator`, cabeceras comunes y `no-store`, ingesta idempotente y retención, consulta unificada | 010, 001, 002 | delegado (trigger: escritor, 2+ archivos no triviales) | [x] hecha y verificada; pendiente de revisión humana (sin commit por regla del proyecto) |
| T-02 | Detecciones y alertas: IP-muchas-cuentas, cuenta-muchas-IP, reuso de credenciales y fallos operativos; consulta de alertas | 003 (detección), 004, 005, 006 | delegado (trigger: escritor, 2+ archivos no triviales) | [x] hecha y verificada; pendiente de revisión humana (sin commit por regla del proyecto) |
| T-03 | Bloqueo de IP y webhook: bloqueos, «¿IP bloqueada?» y 429, listado y desbloqueo, webhook firmado con reintentos | 003 (bloqueo), 008, 009, 007 | pendiente | [ ] |
| T-04 | Streams SSF: metadatos, gestión por el cliente, consulta y deshabilitación por admin, ciclo de vida del cliente | 011, 012, 013, 021 | pendiente | [ ] |
| T-05 | SET y señales: formato y `session-revoked`, `account-enabled`, `credential-change`, `account-disabled`/`account-purged`, `credential-compromise` | 014, 017, 015, 016, 018 | pendiente | [ ] |
| T-06 | Entrega push y poll de SETs | 019, 020 | pendiente | [ ] |
| T-07 | Auditoría propia, no funcionales, cableado en `app.rs`, `.env.example`, README y verificación final | 022, 023 | pendiente | [ ] |

## Verificación exigida por tarea

`cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test` con y sin `TEST_DATABASE_URL`, `grep sea_orm` fuera de `infrastructure`, `grep unsafe`. TDD: RED y GREEN observados cuando haya prueba ejecutable.

## Mapeo de tipos de BR-001 (decisión 5)

Solo `key-management` publica hoy; sus tipos literales son los únicos documentados en el código (`OriginContext::documented_event_types`):

| BR-001 (SPEC) | Tipo literal del origen |
| --- | --- |
| revocación de clave | `key_revoked` |
| fallo de rotación | `rotation_failed` |
| deshabilitación por límite | `disabled_by_limit` |

Los demás orígenes (`client-registry`, `identity-and-accounts`, `authentication`, `authorization`, `consent-and-grants`) devuelven lista vacía hasta que publiquen; el suscriptor recibe la lista aprobada por constructor (`ApprovedTypes`), no se infiere.

## Evidencia T-01 (2026-12-09)

- Código: `apps/identity-provider/src/audit_and_security/{domain,application,infrastructure,interface}` y `pub mod audit_and_security;` en `src/lib.rs`. Dominio: `CentralEvent` inmutable (`register`/`restore`), VOs `OriginContext`, `EventType`, `Subject`, `ClientId`, `ClientIp` (IPv4 mapeada normalizada), `AdministratorId`, `CentralEventRepository`, `RETENTION_SECS`. Aplicación: puertos `Clock`, `AdminAuthenticator` (async; 401, `insufficient_user_authentication`, 403, 503), `UnitOfWork`/`Transaction` (copia + `ProcessedEvents`), `CentralEventQueries` (`EventFilter`, `EventPage`, `PAGE_SIZE`=100); casos de uso `CentralCopySubscriber` (implementa `outbox::OutboxSubscriber`, uno por contexto de origen), `QueryCentralEvents`, `PurgeExpiredEvents`; filtros/fechas propios. Infraestructura: memoria (`InMemoryStore`, `ManualClock`), PostgreSQL SeaORM (`pool/session/error` copiados, `entity/`, `codec`, `queries`, `transaction`, 2 migraciones SQL crudas: `central_events` con trigger que rechaza UPDATE/TRUNCATE, `processed_events`), `StaticTokenAdminAuthenticator` (desviación documentada de FR-008 y FR-083), `SystemClock`, `AuditAdapters` (`in_memory`, `postgres`, `connect_postgres`, `with_admin_token`, `central_copy_subscriber(origin)`, `http_state`). Interfaz: `build_router(AuditHttpState)` con `GET /admin/security-events`, errores `{error, error_description}`, middleware `security_headers::{apply_common_headers, no_store}` (FR-030..035, endurece CSP propia sin relajarla). Sin cablear en `app.rs` (T-07) y sin tocar `key_management`/`client_registry`/`shared_kernel`.
- Pruebas: 56 unitarias en el árbol (VOs, agregado, fechas, filtros, suscriptor con `MemoryOutbox` + `OutboxRelay`, purga, autenticador, CSP), `tests/audit_storage_contract.rs` + `tests/audit_storage_contract/` (37: 15 de contrato en memoria y PostgreSQL real + 7 solo PostgreSQL), `tests/audit_http.rs` (16).
- TDD: escritura de prueba e implementación en la misma pasada, sin RED previo observado por tarea; RED verificado a posteriori por mutación: con `RETENTION_SECS` = 89 días fallan 2 pruebas de retención y con la lista aprobada desactivada falla `an_unapproved_type_is_not_stored`; restaurado, GREEN.
- Verificación (desde `apps/identity-provider`): `cargo fmt --check` OK; `cargo clippy --all-targets -- -D warnings` OK; `cargo test` 1204 pasan, 0 fallan (con `TEST_DATABASE_URL` de `.env.local` contra PostgreSQL real, sin ningún `OMITIDA`; con la variable vacía las pruebas PostgreSQL se omiten en vacío y pasan); `grep -rn sea_orm src/audit_and_security` fuera de `infrastructure` vacío; `grep -rn unsafe src/audit_and_security` vacío. Sin dependencias nuevas (`Cargo.toml` y `Cargo.lock` intactos).
- Decisiones menores: `CentralCopySubscriber` se instancia por contexto de origen (el origen es dato de construcción: el mensaje del outbox no lo trae) y se llama `audit-and-security.central-copy.<contexto>`; `sub`, `client_id` e `ip` se leen como claves opcionales de primer nivel de la carga (ausente o `null` es `None`; presente y malformado es error permanente sin reproducir el valor); `sub` = UUID minúsculo (forma, sin exigir versión), `client_id` = 1..128 caracteres sin espacios ni control, tipo de evento `[A-Za-z0-9_.:-]{1,100}`; la idempotencia es doble (`processed_events` por suscriptor + `source_event_id` único); la purga cuenta `stored_at <= ahora - 90 días` (90 días sale, 89 sigue) y por ahora solo existe el caso de uso `PurgeExpiredEvents`, su ejecución periódica queda para T-07; paginación `?page=N` (1 por omisión) con `has_more` por la fila 101; fechas `YYYY-MM-DD` (día completo UTC; `to` incluye hasta 23:59:59) o `YYYY-MM-DDTHH:MM:SSZ`; rango invertido devuelve vacío; la autenticación precede a la validación de filtros; nombres de filtros: `context`, `sub`, `client_id`, `event_type`, `from`, `to`, `page`; instantes de la respuesta en segundos Unix; `Cache-Control: no-store` en todas las respuestas de `/admin/*` (incluidos errores).
- Espejo Engram: PENDIENTE.

## Dudas de la SPEC surgidas en T-01 (no decididas por el writer)

1. Paginación: FR-006/BR-003 fijan páginas de 100 pero no el mecanismo (número de página, cursor); se eligió `page`.
2. Rango de fechas: no define el formato de `desde`/`hasta` ni si `hasta` con fecha sola incluye el día completo; se eligió fecha o instante UTC y `hasta` inclusivo del día.
3. FR-001/US-001 dicen que la copia conserva «los mismos campos del evento de origen» pero no fijan el contrato del evento: las claves `sub`, `client_id`, `ip` de la carga son una suposición hasta que cada contexto publique.
4. BR-001 lista tipos en español de contextos inexistentes; solo se documentaron los literales de `key-management`.
5. FR-005 pide eliminación «automática»: falta decidir la periodicidad del proceso de purga (T-07).
6. El registro de idempotencia (`processed_events`) no tiene retención definida (la SPEC no la menciona); hoy crece sin límite.

## Evidencia T-02 (2026-12-09)

- Código (todo bajo `apps/identity-provider/src/audit_and_security`). Dominio: `Alert` inmutable sin estados (`raise_threshold` / `raise_fact` / `restore`), VOs `DetectionType` (4 tipos, umbrales y ventanas fijos, `suppresses`), `OperationalFailureKind`, `WebhookAlertType` (5 valores de FR-074, solo el tipo), `AlertSubject`, `AlertId`, `Kid`, `DetectionWindow`, `ThresholdEvidence`, puerto `AlertRepository`. Aplicación: puertos `AlertQueries`, `AlertSink` (enganche de T-03; se invoca tras confirmar), `DetectionWindowReader` + `EventSelector`/`WindowCount`; `Transaction` gana `alerts()` y `detection_window()`; `DetectionRules` (clasificación por configuración inyectada), `EvaluateDetections` (corre **dentro de la transacción de la ingesta**), `QueryAlerts` + `RawAlertFilters`; `CentralCopySubscriber::with_detection(evaluator, sink)` (sin esa llamada solo copia, T-01 intacto). Infraestructura: memoria (`alerts`, `AlertOverlay`, lector de ventana sobre `EventOverlay`), PostgreSQL (migración SQL cruda `m20261209_000003_alerts`: tabla `alerts` con CHECK de forma por tipo, `alert_id` único, índices de deduplicación y consulta, trigger que rechaza UPDATE, DELETE y TRUNCATE; entidad, codec, `PostgresAlertQueries`, `PgAlerts` con candado consultivo por tipo y sujeto, lector de ventana con `count(*)`/`count(DISTINCT …)` en la misma transacción), `NoopAlertSink`, `AuditAdapters` (`alert_queries`, `alert_sink`, `detection_rules`, `with_alert_sink`, `with_detection_rules`, `query_alerts`; `central_copy_subscriber` aprueba los tipos documentados **más** los de `DetectionRules::types_for(origin)` y encadena la detección). Interfaz: `GET /admin/alerts` (filtros `type`, `ip`, `sub`, `client_id`, `from`, `to`, `page`; mismos errores, `no-store` y cabeceras comunes).
- Proyección de la alerta: `{id, type, subject: {ip|sub|client_id|kid: …}, occurred_at, window_start, window_end, threshold: {failures, distinct}, observed: {failures, distinct}}`; las tres últimas solo en las de umbral; instantes en segundos Unix. `type` ∈ `ip_many_accounts`, `account_many_ips`, `credential_reuse`, `operational_failure`.
- Pruebas: unitarias nuevas en dominio (VOs, agregado, umbrales, ventana, deduplicación), aplicación (`DetectionRules`, `RawAlertFilters`, `QueryAlerts`, y 19 de `EvaluateDetections` por el suscriptor sobre memoria: umbrales por debajo y exactos, ventana y su borde, fallos sin `sub`/IP, otro origen, deduplicación fija a 5 min/borde/16 min y 30/borde min, por sujeto, reuso, fallos operativos, un hecho una alerta, commit fallido, sumidero caído, sin detección encadenada); `tests/audit_storage_contract/alerts_contract.rs` (12 de contrato en memoria y PostgreSQL: forma de cada alerta, última por tipo y sujeto, rollback, orden, filtros, páginas de 100, conteos de ventana, lectura dentro de la transacción, detección de extremo a extremo por el suscriptor y ocho ingestas concurrentes que crean una sola alerta) y 3 solo PostgreSQL (restricciones, trigger, sin referencia al evento de origen ni claves foráneas); `tests/audit_alerts_http.rs` (11). Las pruebas de migraciones de T-01 pasan a 3 migraciones y 4 tablas.
- TDD: igual que T-01, pruebas e implementación en la misma pasada, sin RED previo por prueba. La suite PostgreSQL sí encontró un defecto real de la migración (un `CHECK … IN (…)` deja pasar `NULL`; una alerta operativa sin clase se aceptaba) que se corrigió con `IS NOT NULL`. RED a posteriori por mutación (cada una falla, restaurado vuelve a GREEN): umbral IP fallos 50→49, cuentas 20→19, cuentas de la detección por cuenta 10→9, ventana IP 15→16 min, ventana por cuenta 60→59 min, deduplicación `<`→`<=` en el borde, inicio de ventana exclusivo (7 fallos), quitar el candado consultivo (falla `concurrent_evaluations_of_one_subject_create_a_single_alert` en PostgreSQL) y contar fallos sin `sub` en PostgreSQL (falla `window_counts_use_known_account_and_ip_inside_the_window`).
- Verificación (desde `apps/identity-provider`): `cargo fmt --check` OK; `cargo clippy --all-targets -- -D warnings` OK; `cargo test` 1292 pasan, 0 fallan con `TEST_DATABASE_URL` de `.env.local` (sin ningún `OMITIDA`, contra PostgreSQL real) y 1292 pasan, 0 fallan con la variable vacía (las de PostgreSQL se omiten en vacío); `grep -rn sea_orm src/audit_and_security` fuera de `infrastructure` vacío; `grep -rn unsafe src/audit_and_security` vacío. Sin dependencias nuevas.
- Decisiones menores: la detección corre en la **misma transacción** que la copia y la marca de idempotencia (única forma de garantizar «exactamente una alerta por evento» sin referenciar `source_event_id`); un duplicado nunca llega a evaluarse. La ventana se ancla al reloj de la ingesta (`[ahora − 15 o 60 min, ahora]`, extremos incluidos, por `occurred_at`). Solo cuentan los fallos con `sub` **e** IP conocidos. La deduplicación suprime mientras `ahora < última + ventana` (a los 15 o 60 min exactos ya se alerta); se toma un candado consultivo por tipo y sujeto **antes** de contar para no duplicar con ingestas concurrentes. Un evento por hecho sin sujeto (`client_id` o `kid` ausentes o inválidos) se copia pero no alerta. `AlertSink::alert_raised` se invoca tras confirmar; un error se registra sin datos y no deshace nada.
- Tipos de evento de entrada: **no inventados**. `DetectionRules::documented()` solo conoce `rotation_failed` → fallo de rotación y `disabled_by_limit` → deshabilitación por límite (mapeo de BR-001); el «fallo de credenciales o de factor» de `authentication` y el reuso de código/refresh de `authorization` no tienen nombre literal hoy, así que su lista está vacía y las detecciones de umbral y de reuso **no se disparan en producción** hasta que se inyecte con `AuditAdapters::with_detection_rules` (los tipos inyectados se aprueban solos en el suscriptor de su origen).
- Espejo Engram: PENDIENTE.

## Dudas de la SPEC surgidas en T-02 (no decididas por el writer)

1. **Ancla de la ventana:** FR-009/FR-011 no dicen si la ventana deslizante se mide desde el instante de la detección o desde el `occurred_at` del evento disparador. Se usó el reloj de la ingesta; un retraso del outbox mayor que la ventana hace que esos fallos no cuenten.
2. **Fallos sin IP:** FR-010 solo excluye los fallos sin `sub`; no dice qué pasa con los que no traen IP. Se excluyen de ambas detecciones (FR-011 habla de fallos «desde» IP distintas).
3. **Nombres de los eventos de entrada:** BR-004 y FR-012 definen los disparadores por descripción («fallo de credenciales o de factor», «reuso de código», «reuso de refresh token») y ningún contexto publica aún sus literales. Ver decisión 13 y el mapeo.
4. **Valor de `type` de «fallos operativos» en la API:** FR-074 fija 5 valores para el webhook, no para la consulta de FR-017. Se usó `operational_failure`. Para que T-03 pueda emitir `key_rotation_failure` / `key_disabled_by_limit` la alerta guarda además la **clase** del fallo operativo (`operational_kind`: `rotation_failure` | `limit_disable`), un dato categórico que no figura en el *snapshot* mínimo de la decisión 11; si no se quiere, T-03 debe derivarlo de otro modo.
5. **Evento por hecho sin `client_id` o `kid`:** FR-012/FR-013 exigen el sujeto pero no dicen qué hacer sin él; hoy se copia sin alerta.
6. **Borde de la deduplicación:** FR-014 dice «menos de la duración de su ventana»; a exactamente 15 o 60 min ya se alerta.
7. **Rango de fechas de FR-017:** se aplica al instante de la alerta.
8. **Orden de bloqueo y alerta (T-03):** FR-023 manda bloquear la IP con cada alerta de «una IP, muchas cuentas». El `AlertSink` se invoca tras confirmar y no reintenta: si T-03 necesita atomicidad alerta + bloqueo, o reevaluar una alerta cuyo bloqueo falló, hay que decidir si el bloqueo va dentro de la transacción de la ingesta (otro puerto de `Transaction`) o se reconcilia leyendo `alerts`. Decisión pendiente para T-03.
9. **Exposición de umbral y conteos:** FR-017 no los lista; se exponen en las alertas de umbral por ser parte del *snapshot* (decisión 11).

## Pendiente de revisión humana

- T-01: todo el código y las pruebas anteriores (sin commit por regla del proyecto). Confirmar las decisiones menores y las dudas de la SPEC listadas arriba.
- T-02: todo lo anterior de T-02 (sin commit). Confirmar las decisiones menores y las dudas de T-02, en especial la 4 (clase del fallo operativo), la 8 (atomicidad del bloqueo en T-03) y la lista vacía de tipos de entrada (decisión 13).

## Siguiente paso

Revisión humana de T-01 y T-02; ejecutar T-03 (decidir antes la duda 8 de T-02).
