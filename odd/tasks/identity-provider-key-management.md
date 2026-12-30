# Feature: Bounded Context `key-management` del identity-provider (MVP salvo US-015 y US-014)

| Campo | Valor |
| --- | --- |
| Ubicación | `apps/identity-provider/src/key_management/` (+ ACL en `client-registry`), `docs/brain/identity-provider/key-management/` (SPEC v0.9.0, US-001..013 y FR-042 de US-015) |
| Estado | T-01..T-05 implementadas y verificadas; en el repositorio (`0ade644`, 2026-12-09); **revisión humana sin registrar** (ver «Pendiente de revisión humana») |
| Espejo Engram | `odd/identity-provider-key-management/tasks` — **PENDIENTE** (herramientas Engram no cargadas en esta sesión) |
| Regla del proyecto | **No realizar commits** (`CLAUDE.md`); revisión humana. |
| Flujo | Spec-First & ADR → ODD → TDD |
| ADR aplicables | ADR-001, ADR-002, ADR-003, ADR-004 (Aceptado 2026-12-09) |

## Decisiones del usuario (2026-12-09)

1. Alcance: todo el MVP salvo US-015 y US-014. Entra el outbox de FR-042 (ADR-004 aceptado).
2. Cripto: RustCrypto (`rsa`, `p256`, `ed25519-dalek`, `aes-gcm`, …) + JOSE (JWS/JWE/JWK) propio mínimo. Sin OpenSSL.
3. Custodia: AES-256-GCM; clave maestra de 32 bytes en base64 en `IDP_KEY_MASTER_KEY`; material privado en PKCS#8 DER, nonce aleatorio de 96 bits, AAD = `kid` + versión de formato; sin KDF. Ausente/inválida → modo degradado de FR-033.
4. `kid` = huella RFC 7638 (SHA-256 del JWK público canónico) en base64url.
5. Concurrencia multi-instancia (NFR-007): índices únicos parciales (activa y siguiente por `alg`) + `FOR UPDATE` solo en transiciones/mutaciones (ADR-002).
6. Programador: tarea tokio por instancia con sondeo fijo cada 60 s en código; backoff y tiempos de la SPEC fijos en código.
7. Auth admin: puerto ACL propio de key-management; adaptador provisional con el token estático `IDP_ADMIN_TOKEN` (como client-registry). Desviación documentada de FR-039 (sin `acr`/MFA real hasta `identity-and-accounts`).
8. Rutas: `GET /jwks.json`; `GET /.well-known/openid-configuration`; `GET /.well-known/ssf-configuration`; admin: `GET /admin/keys`, `POST /admin/keys/{kid}/revoke`, `POST /admin/keys/rotate/{alg}`, `GET /admin/key-events`.
9. Config nueva: `IDP_KEY_MASTER_KEY`, `IDP_ISSUER` (`jwks_uri` = `<IDP_ISSUER>/jwks.json`).
10. Discovery/SSF: puerto `DiscoveryContributor` por contexto; solo `client-registry` lo implementa; ausencia = «nunca entregó» (FR-038/FR-041).
11. Outbox: tabla outbox y de eventos fallidos en `idp_key_management`; escritura en la misma transacción que agregado y auditoría; relay genérico en proceso con backoff 1 s→5 min, orden por agregado, versión en el evento, errores permanentes apartados; puerto de suscriptor con registro estático (vacío por ahora).
12. Catálogo: `client-registry` sustituye su `AlgorithmPolicy` por un puerto ACL que consulta el catálogo de key-management.
13. Errores de firma/descifrado: enum tipado propio del contexto, sin HTTP.
14. Esquema `idp_key_management`, tabla de migraciones propia (SeaORM, mismo patrón que client-registry).
15. FR-033: basta una muestra de material guardado para detectar clave maestra incorrecta al arrancar.
16. Algoritmo con claves pero sin activa: lo recupera el programador (T-03, FR-014); el arranque solo genera si no hay ninguna clave.
17. Actor de los eventos del arranque: `Actor::RotationScheduler` (sin tercer actor, FR-037).
18. Discovery/SSF (FR-038/FR-041): cuentan como requeridos solo los contextos con contributor registrado (hoy solo client-registry); al implementar cada contexto pasa a requerido (`RequiredContexts::mvp()`).
19. `issuer` es campo propio de key-management desde `IDP_ISSUER`; se revisa cuando exista `authorization`.
20. Separar `SigningDisabledByLimit` de `NoActiveKey` en `KeyOperationError` (FR-012/FR-013), al implementar el programador (T-03).
21. FR-043: añadir las cabeceras comunes a client-registry (hecho en T-05).
22. FR-019: la clave siguiente de reemplazo se activa a las 24 h de publicada (sin esperar los 90 d de la activa). La SPEC se alineó en v0.9.0.
23. SSF sin ningún contributor: `GET /.well-known/ssf-configuration` responde 404 (no 200 `{}`).
24. Modo degradado: revocar claves retiradas permitido; rotar/revocar activa o siguiente ⇒ 503. El actor de toda la cadena de una revocación admin (incluida la generación del reemplazo) es el administrador.
25. Respuestas de éxito de la API admin aprobadas: rotar 201 `{"key":…}`; revocar 200 `{"revoked","discarded"?,"replacement"?}`; listas `{"keys":[…]}`/`{"events":[…]}`; fechas en epoch segundos.
26. ADR-004 con 0 suscriptores: las filas permanecen pendientes hasta que exista un suscriptor del tipo (nota de implementación en el README; el ADR no cambia).
27. Evento envenenado: se aparta por suscriptor (los demás siguen recibiéndolo).
28. SSF: 404 cuando ningún contexto aporta campos SSF (criterio implementado).
29. Autorizado editar `docs/brain/identity-provider/key-management/` (SPEC y US) para: (a) citar ADR-004 como Aceptado, (b) alinear FR-019 con la decisión 22, (c) documentar la desviación de FR-039 (auth admin provisional con token estático). Con registro en historial/versión según las convenciones de la SPEC.
30. `db/script.sql` borrado a propósito por el usuario (cambio pendiente de commit, ajeno a esta feature).
31. US-008, US-009 y US-010 se mantienen en `ready` pese a FR-019/FR-039 (decisión del usuario).
32. `key_management/interface/http/router.rs` usa `shared_kernel::security_headers` (hecho).
33. Citas de ADR-004 actualizadas a «Aceptado» en los SPEC y las historias de integración de los otros seis contextos (patch de versión y fila de historial en cada SPEC). Se deja intacta la frase «Hoy no existe un ADR de EventBus ni de outbox» de `audit-and-security/SPEC.md` (sección 8): es trazabilidad de la interventoría `AUDIT-001`, con fecha.

