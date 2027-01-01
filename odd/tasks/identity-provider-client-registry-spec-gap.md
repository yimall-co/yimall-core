# Feature: cerrar la brecha de `client-registry` con su SPEC v0.10.2

Lleva el código de `client-registry` (implementado contra la SPEC v0.3.1) a la v0.10.2 antes de empezar `consent-and-grants`. Ubicación: `apps/identity-provider/`. Rama `chore/audit-002`, **sin commits** (regla del proyecto: `CLAUDE.md`); entrega `ask-on-risk`.
Runner: `cargo test` en `apps/identity-provider` con `TEST_DATABASE_URL` hacia un PostgreSQL 17 efímero; `cargo fmt --check`; `cargo clippy --all-targets -- -D warnings`.
Espejo Engram: `odd/identity-provider-client-registry-spec-gap/tasks` — **PENDIENTE** (sin herramienta de memoria en la sesión).

## Specs

Fuente normativa: `docs/brain/identity-provider/client-registry/SPEC.md` v0.10.2 y las historias US-007, US-015 a US-019, US-023 y US-024.

- **S1 (FR-093, FR-051).** «Cuando un cliente confidencial registre un valor `http` absoluto en `post_logout_redirect_uris`, el registro deberá aceptarlo.» Un cliente público sigue limitado a `https` o esquemas alternativos: 400 `invalid_client_metadata`.
- **S2 (BR-022, FR-070, FR-078, FR-079, FR-084, FR-094).** «La API de administración rechaza con un cuerpo JSON `{error, error_description}`»: 401 `unauthenticated`; 403 `forbidden`; 400 `invalid_request`; 404 `not_found`; 409 `invalid_state_transition` (cliente revocado o transición inexistente) o `client_has_no_secret` (rotar con método `none` o `private_key_jwt`). Los errores de `/register` (RFC 7591/7592) no cambian.
- **S3 (FR-096).** «Si el access token es válido y su cuenta es administradora activa, pero su `acr` no es `mfa`, entonces el registro deberá responder con código 401 y el error `insufficient_user_authentication`, también en `WWW-Authenticate` con `acr_values="mfa"`, sin ejecutar la operación.» Una cuenta autenticada que no es administradora: 403 `forbidden` (FR-070).
- **S4 (FR-102, BR-023).** «Cuando el registro guarde un evento de auditoría de suspensión, reactivación, revocación, promoción, degradación, eliminación o rotación de `client_secret`, deberá publicarlo en el `EventBus` con Transactional Outbox, en la misma transacción que la auditoría local y con un identificador del evento de origen único.» Ningún otro evento se publica.
- **S5 (FR-103).** «Cuando un cliente se suspenda, se reactive, pase a revocado por el administrador o se elimine, el registro deberá hacer llegar el aviso a `audit-and-security` con el `client_id` mediante el evento publicado por FR-102.» La eliminación por el propio cliente cuenta como eliminación.
- **S6 (FR-104, FR-105, BR-024, BR-005).** Mientras la IP esté bloqueada, `POST /register` responde 429 con `Retry-After` igual a los segundos restantes, sin procesar la petición; si la consulta no responde en 2 segundos o falla, atiende la petición y registra el fallo. El límite propio de 5 registros por hora se conserva.
- **S7 (FR-097, FR-098, FR-099).** Aviso a `consent-and-grants` de la revocación (del administrador o por eliminación propia) con el `client_id`, y del cambio de nivel con el `client_id` y el nivel nuevo; «deberá reintentarlo a 1 segundo y duplicar el intervalo hasta un máximo de 5 minutos, sin límite de intentos, hasta que lo confirme».

Fuera de alcance: el contexto `consent-and-grants`; las preguntas abiertas de la SPEC (OQ-031 a OQ-034); las historias `draft` US-002, US-004, US-005, US-008, US-012, US-013, US-018 y US-022 (su re-aprobación es del usuario).

### ADR aplicables y cómo se cumplen

