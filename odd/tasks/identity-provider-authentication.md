# Feature: identity-provider · authentication (implementación, primer corte)

| Campo | Valor |
| --- | --- |
| Ubicación | `odd/tasks/identity-provider-authentication.md` |
| Estado | Primer corte implementado: T-01..T-12 (incl. T-10a/b) hechas, verificadas y en el repositorio (`5eaff10`, 2026-12-23); revisión humana sin registrar |
| Espejo Engram | `odd/identity-provider-authentication/tasks` (PENDIENTE: herramientas Engram no disponibles al crear el documento) |
| Regla del proyecto | **No hacer commits** (`CLAUDE.md`): el usuario revisa y commitea |
| Flujo | Spec-First & ADR → ODD → TDD |
| ADR aplicables | ADR-001, ADR-002, ADR-003, ADR-004 (Aceptado). No hay IDP-ADR; sesiones, cookies, MFA y contraseñas se rigen solo por la SPEC |
| Fuente | `docs/brain/identity-provider/authentication/SPEC.md` v0.10.2 y sus 20 US. Documentación previa: `odd/tasks/identity-provider-authentication-spec.md` |

## Objetivo

Implementar el primer corte del contexto `authentication` (esquema `idp_authentication`) con el patrón de `src/identity_and_accounts`: capas `domain` / `application` / `infrastructure` / `interface`, adaptadores memoria y PostgreSQL (SeaORM solo en `infrastructure`), contract tests y cableado en `src/app.rs`. Consume `VerifyCredentials`, `VerifyTotp`, `UseBackupCode`, los casos de uso de factores y `QueryAccount` de `identity_and_accounts`, y publica sus eventos por outbox hacia `audit-and-security` (FR-106, BR-034, ADR-004).

## Estado de partida (mapa del 2026-12-14)

- No existe código de `authentication`; `OriginContext::Authentication` ya existe en `audit_and_security` con la lista de literales vacía.
- `authorization` y `consent-and-grants` no existen: sus contratos se modelan como puertos sintéticos.
- OQ abiertas: solo OQ-002 (lista local de contraseñas filtradas, bloquea solo el contenido de FR-065) y OQ-005 (device flow, bloquea US-012 y las partes de dispositivo de US-013, 014 y 020).
- Identity no tiene búsqueda por correo ni establecimiento de contraseña nueva; sí `VerifyCredentials`, factores y `QueryAccount`.
- `reject_blocked_ip` devuelve 429 JSON; la SPEC (FR-107) pide la pantalla de bloqueo de FR-071 en HTML.

## Decisiones del usuario (2026-12-14)

1. **Alcance del primer corte:** núcleo **más recuperación y notificaciones**: US-001, 002, 003, 004, 005, 006, 007, 010, 011, 015, 016 y 009 (con US-013/020 en lo no ligado a dispositivo, ver nota de alcance). Fuera: US-008, 017, 018 (requieren estado de cuenta y términos en identity), US-012 (OQ-005), US-019 (borrador) y las partes de dispositivo de US-013, 014 y 020.
2. **`authorization`:** puertos sintéticos `PendingAuthorizationRequest` y `AuthorizationResultSink` definidos en `authentication/application`, con adaptador en memoria. Contrato provisional que se valida cuando exista `authorization`.
3. **Fallos de credenciales:** authentication **no republica** `credentials_rejected`/`totp_rejected`; siguen saliendo solo de identity (origen `identity-and-accounts`), que ya cuenta el selector de audit. Authentication publica únicamente eventos propios. No se toca el selector de audit.
4. **Interfaz:** API JSON bajo `/authn` con cookie de sesión `__Host-` (HttpOnly, Secure, SameSite=Lax). Las pantallas HTML (BR-021) quedan para una tarea posterior, fuera de este corte.
5. **Identity se amplía:** nuevos casos de uso `FindAccountByEmail` y `SetPassword` en `identity_and_accounts` (política de contraseña, lista filtrada, auditoría propia) y un puerto ACL en authentication que los consume con tipos propios.
6. **Contraseñas filtradas en recuperación (FR-065):** puerto HIBP con **adaptador real** (k-anonimato, timeout de 2 s, respaldo en la lista local de identity). OQ-002 sigue abierta (contenido de la lista local).
7. **CSRF (NFR-011):** token aleatorio ligado a la sesión o a la cookie previa al login, exigido en la cabecera `X-CSRF-Token` en toda petición que cambie estado, más verificación de `Origin`.
8. **Literales de eventos:** snake_case sustantivo_participio (p. ej. `session_created`, `session_closed`, `login_blocked`, `password_reset_requested`); se registran en `documented_event_types`, `SignalRules` y `DetectionRules` al implementar cada US.

9. **Navegador (BR-007, FR-074; ronda T-01, 2026-12-14):** una única cookie persistente `__Host-` de navegador (90 días, solo su hash en BD) agrupa las sesiones (límite de 5) y marca «navegador conocido». La cookie de sesión es distinta y rota al reautenticar.
10. **Reautenticación (FR-047):** se conserva el `sid` y la vida absoluta original (`created_at` no se reinicia); «recordarme» puede cambiar al reautenticar y se recalculan los límites de inactividad.
11. **Cierre por límite de sesiones (FR-050):** causa `logout`; no se agrega una sexta causa.

12. **Cookie SSO (ronda T-02, 2026-12-15):** una cookie de sesión **por ranura** `__Host-idp_session_<n>` (hasta 5, una por sesión abierta). La cookie de navegador `__Host-idp_browser` (decisión 9) se conserva solo para agrupar el límite de 5 y para «navegador conocido»; deja de ser credencial SSO. Reabre T-02 (corrección T-02b).
13. **Bloqueo (BR-011):** se aceptan los tres bordes del escritor: el fallo 10 responde 401 y el bloqueo rige desde el siguiente intento; un éxito no reinicia contadores; un fallo de exactamente 300 s ya no cuenta.
14. **Contrato JSON `/authn`:** se ratifican como **provisionales** las acciones (`return_to_authorization`, `login`, `select_account`, `second_factor`, `factor_enrollment`, `self_registration`) y los códigos de error (`csrf_invalid`, `invalid_credentials`, `account_disabled`, `too_many_attempts`, `session_limit_reached`, `not_found`, `temporarily_unavailable`, `invalid_request`).

15. **Enrolamiento TOTP (ronda T-03, 2026-12-15):** se mantiene la variante implementada: identity genera y guarda el secreto pendiente (`EnrollTotp`/`ConfirmTotp`) y authentication solo confirma. **Desviación documentada de la SPEC** (FR-041, FR-042, BR-009: authentication genera el secreto e identity lo guarda con `StoreTotpFactor`); a reflejar en la SPEC o en una ADR si se quiere cerrar.
16. **Step-up FR-092:** se implementa con **cookie rotada**: operación de dominio que sube `acr`/`amr` a `mfa` conservando `sid`, `created_at` y `auth_time`, y rota la cookie de la ranura.
17. **Asignación de ranura:** una ranura se considera ocupada también si el navegador presenta una cookie de esa ranura que abre una sesión válida, aunque falte la cookie de navegador (corrige la duda 1 de T-02b).

18. **Elegibilidad de recuperación (ronda T-05, 2026-12-15):** solo cuentas `Active` pueden restablecer su contraseña o recibir código; el resto (pendiente, borrada, desactivada, en borrado) es `NotRecoverable` hacia fuera (FR-059, sin enumeración). Se mantiene `AccountState::can_recover_password`.
19. **Auditoría de la búsqueda por correo (FR-038):** no se audita; el rastro de un intento de recuperación lo da authentication (códigos enviados, intentos).

20. **Ruta de la consulta administrativa de auditoría (FR-087, ronda T-06, 2026-12-15):** `GET /admin/authn/audit-events` (mismo patrón que `/admin/accounts/audit-events`; sin colisión con `/admin/audit-events`, `/admin/security-audit-events`).
21. **HIBP (FR-065):** opcional por variable de entorno `IDP_AUTHN_HIBP_URL` (https). Si no está definida, no se consulta a ningún tercero y se usa solo la lista local de identity; nada sale de la red sin activación explícita del operador.

### Patrones heredados de identity (no preguntados de nuevo; el usuario puede corregirlos)

- Auth de administrador: `IDP_ADMIN_TOKEN` tras un puerto `AdminAuthenticator` propio del contexto (desviación documentada del rol admin más `acr`).
- Correo: puerto `EmailSender` propio de authentication con adaptador de desarrollo (sin SMTP real).
- IP del cliente: socket (`ConnectInfo`, sin `X-Forwarded-For`); `RequestContext` opcional por caso de uso.
- Contadores y bloqueo: persistentes en PostgreSQL en el esquema del contexto.

### Nota de alcance a confirmar

La auditoría local, el outbox y los eventos hacia `audit-and-security` (FR-106, BR-034) son obligatorios y entran en el corte. La consulta administrativa de auditoría (FR-087, parte no ligada a dispositivo de US-013) se incluye en la tarea de cierre salvo que el usuario indique lo contrario.

## Ambigüedades de la SPEC no resueltas (no se infieren; se anotan)

Si una tarea las toca, el escritor devuelve la duda al padre; no decide.

