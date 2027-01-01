# Feature: identity-provider · administrador real (US-017 y US-018) y aprobación de historias

- **Objetivo:** aprobar las historias ya implementadas y permitir que el Identity Provider lo opere una cuenta administradora real con `mfa`, sin el token estático.
- **Rama y entrega:** `feat/oidc-ui`, **sin commits** (`AGENTS.md`: todo cambio lo revisa y confirma una persona). Estrategia `ask-on-risk`.
- **Pruebas:** `cargo test` en `apps/identity-provider` con `TEST_DATABASE_URL` hacia el servicio `postgres-test` del compose. Espejo Engram: **PENDIENTE** (herramientas no disponibles en la sesión).

## Specs

Fuente normativa: SPEC de `identity-and-accounts` v0.10.0, US-017 y US-018. Ante una diferencia manda la SPEC; no se cambia ningún requisito.

- **S1 (FR-065, BR-022).** «Cuando se despliega el Identity Provider sin ningún administrador, el servicio de cuentas deberá permitir al operador de despliegue definir el primero.» Solo se nombra a una cuenta activa.
- **S2 (FR-066, FR-103).** «Cuando el administrador otorga o retira el rol `admin` a otra cuenta activa, el servicio de cuentas deberá aplicarlo.» A una cuenta que no está activa: 409 `invalid_state_transition`, sin cambiarla.
- **S3 (FR-067, FR-068, FR-104, BR-023).** Retirarse el rol a sí mismo o dejar al Identity Provider sin administradores activos: 409 `conflict`. «Retiro mutuo simultáneo»: «solo se aplica una operación», «la otra recibe 409 con el error "conflict"», «queda un administrador activo». Una cuenta no activa con el rol no cuenta.
- **S4 (FR-091, FR-092, BR-030).** Datos mal formados: 400 `invalid_request`. Cuenta inexistente o borrada: 404 `not_found`.
- **S5 (FR-073, FR-107, BR-033).** El cambio de rol se audita y se publica por el outbox en la misma transacción.
- **S6 (FR-062 a FR-064, FR-090; FR-070 y FR-096 de `client-registry`; FR-036 y FR-039 de `key-management`; FR-008 y FR-083 de `audit-and-security`; FR-088 y FR-102 de `authentication`).** Las API de administración exigen un access token de una cuenta administradora activa con `acr` `mfa`: 401 `unauthenticated`, 401 `insufficient_user_authentication` (RFC 9470) o 403 `forbidden`.
- **S7.** Aprobar las historias ya implementadas que ninguna pregunta abierta bloquea.

### ADR aplicables

| ADR | Cómo se cumple |
| --- | --- |
| [ADR-001](../../docs/adr/ADR-001-use-rust-for-backend-services.md) | Rust sin `unsafe`; `rustfmt` y `clippy -D warnings` limpios |
| [ADR-002](../../docs/adr/ADR-002-use-shared-postgresql-with-schema-isolation-and-cqrs-evolution.md) | Todo en `idp_identity_and_accounts`; los demás contextos preguntan por ACL; lecturas sin `FOR UPDATE` |
| [ADR-003](../../docs/adr/ADR-003-use-seaorm-in-rust-backend-services.md) | `sea_orm` solo en `infrastructure`; migración propia del contexto |
| [ADR-004](../../docs/adr/ADR-004-use-transactional-outbox-with-in-process-relay-for-guaranteed-integration.md) | El evento de rol va al outbox en la transacción del cambio y de la auditoría |
| [ADR-005](../../docs/adr/ADR-005-access-postgresql-tables-through-seaorm-entities.md) | Consultas con la entidad `account`; el candado consultivo reutiliza el SQL ya justificado |

No hay ADR propias del Identity Provider.

## Tasks

| ID | Tarea | Specs | Ruta | Estado |
| --- | --- | --- | --- | --- |
| T-01 | Contrastar y aprobar historias | S7 | inline | hecha |
| T-02 | Dominio, caso de uso y persistencia del rol | S2, S3, S5 | inline | hecha |
| T-03 | API `PUT` y `DELETE /admin/accounts/{sub}/admin-role` | S2, S3, S4 | inline | hecha |
| T-04 | Comando del operador para el primer administrador | S1 | inline | hecha |
| T-05 | Access token real en los cinco contextos; retirar el token estático con `authorization` habilitado | S6 | inline | hecha |
| T-06 | Documentación, suite completa y verificador independiente | todas | inline + verificador | hecha |