| ADR | Cumplimiento en esta feature |
| --- | --- |
| [ADR-001](../../docs/adr/ADR-001-use-rust-for-backend-services.md) | Rust sin `unsafe`; `rustfmt` y `clippy -D warnings` limpios |
| [ADR-002](../../docs/adr/ADR-002-use-shared-postgresql-with-schema-isolation-and-cqrs-evolution.md) | Las tablas nuevas viven en `idp_client_registry`; sin `FOREIGN KEY`, vistas ni `JOIN` entre esquemas; consultas sin `FOR UPDATE` |
| [ADR-003](../../docs/adr/ADR-003-use-seaorm-in-rust-backend-services.md) | Migración `sea-orm-migration` propia del contexto; `sea_orm` solo en `infrastructure` |
| [ADR-004](../../docs/adr/ADR-004-use-transactional-outbox-with-in-process-relay-for-guaranteed-integration.md) | Outbox en el esquema propio, insertado en la transacción del agregado y la auditoría; relay en el proceso; suscriptores estáticos por tipo; campo de versión; orden por agregado; eventos fallidos aparte |
| [ADR-005](../../docs/adr/ADR-005-access-postgresql-tables-through-seaorm-entities.md) | Entidad SeaORM por cada tabla nueva; sin SQL a mano en los adaptadores (las migraciones quedan fuera de su alcance) |

El Identity Provider no tiene ADR propias todavía (`docs/adr/identity-provider/README.md`).

## Tasks

| ID | Tarea | Specs | Ruta | Estado | Evidencia |
| --- | --- | --- | --- | --- | --- |
| T-01 | Aceptar `http` en `post_logout_redirect_uris` de clientes confidenciales | S1 | inline | hecha | RED y GREEN de `fr093_http_post_logout_uris_are_accepted_only_for_confidential_clients` (dominio) y `fr093_http_post_logout_for_a_confidential_client_is_accepted` |
| T-02 | Errores de administración de BR-022 | S2 | inline | hecha | RED (7 en `http_errors`, 1 en `http_app`) y GREEN; `application/admin_error.rs` |
| T-03 | Outbox del contexto (puerto, memoria, PostgreSQL, migración, eventos publicados) | S4 | inline | hecha | RED (2) y GREEN de `tests/client_registry_outbox.rs`; contrato del outbox en memoria y PostgreSQL en `tests/storage_contract/outbox_*.rs`; migración `m20261230_000005` |
| T-04 | Relay en `serve`; copia central y ciclo de vida del stream en `audit-and-security` | S4, S5 | inline | hecha | RED y GREEN de `the_lifecycle_of_a_client_reaches_audit_and_security_*` (`tests/authz_app.rs`, memoria y PostgreSQL) |
| T-05 | IP bloqueada en `POST /register` | S6 | inline | hecha | RED (201) y GREEN (429) de `a_blocked_ip_cannot_register_a_client`; el fallo abierto y el tiempo límite son del guard ya probado de `audit-and-security` |
| T-06 | Avisos a `consent-and-grants` (puerto y suscriptor) | S7 | inline | hecha | `tests/client_registry_consent_notices.rs` (RED: no compilaba, sin comportamiento previo); reintentos 1 s → 300 s comprobados |
| T-07 | Administrador con access token real y 401 de RFC 9470 | S3 | inline | hecha | RED (401) y GREEN de `an_access_token_identifies_who_operates_the_client_registry`; `the_client_registry_recognises_the_administrator` (`tests/authz_admin.rs`, memoria y PostgreSQL) |
| T-08 | Documentación, suite completa y verificador independiente | S1 a S7 | inline + verificador | hecha | Suite con PostgreSQL: 3333 pasan, 0 fallan (89 binarios; base: 3292); doc-tests, `clippy -D warnings` y `fmt --check` limpios. Verificador independiente: sin bloqueantes (L5) |

Ruta: inline, sin escritores delegados; las tareas comparten archivos (`app.rs`, transacción, errores), así que no son paralelizables. Riesgo: ítem 2 (autenticación del administrador y bloqueo de IP) e ítem 3 (cambian códigos de error de una API pública) → un verificador independiente al cierre.

## Log