- Contrato de `authorization` (FR-001, FR-003, FR-052/053): BR-019 solo dice «redirigir con un id opaco»; los puertos de la decisión 2 son provisionales.
- Consulta de «sesión válida para `sub`» (FR-105, US-019): fuera del corte.
- Literales de eventos de authentication: la SPEC no los fija (decisión 8).
- Selector de fallos de inicio de sesión de audit con un solo origen (decisión 3 la esquiva, no la resuelve).
- `reject_blocked_ip` responde JSON 429; FR-107 pide pantalla HTML (queda con la interfaz HTML).
- Infraestructura no fijada por ADR: cookie y CSRF, HIBP (configuración, SSRF), SMTP real.

## Tareas

| ID | Tarea | US | Ruta | Estado |
| --- | --- | --- | --- | --- |
| T-01 | Fundación: esqueleto del contexto, `lib.rs`, esquema `idp_authentication`, migrador, UoW memoria y PostgreSQL, `Clock`, `AdminAuthenticator`, `EmailSender`, `RequestContext`, cabeceras comunes, dominio de `Session` (TTL, límite de 5 por navegador, `acr`/`amr`) y políticas BR-005..008, 011 | 006 (base), 015 | delegado (escritor) | [x] hecha y verificada contra PostgreSQL real; pendiente de revisión humana |
| T-02 | Inicio de sesión: puertos `PendingAuthorizationRequest`/`AuthorizationResultSink` con adaptador en memoria, cuenta y SSO/`prompt`, contraseña con `VerifyCredentials`, cookie de sesión, CSRF y bloqueo por (identificador, IP) | 001, 002, 003, 010 | delegado (escritor) | [x] hecha y verificada contra PostgreSQL real (incluye T-02b); pendiente de revisión humana |
| T-03 | Segundo factor y enrolamiento: TOTP, códigos de respaldo, código por correo, `acr`/`amr` y enrolamiento en sesión | 004, 005 | delegado (escritor) | [x] hecha y verificada contra PostgreSQL real (FR-092 cerrado en T-03b); pendiente de revisión humana |
| T-04 | Ciclo de vida de sesión, cierre de sesión con causa y entrega del resultado de autorización | 006, 007, 016 | delegado (escritor) | [x] hecha y verificada contra PostgreSQL real; pendiente de revisión humana |
| T-05 | Ampliación de identity: `FindAccountByEmail` y `SetPassword` con auditoría y pruebas, y puerto ACL en authentication | 009 (dependencia) | delegado (escritor) | [x] hecha y verificada contra PostgreSQL real; pendiente de revisión humana |
| T-06 | Recuperación de contraseña con HIBP (2 s, respaldo local) y notificaciones | 009, 011 | delegado (escritor) | [x] hecha y verificada contra PostgreSQL real; pendiente de revisión humana |
| T-07a | (parte 1 de T-07) Auditoría propia, outbox y eventos hacia `audit-and-security` (literales de authentication y `password_reset` de identity en `documented_event_types`, `SignalRules`, `DetectionRules`) y consulta administrativa `GET /admin/authn/audit-events` | 013 (parcial), 020 (parcial) | delegado (escritor) | [x] verificada contra PostgreSQL real; mutación ejecutada el 2026-12-16; pendiente de revisión humana |
| T-07b | (parte 2 de T-07) Cableado en `app.rs` (`Authentication`, `build_app_with_authentication`, relay y mantenimiento de sesiones), `reject_blocked_ip` en endpoints de inicio de sesión, variables de entorno, `.env.example`, README y no funcionales | 015, 020 (parcial) | delegado (escritor) | [x] hecha y verificada contra PostgreSQL real; pendiente de revisión humana |

## Verificación exigida por tarea

`cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test` con `TEST_DATABASE_URL` real (de `apps/identity-provider/.env.local`) y con la variable vacía, `grep sea_orm` fuera de `infrastructure`, `grep unsafe`. TDD: RED y GREEN observados cuando haya prueba ejecutable; si no, RED a posteriori por mutación, dicho con honestidad. Un script de mutación debe hacer `touch` de los archivos restaurados.

## Evidencia

### Evidencia T-01 (2026-12-14)

- Ruta: delegado (escritor); trigger: 2+ archivos no triviales.
- Creado: `src/authentication/**` (dominio `Session`, `KnownBrowser`, VOs, `SessionPolicy`, `Acr`/`Amr`; puertos `Clock`, `AdminAuthenticator`, `EmailSender`, `UnitOfWork`, `SessionQueries`; adaptadores memoria y PostgreSQL; 2 migraciones `m20261214_000001/000002`; `build_router()` sin rutas de negocio), `pub mod authentication;` en `src/lib.rs`, `tests/authn_foundation.rs` (5) y `tests/authn_storage_contract*` (contrato de 17 funciones contra memoria y PostgreSQL).
- Verificado por el padre: `cargo fmt --check` OK; `cargo clippy --all-targets -- -D warnings` OK; `cargo test` con PostgreSQL real 2240 pasan / 0 fallan; `grep sea_orm` fuera de `infrastructure` vacío; `grep unsafe` vacío; sin `*.mutbak`; `git status` limitado a las superficies permitidas. No se tocó `Cargo.toml`, `app.rs`, identity ni audit.
- TDD: sin RED previo (pruebas e implementación escritas juntas); RED a posteriori por mutación: 46 mutantes, 46 muertos, 0 sobrevivientes (una primera tanda figuró como sobreviviente por un filtro de `cargo test` mal aplicado y se repitió bien).
- No probado: guarda de `search_path = public` en la primera migración (el pool lo rechaza antes), NFR de rendimiento, TLS, accesibilidad.

#### Dudas de SPEC de T-01 (sin decidir salvo indicación)

1. FR-051/BR-020 dicen que la sesión cerrada se borra, pero el modelo guarda `closed_at` y causa; cuándo se borra la fila cerrada se decide en T-04 junto al aviso a `authorization` (FR-052/053).
2. **BR-007:** la SPEC no dice cómo se agrupan las sesiones de un navegador (el glosario habla de una cookie que las encuentra; la sección 12 dice que la cookie de sesión rota). El escritor asumió una cookie persistente de navegador (`BrowserId`) compartida con «navegador conocido».
3. «Navegador conocido» expira «a los 90 días del último uso» (sección 12) frente a «desde la última autenticación con credenciales» (FR-074/BR-029); se implementó lo segundo.
4. **FR-047 (reautenticación):** no se dice si `created_at` (vida absoluta) se reinicia ni si «recordarme» puede cambiar; se conservó `created_at` y se acepta el flag como parámetro.
5. Causa de cierre al liberar cupo (FR-050): sin definir (probable `logout`).
6. IP y user agent son obligatorios en la sección 12, pero `RequestContext` es opcional (semántica de identity); quedaron nullable.
7. Los literales de causa de cierre (`logout`, `account_removal`, `password_recovery`, `password_change`, `expiration`) los fijó el escritor; no están cubiertos por la decisión 8.
8. `EmailAddress` de authentication es una validación conservadora propia; hay que alinearla con la de identity en el ACL.
9. El `AdminAuthenticator` de token estático nunca produce mfa/forbidden/unavailable (mismo desvío que identity).

### Evidencia T-02 (2026-12-15)

Verificado por el padre: `cargo fmt --check` OK; `cargo clippy --all-targets -- -D warnings` OK; `cargo test` con PostgreSQL real 2395 pasan / 0 fallan; `grep sea_orm` fuera de `infrastructure` vacío; `grep unsafe` vacío; sin `*.mutbak`; `git status` sin archivos fuera de la superficie permitida. El superviviente `acl-standing` se cerró en T-02b.

Informe del escritor:

- Ruta: delegado (escritor); trigger: 2+ archivos no triviales.
- Creado: dominio `lockout` (`IdentifierHash` SHA-256, 10 fallos / 300 s / bloqueo 300 s) y `csrf`; puertos provisionales `PendingAuthorizationRequest` y `AuthorizationResultSink` (adaptador en memoria, TTL 600 s); puertos ACL `PasswordVerifier` y `AccountDirectory` con `IdentityAccountsAcl` (envuelve `VerifyCredentials`, `ListSecondFactors` y `AccountQuery`); casos de uso de resolución, cuenta y login; migración `m20261214_000003_login_attempts` (`login_failures`, `login_blocks`); rutas `GET /authn/csrf`, `POST /authn/requests/{id}/resolve|account|login|cancel`.
- Tests: `authn_login` (25 escenarios, memoria y PostgreSQL), `authn_lockout` (13), `authn_login_http` (12, memoria), 7 contratos nuevos de lockout en `authn_storage_contract`, harness con identity falso.
- TDD: sin RED previo; mutación a posteriori: 14 muertos; supervivientes: `no-prune` (equivalente funcional, cubierto por el contrato de poda) y **`acl-standing`** (real: el ACL no tiene prueba de integración contra identity real). 3 mutantes no compilaron y se descartaron.
- No probado: ACL contra identity real, NFR de rendimiento y tiempo estadístico, TLS, HTML, FR-072/073, FR-096..100, FR-107/108.

#### Decisiones del escritor (no preguntadas; a confirmar)