Riesgo: ítem 2 (autenticación y permisos de administración) e ítem 3 (`IDP_ADMIN_TOKEN` deja de valer con `authorization` habilitado).

## Decisiones (revisar)

- **D-1. Primer administrador por línea de comandos:** `identity-provider grant-first-admin <correo>`. La SPEC deja el mecanismo al diseño. Se descarta una variable de entorno porque quedaría puesta después de usarla. Solo actúa si **ninguna** cuenta tiene el rol, y la cuenta debe estar activa.
- **D-2. Token estático:** con `authorization` habilitado, `IDP_ADMIN_TOKEN` no autentica en ninguna API. Sin `authorization` no puede haber access tokens: el token estático sigue valiendo solo para la puesta en marcha (registrar el resource server que habilita `authorization`).
- **D-3. Rutas** `PUT` y `DELETE /admin/accounts/{sub}/admin-role`, 204. Repetir una operación ya aplicada responde 204 sin evento.
- **D-4. Retirar el rol a una cuenta no activa** responde 409 `invalid_state_transition`: FR-066 solo nombra cuentas activas y FR-104 manda conservar el rol.
- **D-5. Literales de auditoría** `admin_role_granted` y `admin_role_revoked`; el comando del operador actúa como `system`.

## Log

- **L1 (2027-01-01, usuario, literal):** «Primero, vamos a alinear y aprobar las historias de usuario ya implementadas, esa es la tarea principal. La documentacion debe quedar al margen ya que es la fuente de la verdad. Seguidamente, vamos a iniciar con el orden recomendado. Actua como senior backend en RUst y realiza las implementaciones y correciones adecuadas.»
- **L2 (2027-01-01), interpretación:** «al margen» se entiende como no cambiar el contenido normativo. En las historias solo cambia el estado y la casilla de aprobación; en los SPEC, la versión, la fecha y el historial.
- **L3 (2027-01-01), T-01:** pasan a `ready` 16 historias: `authentication` US-019; `authorization` US-006, US-015, US-021, US-022, US-024 y US-025; `client-registry` US-002, US-004, US-005, US-008, US-012, US-018 y US-025; `consent-and-grants` US-013; `key-management` US-015. Contraste por escenario contra pruebas y código, no aserción por aserción.
	- **Siguen en `draft` por una pregunta abierta:** `authentication` US-009 (OQ-002), US-012, US-013, US-014 y US-020 (OQ-005); `authorization` US-011 (OQ-002) y US-017 (OQ-004); `client-registry` US-013 (OQ-007) y US-022 (OQ-013, OQ-019); `consent-and-grants` US-012 (OQ-001).
	- **Siguen en `draft` por no estar implementadas del todo:** `identity-and-accounts` US-014 y US-025 (faltan los eventos de cambio de correo, baja de factor y estado).
- **L4 (2027-01-01), T-02 a T-05:** RED **no observado** en `tests/identity_admin_role.rs`, salvo el caso de L5: las pruebas se escribieron antes, pero no se ejecutaron hasta tener el código. `tests/authz_app.rs` opera ahora con una administradora que inicia sesión con `mfa` y comprueba una ruta de administración por contexto.
- **L5 (2027-01-01), verificador independiente (solo lectura):** S1 a S7 cumplen, sin bloqueos.
	- **Corregido:** quien perdía el rol mientras su petición esperaba el candado podía recuperarlo. Ahora se vuelve a mirar dentro de la transacción: 403. RED (204) y GREEN en `an_administrator_that_lost_the_role_changes_nothing`. El verificador no revisó esta corrección.
	- **Para US-010:** `has_administrator` cuenta cuentas en cualquier estado: la eliminación de datos debe quitar el rol (BR-023).
	- **Riesgo operativo:** sin token estático, un administrador cuya IP esté bloqueada no puede iniciar sesión para desbloquearla.
- **L6 (2027-01-01), cierre:** suite completa con PostgreSQL 19, 93 binarios: 3490 superadas, 0 fallidas, 1 ignorada (medición de rendimiento). `clippy -D warnings` y `fmt --check`, limpios. `grant-first-admin` ejecutado contra la base desechable.
	- **Sin probar:** `serve()` con TLS real y el comando dentro del contenedor.
	- **Escenarios de US-018 pendientes de otras historias:** FR-104 (desactivar y reactivar, borrar y cancelar) y FR-068 (desactivarse o borrarse), con US-021 y US-009.
	- **Siguiente paso:** ciclo de vida de la cuenta (US-014, US-021, US-009 y US-010, y US-008 de `authentication`).