## Pendiente de revisión humana

- Revisar T-01..T-05 (el usuario las subió en `0ade644`, 2026-12-09). Incluye el borrado de `db/script.sql` (decisión 30) y los cambios en `docs/adr/ADR-004-*` (aceptado), `docs/adr/README.md`, la SPEC y US-015 de `key-management` y los SPEC/historias de los otros seis contextos (decisión 33).
- Revisar la ubicación del relay y los puertos en el módulo transversal `src/outbox/` (sin ORM ni tablas) frente a la jerarquía de capas de `CLAUDE.md`; el escritor de T-04 dudó de que un módulo de nivel superior encaje.
- Confirmar o ajustar deuda conocida: una sola `IDP_DATABASE_URL` para ambos contextos (el rol debe operar en los dos esquemas); sin TLS hacia la base; sin verificación de checksums de migraciones (`sea-orm-migration`); auth admin provisional con token estático (desviación de FR-039); sin capa `CatchPanic` (un pánico en un handler ya no devuelve 503).
- RS256 y JWE RSA-OAEP se probaron con round-trips contra primitivas independientes, no con los vectores RFC 7515 A.2 y RFC 7516 A.1 (no se pudieron descargar).
- Fuera de alcance, sin implementar: US-015 (firma de SET y SSF completo; el outbox y el relay que necesita ya existen) y US-014 (conformidad OIDF).
- Espejo Engram `odd/identity-provider-key-management/tasks`: pendiente de sincronizar.

## Tareas

| ID | Tarea | Ruta | Estado |
| --- | --- | --- | --- |
| T-01 | Fundación: módulo, dominio de claves (estados, VOs, invariantes), custodia cifrada (US-012), persistencia SeaORM + migraciones, auditoría (US-013), inventario/bootstrap (US-001), config | delegado (trigger: escritor, 2+ archivos no triviales) | hecha y verificada; pendiente de revisión humana (sin commit por regla del proyecto) |
| T-02 | JWKS (US-002), catálogo (US-011) + ACL en client-registry, firma (US-004), descifrado (US-005), discovery/SSF (US-003) | delegado | hecha y verificada; pendiente de revisión humana (sin commit por regla del proyecto) |
| T-03 | Programador y rotación automática (US-006, US-007), API admin (US-008, US-009, US-010), ajustes de decisiones 18 y 20 | delegado | hecha y verificada; pendiente de revisión humana (sin commit por regla del proyecto) |
| T-04 | Outbox y relay en proceso (FR-042, BR-016) + ajuste decisión 23 (SSF 404) | delegado | hecha y verificada; pendiente de revisión humana (sin commit por regla del proyecto) |
| T-05 | Cabeceras comunes en client-registry (decisión 21), documentación (README, `.env.example`) y sincronización de la SPEC (ADR-004 Aceptado, FR-019, FR-039) | delegado | hecha y verificada; pendiente de revisión humana (sin commit por regla del proyecto) |