- SSO localizado por el hash de la cookie de navegador `__Host-idp_browser` (no por la cookie de sesión).
- CSRF: cookie `__Host-idp_csrf` (doble envío) + cabecera `X-CSRF-Token` + `Origin` estricto derivado del issuer (solo https).
- Lockout: el fallo 10 responde 401 y el bloqueo rige desde el siguiente intento; un login correcto no reinicia contadores; ventana abierta en su inicio; `Retry-After` siempre 300 y `retry_after_secs` en el cuerpo; identificador o contraseña vacíos cuentan como fallo sin llamar a identity; cuenta inactiva con contraseña correcta ⇒ `account_disabled` sin contar; caída de identity o authorization (2 s) ⇒ 503 sin contar.
- Con segundo factor ⇒ acción `second_factor`; sin factor y `acr` mfa pedido ⇒ `factor_enrollment`; en ambos no se crea sesión (T-03 debe añadir el estado de login pendiente).
- Nombres inventados por el escritor (la SPEC no los define): acciones `return_to_authorization`, `login`, `select_account`, `second_factor`, `factor_enrollment`, `self_registration`; errores `csrf_invalid`, `invalid_credentials`, `account_disabled`, `too_many_attempts`, `session_limit_reached`, `not_found`, `temporarily_unavailable`, `invalid_request`.
- El ACL usa `AccountQuery` directo para no generar el evento `account_queried` de identity.
- Suposiciones: `acr_values=[pwd]` se cumple con sesión mfa; precarga del correo al reautenticar por `prompt=login`/`max_age`; `Max-Age` de la cookie con «recordarme» 30 días; TTL de la solicitud pendiente 600 s; `max_age=0` siempre reautentica.

#### Dudas de SPEC de T-02

1. **Seguridad:** la cookie de navegador actúa de facto como credencial SSO (riesgo de fijación); el escritor sugiere cookies de sesión por nombre o lista firmada.
2. La SPEC no define el punto de retorno hacia `authorization`.
3. FR-001 no incluye `client_id`, pero FR-086 lo necesita (T-07).
4. FR-072 (aviso por bloqueo) requiere buscar cuenta por correo (T-05) y notificaciones (T-06).
5. FR-073: solo se devuelve el flag `new_browser`.
6. FR-096..100 (reaceptación de términos) y FR-107/108 (bloqueo global por IP) no implementados.
7. Frontera exacta de 300 s de la ventana ambigua.
8. NFR-006 (tiempo constante) depende del hash ficticio de identity; los casos vacíos saltan identity.
9. `EmailAddress` de authentication más estricto que el de identity (falla cerrado).

### Evidencia T-02b (2026-12-15)

- Ruta: delegado (escritor), corrección acotada tras la decisión 12.
- Cambios: `SessionSlot` (0..4) y `SlotCookie` en el dominio; `slot` inmutable en `Session`; cookies `__Host-idp_session_<n>` (HttpOnly, Secure, SameSite=Lax, Path=/, sin Domain); SSO localizado solo por cookies de ranura (`valid_sessions_of_cookies`); la cookie de navegador ya no autentica; migración `m20261214_000004_session_slots` (`slot smallint` con CHECK 0..4 e índice único parcial `(browser_id_hash, slot) WHERE closed_at IS NULL`); cierre previo como `expiration` de las sesiones vencidas del navegador antes de asignar ranura; comprobación tras el bloqueo de que la cookie presentada sigue abriendo la sesión.
- Pruebas nuevas: `authn_identity_acl.rs` (11, ACL contra identity real, memoria y PostgreSQL), 4 escenarios de ranuras en `authn_login`, 1 HTTP, contrato `one_open_session_per_slot_of_a_browser` en ambos backends y prueba solo-PostgreSQL de CHECK/unicidad.
- Verificado por el padre (una sola ejecución, sin procesos paralelos): `cargo fmt --check` OK; `cargo clippy --all-targets -- -D warnings` OK; `cargo test --no-fail-fast` con PostgreSQL real 2423 pasan / 0 fallan; `grep sea_orm` fuera de `infrastructure` vacío; `grep unsafe` vacío; sin `*.mutbak`. Con la variable vacía el escritor reportó 2423 / 0.
- **Fallo sin identificar:** una ejecución del escritor con PostgreSQL real dio 1 fallo sin capturar el nombre, solapada con otras ejecuciones suyas contra la misma base; 3 ejecuciones completas posteriores y la mía dieron 0 fallos. Causa no demostrada. Si reaparece, capturar el nombre con `--no-fail-fast`.
- Mutación a posteriori: 20 mutantes, 20 muertos, 0 supervivientes (incluye `acl-standing`, ranura siempre 0, cookie cerrada/rotada aceptada, cookie de navegador como credencial).
- No probado: relleno de la migración sobre filas existentes, concurrencia real de PostgreSQL más allá del contrato, borrado de cookie en el logout (T-04).

#### Dudas de SPEC de T-02b (sin decidir)

1. **Pérdida de la cookie de navegador con cookies de ranura vivas (BR-007, decisión 9):** el navegador recibe un id nuevo y la sesión nueva toma la ranura 0, sobrescribiendo la cookie `_0` viva; la sesión antigua queda inaccesible hasta vencer y puede existir una segunda sesión de la misma cuenta. ¿La ranura libre debe considerar también las cookies presentadas?
2. Borrado de cookie al cerrar una ranura (FR-050/051): no se emite `Set-Cookie` de borrado; queda para T-04.
3. `Max-Age` con «recordarme»: 30 días también en la reautenticación de una sesión antigua; el servidor decide la validez.
4. FR-047/BR-007: con la cookie de navegador perdida, la reautenticación no reencuentra la sesión de esa cuenta (misma raíz que la 1).
5. El relleno de la migración numera las abiertas por navegador desde 0 y las cerradas reciben 0; sin prueba, hoy no hay datos reales.

### Evidencia T-03 (2026-12-15)

- Ruta: delegado (escritor); trigger: 2+ archivos no triviales. El diff supera con holgura la heurística de ~400 líneas (funcionalidad completa: dominio, dos backends, ACL, HTTP y contratos).
- Creado: dominio `PendingLogin` (TTL 600 s, un solo uso, solo se guarda el hash del handle) y `EmailCode`/`OneTimeCode`/`SendLimit` (6 dígitos, 10 min, 5 intentos, 3 envíos/15 min); `SecondFactorFlow` (`options`, `send_code`, `verify`, `begin_totp`, `confirm_enrollment`); ACL `SecondFactorGateway` con `IdentityFactorsAcl` (envuelve `VerifyTotp`, `UseBackupCode`, `ListSecondFactors`, `EnrollTotp`, `ConfirmTotp`, `StoreEmailFactor`, `GenerateBackupCodes`); `Argon2CodeHasher`; migración `m20261214_000005_second_factor_state` (`pending_logins`, `email_codes`, `email_code_sends`); rutas `GET|POST /authn/requests/{id}/second-factor`, `…/second-factor/email-code`, `…/enrollment`, `…/enrollment/totp`, `…/enrollment/email-code`; cookie `__Host-idp_login` (HttpOnly, Secure, SameSite=Strict, 600 s).
- Verificado por el padre: `cargo fmt --check` OK; `cargo clippy --all-targets -- -D warnings` OK; `cargo test --no-fail-fast` con PostgreSQL real 2552 pasan / 0 fallan; `grep sea_orm` fuera de `infrastructure` vacío; `grep unsafe` vacío; sin `*.mutbak`; `git status` limitado a las superficies permitidas.
- Mutación a posteriori (solo memoria): 14 mutantes, 13 muertos, 1 superviviente (quitar la comprobación del `delete` de un solo uso en `complete`; equivalente en ejecución secuencial, solo importa con dos `verify` concurrentes del mismo handle; en PostgreSQL lo cubre parcialmente `FOR UPDATE`). Dos mutantes no compilaron y se rehicieron.
- No probado: concurrencia del handle único, mutación contra PostgreSQL, ACL real con TOTP (el arnés de identity no tiene cifrador TOTP: solo rechazos), límite por IP del paso de envío.

#### Nombres provisionales nuevos (a ratificar)

Errores: 401 `login_expired`, `invalid_code`; 502 `code_not_sent` (con `factors`); 429 `too_many_codes` (con `retry_at`, `retry_after_secs`); 409 `factor_not_available`, `already_enrolled`, `enrollment_not_started`. Cuerpo de `second-factor`: `{factor: totp|email|backup_code, code}`; `enrollment` devuelve `backup_codes`; `enrollment/totp` devuelve `secret` y `provisioning_uri`.

#### Decisiones del escritor (provisionales)

Login pendiente ligado a request id y navegador, con el hash del identificador (los fallos del segundo factor cuentan en el mismo par de bloqueo); límite de 5 sesiones comprobado al crear el login pendiente; un solo código de correo vivo por cuenta; expira en el segundo exacto 10:00; el 5.º fallo borra el código; si falla el envío, el código se descarta, el envío sigue contando y se ofrecen los otros factores (FR-039); hash Argon2id 19 MiB/2/1 para el código; backup codes al guardar el primer factor; si falla su generación o la emisión de sesión se descarta el login pendiente; un par bloqueado no verifica ni confirma códigos pero sí puede pedir envíos.

#### Dudas de SPEC de T-03