- **L1 (2026-12-30, usuario, literal):** «Sí, apruebo US-023 y US-024, cierra la brecha»
- **L2 (2026-12-30):** US-023 y US-024 pasan a `ready`.
- **L3 (2026-12-30), decisiones y supuestos** (a revisar por el usuario):
	- **D-1.** El token estático `IDP_ADMIN_TOKEN` se conserva junto al access token real. La SPEC solo describe el access token, pero todavía no hay forma de crear la primera cuenta administradora por los flujos: retirarlo dejaría la API inutilizable. Sin `authorization` habilitado solo cuenta el token estático. **Resuelto el 2027-01-01** en `identity-provider-administrator.md`: con `authorization` habilitado, el token estático no autentica.
	- **D-2.** Rotar el secreto de un cliente suspendido o revocado, y revocar un initial access token usado, revocado o expirado, responden 409 `invalid_state_transition`: BR-022 no los nombra (OQ-032 sigue abierta) y es el código de conflicto de estado de la tabla. Un cliente sin secreto responde `client_has_no_secret` en cualquier estado (FR-084 no lo condiciona).
	- **D-3.** Los avisos de US-023 usan el outbox del contexto como almacenamiento duradero y su relay como reintento (misma política de FR-099): un suscriptor llama de forma síncrona al puerto de `consent-and-grants`. ADR-004 deja como están los avisos síncronos de los SPEC; la llamada y sus reintentos son los de FR-099. Consecuencia: si `consent-and-grants` no responde, los eventos posteriores **del mismo cliente** esperan.
	- **D-4.** `consent-and-grants` no existe: el suscriptor de US-023 queda probado pero sin registrar en `serve`. No se pierde nada: no hay concesiones guardadas. **Resuelto el 2026-12-30:** registrado en `serve` al construir `consent-and-grants`, con un límite de 10 s por aviso. La retención que describe D-3 sigue vigente.
	- **D-5.** `EventPublisher` (publicación en memoria tras confirmar) se conserva para los hechos que no viajan por el outbox; retirarlo es otro cambio.
- **L4 (2026-12-30), más decisiones** (a revisar por el usuario):
	- **D-6.** La comprobación «administrador con `mfa`» se extrajo de `TokenAdministration` a `AdministratorAuthentication` (`authorization`), sin cambiar su comportamiento; `client-registry` la usa por ACL (`infrastructure/authorization_acl.rs`). Con el token estático no se consulta `authorization`.
	- **D-7.** El access token debe estar dirigido al propio Identity Provider (contiene el `issuer` en su audiencia), igual que en `/admin/tokens`.
	- **D-8.** `authorization` no se suscribe a los avisos nuevos: sigue con su consulta y barrido (D-05 de ese contexto).
- **L5 (2026-12-30), verificador independiente:** S1 a S6 cumplen; S7 parcial (D-4: el aviso no se registra en `serve`). ADR-001 a ADR-005 cumplen.
	- **Corregido:** desde una IP bloqueada, otro método sobre `/register` respondía 429 en vez de 405 (RED y GREEN en `a_blocked_ip_cannot_register_a_client`); comentario desactualizado en `app.rs`.
	- **Decisión del usuario, D-7:** el access token de un administrador con `mfa` sirve sea cual sea el cliente que lo obtuvo; un XSS en otra aplicación propia donde ese administrador inició sesión permitiría operar el registro. La SPEC no pide un scope ni un cliente concretos.
	- **Decisión del usuario, D-1:** el token estático sigue sin exigir `mfa`.
	- **Antes de registrar el aviso de D-4 (al construir `consent-and-grants`):** precisa D-3. Un aviso sin confirmar retiene los eventos posteriores del mismo cliente para todos los suscriptores, así que una suspensión no pausaría su stream (FR-103) hasta que `consent-and-grants` confirme. Además, el adaptador debe limitar la espera de cada llamada.
	- **Huecos de prueba:** `serve` no se ejecuta en pruebas (`authz_app` replica su cableado); el caso positivo del administrador con `mfa` se prueba en el ACL, no por HTTP.
	- **Intermitente ajeno:** `authn_session_lifecycle postgres::the_cleanup_delivers_the_pending_notices_of_other_closings` falló una vez con la máquina cargada y pasó en las repeticiones.