## Evidencia T-01 (2026-12-09)

- Código: `apps/identity-provider/src/key_management/{domain,application,infrastructure,interface}`; pruebas en el propio árbol (86 unitarias) y `tests/key_bootstrap.rs` (3), `tests/key_storage_contract.rs` + `tests/key_storage_contract/` (42: memoria vs PostgreSQL real, `postgres:17` efímero).
- TDD: RED observado en el agregado `Key` (16 fallos con `todo!()`) y en `BootstrapKeys` (11 fallos); GREEN tras implementar.
- `cargo fmt --check` OK; `cargo clippy --all-targets -- -D warnings` OK; `cargo test` 882 pasan, 0 fallan (con y sin `TEST_DATABASE_URL`; sin ella las pruebas PostgreSQL se omiten en vacío); client-registry intacto: 751 base + 131 nuevas.
- `grep -rn "sea_orm" src | grep -v infrastructure` vacío; `grep -rn "unsafe" src` vacío; sin OpenSSL en el árbol de dependencias.
- Dependencias añadidas: `aes-gcm 0.11.1` (feature `zeroize`), `ed25519-dalek 3.0.0`, `p256 0.14.0`, `rsa 0.10.0`, `zeroize 1.9.2`; `getrandom` con `sys_rng`.
- Decisiones menores: ver informe del escritor (actor del arranque = programador de rotación; arranque solo genera si el algoritmo no tiene ninguna clave; misma `IDP_DATABASE_URL` con pool y esquema propios; copia deliberada de pool/sesión/errores de client-registry; `ArgumentKind::InvalidKey` en `shared_kernel` + una línea en el mapeo HTTP de client-registry).
- Espejo Engram: PENDIENTE.

## Evidencia T-02 (2026-12-09)

- Código: `key_management/application/{published_jwks,algorithm_catalog,sign_payload,decrypt_request_object,discovery,key_operation_error}.rs`; puertos `ports/{jose_crypto,key_material_queries,discovery_contributor}.rs`; JOSE propio mínimo sobre RustCrypto en `infrastructure/crypto/rust_crypto_jose.rs`; HTTP en `interface/http/`; ACL en `client_registry/infrastructure/key_management_acl/` y puerto `client_registry/application/ports/algorithm_catalog.rs`; `AlgorithmPolicy::from_catalog` y `SigningAlg::EdDsa` en `client-registry`; `IDP_ISSUER` en `KeyManagementConfig` y `.env.example`; cableado en `app.rs` (`build_app_with_keys`).
- Pruebas: `tests/key_http.rs` (13) y contrato de lectura de material (memoria y PostgreSQL); vectores RFC 8037 A.4 (EdDSA, firma exacta) y RFC 7515 A.3 (ES256, verificación); resto round-trips contra las primitivas independientes de los crates.
- TDD: RED observado en `AlgorithmPolicy`/metadatos de `client-registry` (EdDSA aceptado sin política); en JOSE/JWKS/HTTP/descubrimiento las pruebas se escribieron junto con la implementación (verde a la primera, comprobado con mutaciones: Cache-Control y verificación de la etiqueta HMAC rompen pruebas).
- `cargo fmt --check` OK; `cargo clippy --all-targets -- -D warnings` OK; `cargo test` 960 pasan, 0 fallan (con y sin `TEST_DATABASE_URL`; base anterior 882); `grep sea_orm`/`unsafe` vacíos.
- Cabeceras FR-043: FR-030..033 de `audit-and-security` se aplican en el router de key-management; `client-registry` las recibió en T-05.
- Superado por las decisiones 18 y 23: el descubrimiento OpenID cuenta solo contextos con contributor (200 con `client-registry`) y el SSF responde 404 mientras ningún contexto aporte campos.
- Espejo Engram: PENDIENTE.

## Evidencia T-03 (2026-12-09)