1. **Enrolamiento TOTP (FR-041, FR-042, BR-009):** la SPEC dice que authentication genera el secreto e identity lo guarda con el código (`StoreTotpFactor`). Se implementó la variante en la que identity genera y guarda el secreto pendiente (`EnrollTotp`/`ConfirmTotp`), por una indicación del **padre** en el prompt, no por decisión del usuario. **Pendiente de decisión.**
2. QR (FR-041): no se genera imagen, se devuelve la URI `otpauth://`.
3. FR-029: identity no expone «tiene códigos de respaldo»; `backup_code: true` siempre que haya algún factor.
4. FR-070: se cuentan también como fallo las confirmaciones de enrolamiento fallidas (interpretación).
5. La SPEC no fija el algoritmo de hash del código de correo.
6. FR-031: se aplicó que la invalidación del código previo vale entre propósitos distintos.
7. La SPEC no define estado, TTL ni vínculo del login pendiente.

#### Sub-ítem bloqueado

**FR-092** (step-up de una sesión `pwd` existente a `mfa` sin cambiar `auth_time`) no está implementado: `Session` no tiene operación para subir el `acr` sin tocar `auth_time` y la rotación de cookie en el step-up no está especificada. Los tests cubren que un login con segundo factor en un navegador con sesión de la cuenta eleva la sesión a `mfa` (FR-047), que no es el flujo de FR-092. La notificación por correo del enrolamiento (FR-075) queda para T-06.

### Evidencia T-03b (2026-12-15)

- Ruta: delegado (escritor), corrección acotada tras las decisiones 16-17. La ejecución del escritor se cortó por el límite de uso de la API a mitad de la ronda de mutación; se reanudó. Se comprobó que el corte había dejado un mutante aplicado en `second_factor.rs` y se restauró antes de repetir la ronda.
- Cambios: `Session::step_up` (sube `acr` a `mfa`, conserva `sid`, ranura, `created_at`, `auth_time` y «recordarme», rota la cookie, exige sesión abierta, no expirada y `pwd`; `SessionError::AlreadyMfa`); login pendiente con `step_up` (migración `m20261214_000006_step_up_pending_login`, columna `step_up_sid` con CHECK de formato y de forma); `Presented` (cookies de ranura presentadas y sus navegadores) con locks por navegador en orden fijo de hash; ranura, límite de 5 y cierre elegido consideran las sesiones presentadas; una sesión presentada de la misma cuenta se reautentica en sitio.
- Verificado por el padre: `cargo fmt --check` OK; `cargo clippy --all-targets -- -D warnings` OK; `cargo test --no-fail-fast` con PostgreSQL real 2583 pasan / 0 fallan; el binario `authn_storage_contract` 15 de 15 ejecuciones seguidas limpias; `grep sea_orm` fuera de `infrastructure` vacío; `grep unsafe` vacío; sin `*.mutbak`; sin procesos de mutación; `git status` limitado a las superficies permitidas.
- **Defecto de prueba intermitente corregido:** `the_sessions_table_enforces_the_slots_of_a_browser` (solo PostgreSQL) fallaba con `XX000 could not open relation with OID … (relation_open)`, porque `pg_indexes.indexdef` evalúa `pg_get_indexdef` sobre índices de otros esquemas que otras pruebas del binario borran en paralelo (el filtro por `schemaname` no garantiza que se aplique antes). El escritor lo reprodujo (1 fallo en 30 ejecuciones), lo corrigió resolviendo el índice por `pg_index`+`pg_class` y `relnamespace::regnamespace` con `indisunique AND indpred IS NOT NULL`, y la suite pasó 40 de 40. Es casi seguro el mismo fallo suelto visto en T-02b. Auditados el resto de consultas de catálogo de `authn_*`: sin más casos. Otros contextos: solo `tests/storage_contract/postgres_only.rs:197` usa `'audit_events'::regclass` (resolución por nombre, riesgo bajo; no tocado).
- Mutación a posteriori: 16 mutantes, 16 muertos, 0 supervivientes. Cierra el superviviente de T-03 (guarda de un solo uso de `complete`, con barrera concurrente determinista en memoria y PostgreSQL). `step-up-wrong-browser-check` sobrevivió en la primera pasada y se cubrió con `a_step_up_handle_of_a_session_of_another_account_is_refused`.
- No probado: interbloqueo real entre dos peticiones con cookies cruzadas de navegadores distintos (el orden de locks está implementado sin prueba concurrente); migración `000006` sobre datos existentes; TOTP real contra identity en el step-up (el arnés usa un doble con barrera); reconciliación (re-adjuntar) de sesiones de un navegador perdido; cierre de sesiones presentadas expiradas.

#### Decisiones del escritor (provisionales)

Step-up sobre sesión `mfa` ⇒ rechazado (`AlreadyMfa`); el step-up cuenta como uso (reinicia la inactividad) y no renueva «navegador conocido»; el login pendiente de step-up se liga al navegador de la sesión y a su `sid` y el handle es la prueba; con la cookie de navegador perdida las sesiones antiguas conservan su `BrowserIdHash` viejo (no se re-adjuntan); las sesiones presentadas expiradas se ignoran; si el step-up falla por sesión cerrada, expirada o ya `mfa`, el código ya se consumió y el handle queda para reintento hasta expirar.

#### Dudas de SPEC de T-03b

1. FR-092/BR-029: no dicen qué pasa si la sesión ya es `mfa` (se rechaza).
2. FR-092 y FR-074/BR-029: no dicen si el step-up renueva «navegador conocido» (no renueva) ni si refresca el uso de la sesión (sí).
3. FR-092/BR-025: la SPEC solo nombra la rotación de cookie para FR-047; la decisión 16 la fija.
4. BR-007/FR-047: sin regla para reconciliar sesiones de un `browser_id` perdido; falta decidir si deben re-adjuntarse al nuevo id.
5. Con la cookie de navegador ausente en el step-up, el handle falla con `login_expired` y hay que reiniciar con contraseña.
6. Las sesiones presentadas expiradas de un navegador perdido quedan abiertas en BD hasta la purga (no se cierran por `expiration`).
7. FR-092 no define el estado del login pendiente de step-up.

### Evidencia T-04 (2026-12-15)

- Ruta: delegado (escritor); trigger: 2+ archivos no triviales.
- Cambios: `SessionRepository::pending_removal(now, limit)` (sustituye a `purge_expired`; devuelve cerradas pendientes de aviso y abiertas vencidas, nunca una válida; `FOR UPDATE SKIP LOCKED` en PostgreSQL); `AuthorizationResultSink::session_closed(sid, CloseCause)` (solo `sid` y causa, FR-052/053); casos de uso `logout` (`prepare_logout`, `confirm_logout`), `session_cleanup` (`clean_up_sessions`, con guarda contra bucle sin progreso) y `self_registration` (`start_self_registration` FR-093, `return_from_self_registration` FR-095/104); rutas y borrado de cookie por ranura (`Max-Age=0`). Sin migración nueva.
- Verificado por el padre: `cargo fmt --check` OK; `cargo clippy --all-targets -- -D warnings` OK; `cargo test --no-fail-fast` con PostgreSQL real 2639 pasan / 0 fallan; `authn_storage_contract`, `authn_session_lifecycle`, `authn_logout`, `authn_login` y `authn_logout_http` 12 ejecuciones seguidas cada uno, 0 fallos; `grep sea_orm` fuera de `infrastructure` vacío; `grep unsafe` vacío; sin `*.mutbak`; `git status` limitado a las superficies permitidas.
- Prueba intermitente propia corregida por el escritor: `the_confirmation_shows_the_session_or_asks_to_choose` (dos sesiones creadas en el mismo segundo del reloj manual se ordenaban por `sid` aleatorio; ahora se avanza 1 s). El escritor no volvió a lanzar la suite completa tras el arreglo; la corrida del padre sí.
- Mutación a posteriori: 19 mutantes, 19 muertos, 0 supervivientes. El mutante `cleanup-no-expire` reveló un bucle infinito en `clean_up_sessions` (corregido). Tras interrumpir esa ronda se comprobó que no quedaba ningún mutante aplicado.
- No probado: concurrencia real entre dos mantenimientos o entre logout y mantenimiento (solo `SKIP LOCKED` y lógica); carrera real de cookie reescrita entre lectura y transacción en logout; rendimiento del mantenimiento con muchas filas (no hay índice sobre `closed_at IS NOT NULL`); integración con `authorization` real y HTML.

#### Decisiones del escritor (provisionales)

- Una sesión abierta vencida queda como está hasta que el mantenimiento la cierra con causa `expiration`; una fila cerrada se conserva solo mientras el aviso a `authorization` está pendiente y se borra al confirmarse (aviso al menos una vez; si `authorization` cae, el siguiente mantenimiento reintenta). Una sesión válida nunca se borra. Esto también cubre los cierres de T-02/T-03 (liberar cupo, vencidas), que antes no avisaban.
- Logout con `authorization` caída: el cierre se confirma antes de avisar (el usuario queda fuera y la cookie se borra); la fila cerrada queda para el mantenimiento.
- La `sid` es solo una pista: solo se cierra una sesión válida que el navegador prueba con su cookie de ranura; cualquier fallo devuelve el mismo 400 `invalid_request`.
- Pistas de logout por precedencia `sid`, `sub`, `logout_hint` (este último como correo); una pista que no coincide da `NothingToClose` y nunca cae a «todas».
- `prepare_logout` falla cerrado (503) si el directorio de identity cae; `confirm_logout` no lo necesita.
- Traspaso a autorregistro: `prompt=create` ya existía; se añadió el enlace «crear cuenta» y el retorno, que siempre muestra el login sin precarga; ninguno crea sesión; no se inventó ninguna URL.