- Decisiones 18 y 20: `RequiredContexts::mvp()` = openid `[client-registry]`, SSF `[]` (el SSF respondía 200 `{}`; superado por la decisión 23: 404); `KeyOperationError::SigningDisabledByLimit` separada de `NoActiveKey` (`SignPayload` consulta la auditoría solo cuando ya rechaza: último `disabled_by_limit` posterior a la última activación).
- Programador: `application/{rotation_policy,rotation_scheduler,key_factory}.rs` (plazos fijos en código con el `Clock` inyectado; transiciones con `FOR UPDATE` al mutar, `LostRace` sin fallo ni duplicado; backoff 1 min → 1 h en memoria por instancia; modo degradado sin acciones); tarea tokio en `infrastructure/scheduler.rs` (sondeo `POLL_INTERVAL` = 60 s, intervalo inyectable, apagado ordenado con `SchedulerHandle::shutdown`); cableado: `KeyManagement::spawn_rotation_scheduler` lo llama `serve` y se apaga al terminar el servidor. Se añadió la feature `time` de `tokio`.
- API admin: puerto `application/ports/admin_authenticator.rs` (+ `AdminAuthError::InsufficientUserAuthentication` modelado), adaptador `infrastructure/admin_auth` (token estático; actor `static-admin-token`; nunca produce 403 ni `insufficient_user_authentication`: desviación de FR-039), casos de uso `AdminKeyQueries`, `RotateAlgorithm`, `RevokeKey`, error tipado `KeyAdminError`, HTTP `interface/http/{admin,views}.rs` con rutas de la decisión 8 y errores de BR-014.
- Pruebas: +82 (960 → 1042): unitarias de plazos, programador (20), tarea (5), rotación manual (9), revocación (10), autenticador (4), descubrimiento/firma ajustadas; `tests/key_admin_http.rs` (16), `tests/key_rotation.rs` (3, NFR-006 con EdDSA real), `tests/key_storage_contract/scheduler_postgres.rs` (8, instancias concurrentes sobre PostgreSQL real).
- TDD: RED observado en discovery (3 fallos), programador (19 fallos con `tick` vacío), rotación manual (8) y revocación (10) con la implementación vacía; la variante `SigningDisabledByLimit` y la API HTTP se escribieron junto con el código (HTTP comprobado con mutaciones: sin `acr_values`, sin `no-store`, límite de 96 días rompen pruebas).
- `cargo fmt --check` OK; `cargo clippy --all-targets -- -D warnings` OK; `cargo test` 1042 pasan, 0 fallan, con y sin `TEST_DATABASE_URL` (PostgreSQL `postgres:17` efímero, ya eliminado); `grep sea_orm` fuera de `infrastructure` y `grep unsafe` vacíos; sin `unwrap/expect/panic` nuevos en producción.
- Ruta: delegado (trigger: escritor, 2+ archivos no triviales).
- Espejo Engram: PENDIENTE.

### Decisiones menores de T-03

1. Un algoritmo sin ninguna clave no lo toca el programador (lo genera el arranque, FR-003).
2. Una siguiente publicada se activa 24 h después de publicada (FR-015); no se exige además que la activa tenga 90 días (confirmado en la decisión 22).
3. El límite de 97 días tiene prioridad: la activa pasa a retirada con `disabled_by_limit` y, en el mismo sondeo, se restablece (activando la siguiente publicada o generando una nueva) si no hay espera de reintento.
4. Cada intento fallido de generar o activar guarda un evento `rotation_failed` con el `kid` de la activa (o de la siguiente, o de la más reciente); si tampoco se puede guardar el evento se registra por stderr.
5. Modo degradado: el programador ni siquiera arranca la tarea; la API de administración consulta, pero rotar o revocar una activa/siguiente da 503 `temporarily_unavailable`; revocar una retirada (no genera nada) se permite.
6. Actor del administrador con el token estático: `static-admin-token`. Los eventos generados por la revocación (descarte, generación, activación) llevan el actor administrador.
7. Respuestas: rotar → 201 `{"key": …}`; revocar → 200 `{"revoked", "discarded"?, "replacement"?}`; consultas → 200 `{"keys": […]}` y `{"events": […]}`; fechas en segundos Unix (como `client-registry`); `no-store` solo en las respuestas de administración.
8. `kid` mal formado en la revocación → 404 `not_found`.

## Evidencia T-04 (2026-12-09)

- Decisión 23: `DiscoveryError::NotConfigured` (documento SSF sin ningún campo aportado) => 404 `{error:"not_found", error_description}` (`discovery.rs`, `interface/http/error.rs`); pruebas actualizadas (`tests/key_http.rs`, unitarias).
- Módulo transversal `src/outbox/` (sin ORM ni tablas): `EventId` (UUID v4), `NewOutboxMessage`/`OutboxMessage` (versión de contrato), puertos `OutboxWriter`, `OutboxStore`, `RelayBatch`, `OutboxSubscriber` (+ `SubscriberError::{Transient,Permanent}`, idempotencia documentada en el puerto), `SubscriberRegistry` estático por tipo, `OutboxRelay::poll_once`, `spawn_relay`/`RelayHandle::shutdown`, `MemoryOutbox`. Cada contexto implementa `OutboxWriter` y `OutboxStore` sobre sus tablas.
- key-management: `Transaction::outbox()`; `application/published_events.rs` (`record_audit`: auditoría + outbox en la misma transacción solo para `key_revoked`, `rotation_failed`, `disabled_by_limit`; payload tipo/kid/alg/occurred_at/actor, `schema_version` 1, agregado `key`/`kid`); casos de uso (revocación, programador, rotación, arranque) usan `record_audit`; `rotation_failed` ahora va en una sola transacción con su auditoría y su evento. Migración `m20261209_000003_outbox` (`outbox`, `outbox_confirmations`, `outbox_failed_events`; sin FK entre esquemas); `PostgresOutboxStore` con `FOR UPDATE OF o SKIP LOCKED` solo en el lote del relay; cableado en `app.rs` (`KeyManagementAdapters.outbox/subscribers`, registro vacío; `spawn_outbox_relay` en `serve`, apagado tras el programador).
- TDD: RED observado: relay 14 fallos con `poll_once = todo!()`; `published_events` 3 fallos antes de conectar los casos de uso. Contrato memoria vs PostgreSQL (`tests/key_storage_contract/outbox_contract.rs`, 9+2) y solo PostgreSQL (`outbox_postgres.rs`: atomicidad en ambos sentidos, sin FK a otros esquemas, `event_id` único/UUID, cascada de confirmaciones, supervivencia a reinicio, dos relays sin pérdida ni desorden).
- `cargo fmt --check` OK; `cargo clippy --all-targets -- -D warnings` OK; `cargo test` 1094 pasan, 0 fallan, con y sin `TEST_DATABASE_URL` (PostgreSQL `postgres:17` efímero, eliminado); `grep sea_orm` fuera de `infrastructure` vacío; `grep unsafe` vacío.
- Ruta: delegado. Espejo Engram: PENDIENTE.

## Evidencia T-05 (2026-12-09)

- Cabeceras FR-043 en `client-registry`: capa `security_headers` en `client_registry/interface/http/router.rs` (HSTS, `nosniff`, `Referrer-Policy: no-referrer`, `frame-ancestors 'none'`) sobre todas las respuestas; `no-store`/`Pragma` intactos. Valores en `shared_kernel/security_headers.rs` (solo constantes, sin axum); la capa axum queda en cada `interface`.
- TDD: RED observado (`tests/http_security.rs::fr043_every_client_registry_response_carries_the_common_security_headers`: HSTS ausente) y GREEN tras la capa; cubre 201, 200, 400, 401, 404, 405 y 413 (no se fuerza un 5xx: la capa es uniforme). Además `tests/key_http.rs::the_full_app_serves_both_contexts` comprueba el router combinado (rutas de ambos contextos, 404 y 405).
- Docs: `apps/identity-provider/README.md` (sección `key-management`, DDL del rol, variables, rutas públicas y admin, programador, outbox, SSF 404, auth provisional y FR-039, cabeceras) y `.env.example`.
- SPEC `key-management` v0.9.0 (ver registro de cambios): ADR-004 «Aceptado» (6 citas en la SPEC + US-015; el historial 0.8.0 conserva «Propuesto» por ser histórico), FR-019 sin «lo que ocurra más tarde», arista del diagrama, desviación de FR-039 (sección 16 y nota en FR-039).
- `cargo fmt --check` OK; `cargo clippy --all-targets -- -D warnings` OK; `cargo test --no-fail-fast` 1095 pasan, 0 fallan, con y sin `TEST_DATABASE_URL` (`postgres:17` efímero, eliminado); `grep sea_orm` fuera de `infrastructure` y `grep unsafe` vacíos.
- Ruta: delegado. Espejo Engram: PENDIENTE.

## Resumen de verificación final (2026-12-09)

`cargo fmt --check` OK; `cargo clippy --all-targets -- -D warnings` OK; `cargo test --no-fail-fast` 1095 pasan, 0 fallan (con `postgres:17` efímero según los escritores; sin `TEST_DATABASE_URL` verificado por el coordinador); `grep sea_orm` fuera de `infrastructure` y `grep unsafe` vacíos.

## Siguiente paso

Revisión humana de T-01..T-05 (commit `0ade644`). Después, a elección del usuario: US-015 y US-014.