#### Nombres provisionales nuevos (a ratificar)

Rutas `POST /authn/logout/resolve`, `/authn/logout/confirm`, `/authn/logout/reject`, `POST /authn/requests/{id}/self-registration` y `/authn/requests/{id}/registration-return` (todas con CSRF y Origin); cuerpos `resolve {sid?, sub?, logout_hint?}` y `confirm {sid}`; acciones `confirm_logout`, `select_session`, `no_session`, `logged_out`, `logout_rejected` (con `result: "cierre_rechazado"`); puerto `AuthorizationResultSink::session_closed` y `LoginFlow::clean_up_sessions`.

#### Dudas de SPEC de T-04 (sin decidir)

1. FR-051/BR-020 («se borra») frente a FR-052 (avisar `sid` y causa): se borra tras el aviso; mientras `authorization` no responde, la fila cerrada conserva IP y navegador. Decidir si es aceptable o si el aviso necesita un outbox (T-07).
2. La SPEC no fija quién ejecuta el mantenimiento de FR-053 ni cada cuánto; el disparo se cablea en T-07.
3. US-007 no define cómo `authorization` entrega la petición de cierre (no hay id de petición de logout; BR-019 solo cubre login) ni cómo llega a `authorization` el resultado `cierre_rechazado` (FR-057); hoy va solo en el cuerpo de la respuesta HTTP.
4. FR-055 no da precedencia entre `sid`, `sub` y `logout_hint` ni define `logout_hint`.
5. No se dice qué ve el usuario sin sesión que cerrar (se usó `no_session`) ni si FR-054 aplica a una cuenta inactiva (se listan todas las sesiones válidas).
6. US-016 no define el mecanismo de retorno del registro (ruta propia) ni si se precarga el correo tras un alta verificada (no se precarga).
7. El aviso `session_closed` es al menos una vez: `authorization` debe tratar un repetido como ya revocado.

### Evidencia T-05 (2026-12-15)

- Ruta: delegado (escritor); trigger: 2+ archivos no triviales, dos contextos. Diff ~1500 líneas (supera la heurística de ~400: dos contextos, dos backends, migración y arnés de atomicidad).
- **Identity (aditivo):** `FindAccountByEmail` (lectura sin candado, devuelve `Option<RecoveryAccount{sub, state, can_recover}>`, no audita) y `SetPassword` (`Changed | PolicyViolation | LeakedPassword | NotEligible`; valida y hashea fuera de la transacción; escribe con `lock_email` (candado advisory), relee, comprueba elegibilidad y guarda; auditoría y outbox en la misma transacción con actor `authentication`; `updated_at` no se toca); `Account::reset_password`, `AccountState::can_recover_password()` (solo `Active`), `AccountEvent::PasswordReset`, `AuditKind::PasswordReset` (`password_reset`); migración `m20261215_000008_password_reset_audit_kind` (solo reescribe el CHECK `audit_events_type_valid`; su `down` falla si ya hay filas `password_reset`); factorías en `IdentityAdapters`. Ninguna firma pública cambió; dos expectativas de tests cambiaron por el literal nuevo (`migration_count` 7→8, lista de literales publicados).
- **Authentication:** puertos `RecoveryDirectory::find(&str) -> RecoveryLookup{Recoverable{sub}|NotRecoverable|Unavailable}` y `PasswordSetter::set(sub, password, ctx) -> PasswordChange`; adaptador `IdentityRecoveryAcl` (`NotRecoverable` agrupa desconocida, mal formada, pendiente, borrada, desactivada y en borrado: sin enumeración, FR-059); `AuthenticationAdapters::with_identity_recovery`, cerrado por defecto (`Unavailable`).
- Verificado por el padre: `cargo fmt --check` OK; `cargo clippy --all-targets -- -D warnings` OK; `cargo test --no-fail-fast` con PostgreSQL real 2694 pasan / 0 fallan; `identity_password_reset`, `authn_identity_acl`, `identity_storage_contract`, `identity_audit_events` e `identity_credentials` 10 ejecuciones seguidas cada uno, 0 fallos; `grep sea_orm` fuera de `infrastructure` vacío (authentication e identity); `grep unsafe` vacío; sin `*.mutbak`; `git status` limitado a las superficies permitidas.
- TDD: RED por compilación observado (`identity_password_reset` y `authn_identity_acl` no compilaban sin los tipos nuevos), luego GREEN en ambos backends. Mutación a posteriori: 23 mutantes, 23 muertos, 0 supervivientes. `relock-skipped` sobrevivió la primera vez y se cubrió con `the_change_waits_for_the_lock_of_the_address` (solo PostgreSQL lo distingue); el mutante `record_alone` (auditoría en otra transacción) se detecta por interbloqueo, no por aserción.
- Bug evitado: el almacén en memoria de identity conserva los eventos pendientes de la `Account` en `save`; `SetPassword` los extrae antes de guardar (lo cubre `concurrent_changes_serialize`).
- No probado: concurrencia real contra una cuenta que cambia de estado entre la lectura previa y el candado; fallo de commit con auditoría en PostgreSQL (cubierto por atomicidad en memoria y el contrato de transacciones abandonadas); rendimiento y tiempo homogéneo (NFR-007); que `audit-and-security` consuma `password_reset`.

#### Pendiente para audit-and-security (T-07)

Literal `password_reset` (outbox y auditoría local) con `origin_context` identity: registrarlo en `documented_event_types`, `SignalRules` (sugerencia: `credential-change`, Password/Update) y `DetectionRules`. Hasta entonces `SetPassword` no está cableado en `app.rs`: ningún flujo en ejecución lo emite.

#### Dudas de SPEC de T-05

1. **Elegibilidad de `SetPassword` (FR-039, FR-059, BR-013):** la SPEC no dice qué estados admiten reemplazar la contraseña; se aplicó solo `Active` (falla cerrado). Falta decidir si una cuenta desactivada o en borrado puede recuperar (aislado en `AccountState::can_recover_password`). **Pendiente de decisión.**
2. FR-038 con cuenta pendiente: dice «sub y estado, si existe», pero BR-003/FR-037 dicen que una pendiente no es cuenta usable; se trató como inexistente (igual que `VerifyCredentials` y `QueryAccount`). Una cuenta borrada ya no tiene correo (FR-034).
3. FR-073: la lista de eventos no incluye la búsqueda por correo, así que no se audita (`QueryAccount` sí audita `account_queried`). **Pendiente de decisión.**
4. El literal `password_reset` y el actor `authentication` los fijó el escritor; FR-073/FR-107 piden evento de contraseña sin fijar literal; el cambio con sesión (US-008) tendría actor Account y no se distinguió.
5. La política y la lista de filtradas son las de identity (FR-029, FR-082); BR-010 de authentication queda delegada en identity; FR-064/FR-065 y el respaldo HIBP son de T-06; hay que cerrar OQ-002.
6. `updated_at` no se toca al cambiar la contraseña (es el claim del perfil); si debe cambiar, es un cambio en `Account::reset_password`.

### Evidencia T-06 (2026-12-15)

- Ruta: delegado (escritor); trigger: 2+ archivos no triviales. Sin dependencias nuevas (`Cargo.toml` sin cambios; usa `ureq` ya presente).
- Creado: dominio `PasswordRecovery` (`RecoveryHandle`/`RecoveryHash`, `RecoveryStage {SecondFactor, NewPassword, Applying}`, 600 s); puerto `LeakedPasswordProbe` y adaptador real `HibpProbe` con `ureq` (k-anonimato: solo el prefijo de 5 hex del SHA-1, 2 s de timeout, solo https, sin redirecciones, sin proxy, rechazo de direcciones no públicas, tope de tamaño; probado solo contra servidor local); `EmailCodes` (extraído de `SecondFactorFlow` y compartido); `SecurityNotices` (con timeout, sin reintento y fail-open); `RecoveryFlow` (`request_code`, `verify_code`, `options`, `send_second_factor_code`, `verify_second_factor`, `set_password`); migración `m20261215_000007_password_recoveries`; 6 rutas JSON; cookie `__Host-idp_recovery`; avisos de nuevo navegador, bloqueo y factor inscrito cableados en login y segundo factor.
- Orden de `set_password`: carga la recuperación en `NewPassword` → sonda HIBP (2 s; solo `Ok(true)` da `LeakedPassword`) → capacidad de sesiones del navegador → reclama el handle (`Applying`) → `PasswordSetter` (política y lista local de identity, una vez, después de la sonda) → cierra todas las sesiones de la cuenta con causa `password_recovery` (hasta 2 intentos) y consume el handle → abre sesión nueva y entrega el resultado a `authorization` → aviso `PasswordChanged`. **Contrastado por el padre con la SPEC:** FR-067/FR-068 y US-009 exigen exactamente ese cierre y la sesión nueva con `acr` según el factor.
- Verificado por el padre: `cargo fmt --check` OK; `cargo clippy --all-targets -- -D warnings` OK; `cargo test --no-fail-fast` con PostgreSQL real 2846 pasan / 0 fallan; `authn_storage_contract`, `authn_recovery`, `authn_notifications`, `authn_recovery_http`, `authn_leaked_probe`, `authn_login` y `authn_second_factor` 10 ejecuciones seguidas cada uno, 0 fallos; `grep sea_orm` fuera de `infrastructure` vacío; `grep unsafe` vacío; sin `*.mutbak`; sin cambios en `Cargo.toml`.
- Mutación a posteriori: 15 mutantes, 15 muertos al final; 2 sobrevivieron (cuenta no elegible recibe código; mapeo `AccountNotEligible`) por rutas inalcanzables con el doble y se cubrieron añadiendo los controles `stale_lookup` y `refuse_set` al arnés. **No se ejecutó** el mutante «se omite el respaldo local cuando la sonda falla» (no se localizó como cambio de una línea): ese comportamiento no está validado por mutación.
- Proceso ajeno: tras el informe quedó vivo un `tail -f …/scratchpad/mut/log.txt` lanzado por el escritor (inofensivo); no lo detiene el padre porque no lo lanzó.
- No probado: red real contra HIBP; rutas HTTP de recuperación contra PostgreSQL (los tests HTTP son solo memoria); carga y concurrencia más allá de `two_changes_with_one_handle_change_once`.

#### Nombres provisionales nuevos (a ratificar)

Rutas bajo `/authn/requests/{id}/recovery`: `recovery`, `recovery/code`, `recovery/second-factor` (GET y POST), `recovery/second-factor/email-code`, `recovery/password`. Acciones: `recovery_code_requested`, `second_factor`, `new_password`, `return_to_authorization`, `password_changed`, `login`. Errores: `invalid_code`, `recovery_expired`, `password_policy` (con `rules`), `password_leaked`, `code_not_sent`, `too_many_codes`, `factor_not_available`.

#### Decisiones del escritor (provisionales)

El handle solo se emite tras verificar el código (el paso 1 no revela nada); un fallo de la sonda o del setter por timeout deja el handle en `Applying` (falla cerrado) y un rechazo explícito lo libera; la sesión nueva usa `remember=false`; `acr` es `Mfa` si se verificó segundo factor y `Pwd` si no; los fallos de código de recuperación cuentan para el par (identificador, IP) y el paso 1 no comprueba el bloqueo.

#### Dudas de SPEC de T-06

1. OQ-002 (FR-065, BR-028): contenido de la lista local de filtradas (vive en identity).
2. URL base de HIBP: la SPEC no la fija; parámetro obligatorio del constructor, solo https. Configuración (variable de entorno) en T-07.
3. FR-064/FR-065 frente a BR-010: con la API respondiendo «no filtrada» la lista local corre igualmente y la política se comprueba solo después de la sonda; una contraseña que rompe la política también viaja a la API (solo el prefijo de 5 caracteres del SHA-1). Confirmar si ese orden es el deseado.
4. La SPEC no especifica la duración de la recuperación (se usó 600 s).
5. FR-091: el código de correo como segundo factor es «distinto» solo por aleatoriedad (colisión 1e-6); no se compara con el de recuperación.
6. NFR-006/BR-012: se iguala el coste de hash, no la latencia del envío de correo; el timing existe/no existe no es idéntico.
7. FR-072: el aviso de bloqueo solo llega a cuentas existentes y activas (decisión 18).
8. FR-076: el fallo de un aviso solo se devuelve como `NoticeDelivery`; auditarlo queda para T-07; el fail-open es decisión del escritor.
9. US-011 no define el contenido de los avisos; solo viaja su tipo (sin códigos, hashes, tokens ni IP). Tras la recuperación no se envía aviso de «nuevo navegador».
10. FR-069: si `authorization` no responde al final se trata como solicitud caducada (`password_changed`).
11. El cierre de sesiones reintenta 2 veces, sin outbox (T-07).

### Evidencia T-07a (2026-12-15)

- Ruta: delegado (escritor); trigger: 2+ archivos no triviales. El diff supera con holgura la heurística de ~400 líneas (dominio, puertos, memoria, PostgreSQL con 2 migraciones, 8 casos de uso, HTTP y 4 suites).
- **Authentication:** tabla `audit_events` inmutable y outbox propio (migraciones `m20261215_000008_outbox` y `m20261215_000009_audit_events`), publicación en la misma transacción que el cambio de estado y la auditoría local (FR-106, BR-034); `AuditTrail`, `QueryAuditEvents`, `GET /admin/authn/audit-events` (decisión 20; autenticación antes de validar filtros, 401/403/400/503, páginas de 100 más recientes primero, se autoaudita y falla con 503 si no puede, 503 si la ruta no está cableada); `client_id: Option<String>` añadido al `PendingRequest` provisional (FR-086); `confirm_logout_with_context`.
- **audit-and-security (aditivo):** `origin_context.rs` (lista de Authentication + `password_reset` de identity + test) y `signal_rules.rs` (`password_reset` → credential-change Password/Update + test). `detection_rules.rs` y `adapters.rs` sin cambios (selector de inicios fallidos de origen único intacto).
- **Literales publicados (FR-106):** `login_succeeded` (login, segundo factor, step-up), `login_blocked` (el décimo fallo bloquea), `email_code_rejected`, `backup_code_rejected`, `factor_enrolled` (cause totp|email), `backup_codes_issued`, `password_changed` (recuperación), `session_closed` (cause logout|expiration|password_recovery…). **Solo locales:** `credentials_rejected`, `totp_rejected` (decisión 3: identity los publica; sin doble conteo), `notice_failed` (FR-076), `audit_queried`. Los 8 publicados quedan en `documented_event_types(Authentication)` solo documentados (FR-077/BR-022: no generan credential-change ni entran al selector de inicios fallidos).
- Verificado por el padre: `cargo fmt --check` OK; `cargo clippy --all-targets -- -D warnings` OK; `cargo test --no-fail-fast` con PostgreSQL real 2900 pasan / 0 fallan; `authn_audit_events`, `authn_audit_contract`, `authn_audit_http`, `authn_storage_contract`, `authn_login`, `authn_logout`, `identity_audit_contract` y `audit_storage_contract` 10 ejecuciones seguidas cada uno, 0 fallos; `grep sea_orm` fuera de `infrastructure` vacío (authentication y audit); `grep unsafe` vacío; sin `*.mutbak`; `Cargo.toml` sin cambios; `git status` fuera de authn/identity limitado a `signal_rules.rs`, `origin_context.rs` y `lib.rs`.
- TDD: sin RED (tests y código escritos juntos). Tras las 10 repeticiones del escritor se añadió `a_failed_logout_commit_leaves_no_closing_event` a `authn_audit_events` (16/16, clippy limpio); la repetición del padre ya lo incluye.
- **Mutación NO EJECUTADA:** el sistema de permisos denegó el script que mutaba fuentes en segundo plano; el escritor no lo reintentó ni lo rodeó y el padre no lo ejecuta por él. Mutantes previstos y sin correr: evento omitido en login/lockout/enrollment/recovery, evento de logout en otra transacción, literal erróneo, tamaño de página 101, consulta sin autoauditoría, literal ausente en la lista documentada, rechazo de credenciales publicado (doble conteo), fila de auditoría mutable (trigger DELETE), bypass de autenticación admin. El test nuevo de logout cubre el mutante de transacción separada pero no está verificado por mutación.
- No probado: consulta HTTP contra PostgreSQL (solo memoria; PostgreSQL cubierto en contrato, eventos y `postgres_only`); relay → copia central solo con audit en memoria; mutantes «outbox publicado sin commit» y «consulta devuelve secretos» (el modelo no tiene campos secretos).

#### Decisiones del escritor (provisionales)

`session_created` (ejemplo de la decisión 8) no se usó: un login puede reautenticar sin crear sesión, se usa `login_succeeded`. `factor_enrolled`/`backup_codes_issued` no pueden compartir transacción con el cambio de estado (vive en identity): se escriben con `record_alone` justo tras el éxito del gateway. `password_changed` se escribe en la transacción de consumo del handle y cierre de sesiones (se pierde si el cierre falla dos veces). Agregado del outbox para eventos sin `sub`: `("source", ip)` o `("source","unknown")`.

#### Dudas de SPEC de T-07a

1. `session_created` frente a `login_succeeded` (FR-085, decisión 8).
2. FR-106 «fallo de credencial o factor» frente a decisión 3: los rechazos de código por correo y de código de respaldo se publican aquí, pero la detección de audit (selector de origen único identity) no los cuenta: **subconteo**. Pendiente de decisión.
3. `login_blocked` sin `sub` en el flujo de contraseña (FR-086 «sub si se conoce»); rechazos de recuperación con identificador desconocido sin `sub`.
4. `audit_queried` no lo exige la SPEC de authentication (se siguió BR-025 de identity).
5. `client_id` no está en FR-001; en eventos de logout, limpieza y fallos de recuperación no hay `client_id`.
6. La auditoría de factor inscrito no comparte transacción con el cambio de estado.
7. La auditoría del fallo de aviso es best-effort y el aviso de bloqueo no tiene `sub`.
8. FR-087 no lista `ip` como filtro (identity sí); rango invertido devuelve vacío (no 400), igual que identity.
9. 403/`insufficient_user_authentication` son inalcanzables con el adaptador de token estático.

### Evidencia T-07b (2026-12-16, parcial)

- Ruta: delegado (escritor); trigger: 2+ archivos no triviales.
- Cambios: nuevos `authentication/infrastructure/{config,background}.rs` y `tests/authn_app_wiring.rs` (14); modificados `app.rs` (`Authentication`, `AuthnInitError`, `build_app_with_authentication`, relay, mantenimiento y apagado en `serve`), router HTTP de authentication (`build_router_guarding_sign_in`), `.env.example`, `README.md`.
- Verificado por el padre: `cargo fmt --check` OK; `cargo clippy --all-targets -- -D warnings` OK; `TEST_DATABASE_URL= cargo test --no-fail-fast` 67 binarios, 2914 pasan / 0 fallan (los casos PostgreSQL se omiten). Informado por el escritor: `grep sea_orm` fuera de `infrastructure` y `grep unsafe` vacíos, sin `*.mutbak`.
- **No superado:** `cargo test` con PostgreSQL real; Docker Desktop apagado (`PoolTimedOut` / `ConnectionRefused`).
- TDD: RED solo por compilación; las 14 pruebas pasaron a la primera. Sin campaña de mutación.
- Nombres provisionales: `IDP_AUTHN_MAINTENANCE_INTERVAL_SECS` (60 s por defecto).
- Decisión del escritor (a confirmar): `reject_blocked_ip` cubre las 13 rutas de inicio de sesión que lista FR-107; no cubre `csrf`, `resolve`, `account`, `cancel`, autorregistro, `logout/*` ni la consulta administrativa.
- Limitaciones: `authorization` en memoria, así que en un despliegue real ningún login puede completarse; su lista de avisos de cierre crece sin límite; `DevEmailSender` sin correo real; no hay purga periódica de bloqueos, logins pendientes, códigos ni recuperaciones expirados.
- No probado: NFR-001/002/003/006/007/008/009, arranque completo contra PostgreSQL, `serve` (relay y apagado), sonda HIBP en la app compuesta, FR-108 en la app compuesta.

### Cierre de T-07b y decisiones (2026-12-16, sesión con el usuario)

- `cargo test --no-fail-fast` con PostgreSQL real (contenedor `postgres`, localhost:5432): 67 binarios, 2914 pasan / 0 fallan; los casos solo-PostgreSQL se ejecutaron. Sustituye el «No superado» anterior.
- 22. **Bloqueo por IP:** se mantiene según FR-107 (solo las 13 rutas de inicio de sesión).
- 23. **Subconteo (duda 2 de T-07a):** el selector de audit no se amplía por ahora; queda documentado.
- 24. **Mutación de T-07a:** el usuario autoriza ejecutarla.

- 25. **Nombres provisionales desde T-03:** ratificados como provisionales, revisables con la interfaz.
- 26. **Desvío TOTP (decisión 15):** se actualiza la SPEC (v0.11.0, US-005 en `draft` hasta re-aprobación).
- 27. **Purga de filas expiradas:** se implementa como T-08.
- 28. **OQ-002:** se pospone.

| ID | Tarea | Ruta | Estado |
| --- | --- | --- | --- |
| T-08 | Purga periódica, en el mantenimiento ya cableado, de contadores de bloqueo, logins pendientes, códigos de correo y recuperaciones expirados (solo filas expiradas; memoria y PostgreSQL) | delegado (escritor) | [x] hecha y verificada contra PostgreSQL real; pendiente de revisión humana |

- 29. **SPEC identity-and-accounts v0.10.0** (FR-127 a FR-130) actualizada; US-005 y US-012 re-aprobadas.
- 30. **Sesión cerrada:** se borra tras confirmar el aviso (SPEC authentication v0.12.0; US-006 y US-007 en `draft`).
- 31. **Cookie de navegador perdida:** se reasocian las sesiones presentadas (FR-110, T-09).
- 32. **Después de T-08 y T-09:** pantallas HTML (T-10).

| ID | Tarea | Ruta | Estado |
| --- | --- | --- | --- |
| T-09 | FR-110: reasociar las sesiones presentadas al nuevo identificador de navegador (memoria y PostgreSQL, respetando ranuras y límite de 5) | delegado (escritor) | [x] hecha y verificada contra PostgreSQL real; pendiente de revisión humana |
| T-10 | Pantallas HTML de `/authn` (BR-021), incluida la de bloqueo de FR-107; requiere explorar la SPEC y planificar antes de escribir | delegado (escritor) | [ ] tras T-09 |

### Mutación de T-07a (2026-12-16, autorizada por el usuario)

- Sustituye la nota «Mutación NO EJECUTADA». 15 mutantes, 15 muertos: 9 por las pruebas existentes; 5 sobrevivieron (login en step-up, `factor_enrolled`, `backup_codes_issued`, `password_changed` en recuperación, auditoría de logout en otra transacción) y se cubrieron con 4 escenarios nuevos en `tests/authn_audit_events.rs` (memoria y PostgreSQL); el restante (logout auditado antes del commit) colgaba la suite por interbloqueo y ahora falla limpio. Ningún defecto de producción.
- Corrige T-07a: `a_failed_logout_commit_leaves_no_closing_event` no detectaba la transacción separada.
- Verificado: fuentes restauradas (sha256), `fmt` y `clippy` OK, `cargo test` con PostgreSQL 2922 pasan / 0 fallan (informe del verificador; el padre repitió `authn_audit_events`).

### Evidencia T-08 (2026-12-16)

- Los `purge_expired` de los cinco repositorios existían sin llamador y sin límite; ahora reciben `limit` y el mantenimiento los ejecuta por lotes (100 filas por tabla, máximo 100 lotes; `FOR UPDATE SKIP LOCKED`). Sin migración ni eventos nuevos.
- Informe del escritor: RED observado solo en la prueba de cableado; `cargo test` con PostgreSQL 2930 pasan / 0 fallan; `grep` de `sea_orm` y `unsafe` vacíos. El padre repitió `fmt`, `clippy` y `authn_maintenance_purge`.
- Dudas de SPEC: la sección 12 dice que el navegador conocido se borra a los 90 días del «último uso», pero BR-016/BR-029/FR-074 cuentan desde la última autenticación (es lo implementado). Un paso de login leído como válido justo antes de los 600 s y terminado tras la purga se rechaza como expirado (falla cerrado).
- No probado: tope de 100 lotes, concurrencia de la purga con flujos en PostgreSQL, rendimiento, camino de log de error.

### Evidencia T-09 (2026-12-16)

- `Session::reassign_browser` y reasociación en las rutas que asignan identificador (`GET /authn/csrf`, login, `recovery`, `recovery/code`). Corregido un defecto: el upsert de PostgreSQL no actualizaba `browser_id_hash`.
- Si la reasociación falla: 503 sin cookie de navegador; login ya no fija la cookie en ninguna respuesta `Unavailable`. Sin evento de auditoría; `known_browsers` no se mueve.
- Informe del escritor: RED en las pruebas HTTP; contrato y casos de uso escritos después. `cargo test` 2954 / 0.
- Dudas abiertas: (1) dos sesiones presentadas de la misma cuenta bajo ids distintos: solo se mueve la de `auth_time` más reciente; (2) dos peticiones concurrentes sin cookie de navegador pueden dejar las sesiones bajo el id descartado; (3) un step-up pendiente sobre el id antiguo falla si la sesión se mueve.
- No probado: fallo de reasociación en login y recovery, carrera con SSO o limpieza, mutación.

### Decisión 33 y T-11 (2026-12-16)

- 33. **Entidades SeaORM** (usuario): `identity_and_accounts` y `authentication` migran de SQL a mano a entidades; la revisión de ADR queda como obligatoria en `CLAUDE.md` y `AGENTS.md`. Motivo: la divergencia frente a la intención de ADR-003 no se advirtió.
- ADR aplicables: ADR-001 (sin `unsafe`, clippy/fmt), ADR-002 (esquema propio, sin cruces), ADR-003 (SeaORM solo en `infrastructure`, traducción explícita), ADR-004 (outbox en la misma transacción), ADR-005 (Aceptado el 2026-12-16: entidades por tabla y justificación de cada SQL a mano).

| ID | Tarea | Ruta | Estado |
| --- | --- | --- | --- |
| T-11a | Entidades SeaORM en `identity_and_accounts`, sin cambio de comportamiento ni de migraciones | delegado (escritor) | [x] hecha y verificada contra PostgreSQL real; pendiente de revisión humana |
| T-11b | Ídem en `authentication` | delegado (escritor) | [x] hecha y verificada contra PostgreSQL real; pendiente de revisión humana |

### Evidencia T-11a (2026-12-16)

- 10 entidades y `codec.rs` en `identity_and_accounts/infrastructure/postgres/`; SQL a mano solo para candados `advisory` y arranque de migraciones, comentado. 7 pruebas de caracterización nuevas (`identity_postgres_characterization`), superadas antes de refactorizar.
- Verificado por el padre: `fmt` y `clippy` OK; `cargo test` con PostgreSQL 2961 pasan / 0 fallan; `sea_orm` solo en `infrastructure`; sin cambios de migración de esta tarea.
- Diferencias: el *claim* del relay usa `FOR UPDATE SKIP LOCKED` sin `OF o` (única tabla en `FROM`); un fallo de decodificación por tipo de columna da el mensaje genérico de almacenamiento. No se revisaron planes de consulta.
- Fuera de alcance, pendiente del usuario: `key_management`, `audit_and_security` y `client_registry` conservan SQL a mano no auditado frente a ADR-005.

### Evidencia T-11b (2026-12-16)

- 12 entidades y `codec.rs` en `authentication/infrastructure/postgres/`; SQL a mano solo para candado `advisory`, borrado por lotes (`ctid = ANY(ARRAY(SELECT … FOR UPDATE SKIP LOCKED))`) y arranque de migraciones, comentado. 5 pruebas de caracterización (`authn_postgres_characterization`), superadas antes y después.
- Verificado por el padre: `fmt` y `clippy` OK; `cargo test` con PostgreSQL 2967 pasan / 0 fallan; `sea_orm` solo en `infrastructure`.
- Diferencias: los instantes con fracción de segundo se truncan al leer (antes se redondeaban); un fallo de decodificación de columna da «storage failure» y marca la transacción como fallida. Los `ActiveModel` derivados conservan `Debug` sin redactar (se construyen y se insertan sin registrarse).

### Sesión sin el usuario (2026-12-23)

- 34. **Instrucción del usuario:** añadir T-12 y continuar sin commits hasta dejarlo completo; el usuario no está disponible: ante dudas, realizar la tarea y anotar la observación para el resumen de revisión. Incluye T-10.

| ID | Tarea | Ruta | Estado |
| --- | --- | --- | --- |
| T-12 | ADR-005 en `client_registry`, `key_management` y `audit_and_security`: migrar a entidades el SQL a mano que SeaORM pueda expresar y justificar el resto; sin cambio de comportamiento | delegado (escritor) | [x] hecha y verificada contra PostgreSQL real; pendiente de revisión humana |

ADR aplicables a T-12: ADR-001 a ADR-005 (leídos completos por el orquestador el 2026-12-23).

### Evidencia T-12 (2026-12-23)

- Reclamos del relay y de entregas, conteos, extracciones JSON y `registration_attempts` (entidad nueva) migrados; SQL a mano restante solo para candados `advisory`, arranque de migraciones y fragmentos `COLLATE "C"`, comentado.
- Verificado por el padre: `fmt` y `clippy` OK; `cargo test` con PostgreSQL 2967 pasan / 0 fallan; `sea_orm` solo en `infrastructure`.

### T-10 (pantallas HTML, BR-021): plan y evidencia

T-10a (verificada por el padre: `fmt`, `clippy`, `cargo test` con PostgreSQL, `sea_orm` solo en `infrastructure`): rutas `/signin/...`, 18 pruebas HTTP; la API JSON no cambia.

| ID | Tarea | Ruta | Estado |
| --- | --- | --- | --- |
| T-10a | Base HTML (escape, CSP, CSRF en formulario, español, sin JavaScript) y pantallas de inicio de sesión, selección de cuenta, segundo factor, inscripción (con QR), códigos de respaldo y bloqueo | delegado (escritor) | [x] hecha y verificada contra PostgreSQL real; pendiente de revisión humana |
| T-10b | Pantallas de recuperación, cierre de sesión y error | delegado (escritor) | [x] hecha y verificada contra PostgreSQL real; pendiente de revisión humana |

ADR aplicables: ADR-001 (Rust, sin `unsafe`), ADR-002/003/005 (sin persistencia nueva prevista), ADR-004 (sin cambios de eventos).

## Observaciones para revisar

- O-01. Docker Desktop estaba apagado y no hay servidor PostgreSQL local; el orquestador arrancó Docker Desktop para poder verificar.
- O-02. ADR-002 cita un rol SQL dedicado por contexto como mitigación; no se ha comprobado si el despliegue lo configura.

- O-03. Las tres consultas de reclamo usan `id IN (SELECT … LIMIT … FOR UPDATE SKIP LOCKED)`, que PostgreSQL puede reevaluar y superar el límite; ya ocurría con el SQL anterior y se conservó.
- O-04. Los comentarios de `identity_and_accounts` y `authentication` dicen que SeaORM no expresa consultas al catálogo (`pg_namespace`); es una exageración: se dejó como SQL del arranque de migraciones.
- O-05. ADR-005 mantiene «abierta» la acción de migrar dos contextos, ya hecha; no se editó la ADR aceptada.
- O-06. T-10: las pantallas van en rutas HTML propias y la API JSON `/authn` no cambia (reversible).
- O-07. T-10: sin JavaScript no hay cabecera `X-CSRF-Token`; los formularios llevan el token en un campo oculto, con la misma cookie y la comprobación de `Origin` (amplía la decisión 7).
- O-08. T-10: plantillas propias con escape, sin motor de plantillas; se admite una dependencia pequeña solo para el código QR de FR-041.
- O-09. WCAG 2.2 AA (NFR-008) requiere revisión manual y herramienta automática: no queda verificado.

- O-10. T-10a: no hay URL de vuelta a `authorization`; el flujo termina en una página propia y `prompt=none` muestra pantalla (FR-005 sin cumplir). **Resuelta por T-06 de `authorization`** (`4e29285`; ver A-16 de esa ODD).
- O-11. T-10a: `Referrer-Policy: no-referrer` hace que los formularios lleguen con `Origin: null`; las rutas HTML lo aceptan solo con `Sec-Fetch-Site: same-origin` y el token CSRF. Navegadores sin esa cabecera no pueden enviar (falla cerrado). Revisar.
- O-12. T-10a: la cookie CSRF es `SameSite=Strict`, así que llegar desde otro sitio emite un token nuevo y fallan formularios de otras pestañas.
- O-13. T-10a: el `GET` de entrada puede entregar un resultado SSO o iniciar un step-up sin CSRF (es el punto de redirección).
- O-14. T-10a: no se sirve Montserrat; sin revisión de accesibilidad ni prueba en navegador real; el límite de 10 min del login pendiente requiere juicio frente a WCAG 2.2.1.
- O-15. T-10a: código escrito antes que las pruebas; CSRF y bloqueo en la app compuesta no se vieron fallar. Sin pruebas HTML de step-up, `prompt=create/none`, cuenta desactivada ni identity caída. Dependencia nueva `qrcode` 0.15 sin *features* por defecto.

- O-16. T-10b: sin enlace «crear cuenta» (no hay pantalla de autorregistro); FR-022 cumplido en parte y `prompt=create` muestra «no disponible».
- O-17. T-10b: la entrada de cierre de sesión usa parámetros en la URL (`sid`, `sub`, `logout_hint`); `logout_hint` es un correo y puede quedar en logs de acceso. La SPEC no define la entrega desde `authorization`. **Revisar.**
- O-18. T-10b: `GET …/recovery` no comprueba la solicitud pendiente (el error aparece al enviar); queda algo por debajo de FR-002.
- O-19. T-10b: cancelar una recuperación deja su registro hasta que expira (10 min); no hay campo de confirmar contraseña; las pantallas de cierre usan «No cerrar sesión».
- O-20. T-10b: sin pruebas en pantallas de recuperación para límite de 5 sesiones, límite y fallo de envío de código ni código de respaldo, ni del 503 en cierre.

### Evidencia T-10b y verificación final (2026-12-23)

- Pantallas `/signin/...` de recuperación y cierre de sesión y enlace «¿Olvidaste tu contraseña?». RED observado (9 fallos en pantallas y 1 en cableado).
- Verificado por el padre sobre el árbol completo: `fmt` y `clippy` OK; `cargo test` con PostgreSQL 72 binarios, 3005 pasan / 0 fallan / 0 ignoradas; `sea_orm` solo en `infrastructure`; sin `unsafe` ni `*.mutbak`; `CLAUDE.md` y `AGENTS.md` en paridad; sin commits.

## Resumen para revisión

**Revisar primero (seguridad):** O-11 (`Origin: null`), O-17 (correo en la URL de cierre), O-13 (`GET` de entrada sin CSRF), O-03 (reclamos que pueden superar el límite).

**Lo que impide usarlo en producción** (actualizado el 2026-12-30: `authorization` ya existe y O-10 está resuelta): correo solo de desarrollo; OQ-002 (lista local de contraseñas filtradas) abierta.

**SPEC incompleta en el código:** FR-022 (O-16), FR-002 en recuperación (O-18), NFR-008 sin revisión de accesibilidad (O-09, O-14); NFR de rendimiento sin medir.

**Fuera del primer corte (decisión 1):** US-008, US-012, US-017, US-018, US-019 y las partes de dispositivo de US-013, US-014 y US-020.

**Pendiente del usuario:** revisión (commit `5eaff10`); cerrar la acción de ADR-005 (O-05); ratificar nombres y decisiones provisionales.

## Siguiente paso

Revisión humana del «Resumen para revisión» (commit `5eaff10`).
