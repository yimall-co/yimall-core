# Feature: identity-provider · identity-and-accounts (implementación, primer corte)

| Campo | Valor |
| --- | --- |
| Ubicación | `odd/tasks/identity-provider-identity-and-accounts.md` |
| Estado | Primer corte: T-01..T-05 hechas, verificadas y en el repositorio (`e3f784f`, 2026-12-14); revisión humana sin registrar. Segundo corte sin empezar (decisión 1) |
| Espejo Engram | `odd/identity-provider-identity-and-accounts/tasks` (PENDIENTE: herramientas Engram no disponibles al crear el documento) |
| Regla del proyecto | **No hacer commits** (`CLAUDE.md`): el usuario revisa y commitea |
| Flujo | Spec-First & ADR → ODD → TDD |
| ADR aplicables | ADR-001, ADR-002, ADR-003, ADR-004 (Aceptado) |
| Fuente | `docs/brain/identity-provider/identity-and-accounts/SPEC.md` v0.9.1 y sus 25 US |

## Objetivo

Implementar el primer corte del contexto `identity-and-accounts` (esquema `idp_identity_and_accounts`) con el patrón de `src/key_management` y `src/audit_and_security`: capas `domain` / `application` / `infrastructure` / `interface`, adaptadores memoria y PostgreSQL (SeaORM solo en `infrastructure`), contract tests y cableado en `src/app.rs`. Es la hoja del grafo de contextos: desbloquea `authentication` (verificación de contraseña y factores) y `authorization` (estado y claims por `sub`) y fija el contrato de eventos de cuenta que `audit-and-security` espera.

## Por qué este contexto

Análisis de dependencias (2026-12-10): `identity-and-accounts` no depende de nadie para lo esencial, no tiene OQ abiertas (16 respondidas) y 23 de sus 25 US están `ready`. `authentication`, `authorization` y `consent-and-grants` tienen OQ abiertas de device flow y dependen de él.

## Decisiones del usuario (2026-12-10)

1. **Alcance del primer corte:** núcleo **más TOTP y códigos de respaldo**: US-001, 002, 003, 004, 011, 012, 013, 017 y auditoría/integración mínima (US-022, 025, 024). Quedan para un segundo corte: US-005 (foto), 006 (perfil), 007 (cambio de correo), 008 (cambio de contraseña), 009/010 (borrado), 014, 015, 016, 018..021, 023.
2. **Correo:** puerto `EmailSender` con adaptador de desarrollo (sin SMTP real); `lettre`/SMTP real queda como siguiente paso. Nunca se registra el enlace o código en claro fuera del doble de desarrollo.
3. **Contraseñas:** Argon2id con parámetros por configuración y rehash al subir parámetros; comprobación de contraseñas filtradas con **lista local estática** (OQ-002 de `authentication` sigue abierta; sustituible después por HIBP k-anonymity).
4. **IP y límite de registro (BR-007, 10 por hora y por IP):** IP del socket (`ConnectInfo`, sin `X-Forwarded-For`, como `audit-and-security` decisión 4); contador **persistente en PostgreSQL** en el esquema del contexto.
5. **Auth de administrador:** `IDP_ADMIN_TOKEN` tras un puerto `AdminAuthenticator` propio del contexto (desviación documentada, mismo patrón de los otros tres contextos). El rol `admin` (US-017) se modela en el dominio y se aplicará cuando exista `authorization`. **Resuelto el 2027-01-01** en `identity-provider-administrator.md`: con `authorization` habilitado, el token estático no autentica.
6. **Eventos hacia `audit-and-security`:** usar los literales que defina la SPEC/US de `identity-and-accounts` (contrato provisional de carga: `sub`, `ip`, `account_state`, `client_ids`, `correlation_id`) y rellenar `SignalRules`/`DetectionRules` de audit, con tests de contrato entre ambos contextos. Si la SPEC no fija el literal de algún evento, el writer lo devuelve como duda.
7. **Puerto `AccountQuery`** (estado y claims por `sub`, FR-046/FR-088): se implementa con el contrato actual de la SPEC; si OQ-005 de `authorization` lo cambia, se ajusta después.
8. **PostgreSQL:** disponible (2026-12-10); las pruebas de contrato se ejecutan contra PostgreSQL real con `TEST_DATABASE_URL` de `apps/identity-provider/.env.local`.
9. **Rutas (ronda T-01, 2026-12-10):** API JSON bajo `/accounts` (`POST /accounts/register`, `POST /accounts/verify-email`, `POST /accounts/resend-code`), errores `{error, error_description}`; sin HTML. La administración irá bajo `/admin/accounts/...`.
10. **Mismo navegador (FR-005):** cookie de registro `HttpOnly; Secure; SameSite=Strict` con token aleatorio; se guarda su hash con la cuenta pendiente y la verificación lo exige.
11. **Clave TOTP (BR-026):** variable propia `IDP_ACCOUNTS_TOTP_KEY` (AES-256-GCM, 32 bytes en base64), autonomía respecto de `IDP_KEY_MASTER_KEY`; obligatoria solo si se habilita el segundo factor.
12. **Códigos de respaldo:** 10 códigos de 10 caracteres base32 (~50 bits), mostrados una sola vez, guardados solo como hash Argon2id y de un solo uso.
13. **Literales de eventos (ronda T-05, 2026-12-10):** snake_case sustantivo_participio: `account_registered`, `email_verified`, `registration_code_sent`, `registration_code_failed`, `second_factor_enrolled`, `second_factor_confirmed`, `backup_codes_generated`, `backup_code_used`, `totp_verified`, `totp_rejected`, `credentials_verified`, `credentials_rejected`, `account_queried`. Audit mapea `second_factor_*` y `backup_codes_generated` a credential-change y `credentials_rejected`/`totp_rejected` a «fallo de credenciales o de factor».
14. **Ruta de la consulta de auditoría de cuentas (US-022):** `GET /admin/accounts/audit-events` (filtros, páginas de 100, `AdminAuthenticator`, la consulta se audita).
15. **IP y navegador (FR-074):** VO opcional `RequestContext {ip?, user_agent?}` que pasa el llamador; ausente ⇒ el evento va sin esos campos; el user-agent se sanea y se acota a 256 caracteres.

## Ambigüedades de la SPEC no resueltas (no se infieren; se anotan)

Si una tarea las toca, el writer devuelve la duda al padre; no decide. Inventario del escritor de T-01 (2026-12-10):

- **BR-010 de `authentication`:** longitud en caracteres o bytes, qué es «símbolo», si «número» incluye dígitos Unicode, orden entre política y lista filtrada.
- **Correo (FR-014):** formato, IDN/Unicode, recorte y quién normaliza.
- **Alias (BR-009, FR-016):** «letras» ASCII o Unicode; alias ocupado por cuenta `borrada` o `pendiente` (BR-003 sí lo ocupa).
- **Edad (FR-015):** 29 de febrero en años no bisiestos y zona horaria de «hoy».
- **Teléfono (BR-016):** mínimo de dígitos E.164; vacío frente a ausente.
- **Lista filtrada (FR-082, OQ-002):** contenido abierto; US-004 la da por «API» y por «lista local».
- **T-02 (FR-003, 005, 008, 009, 011, 012, BR-004):** generación del código de 6 dígitos y 10 min; si el contador de 3 envíos/15 min cuenta los fallidos; «mismo navegador» sin cookie definida; carrera de altas simultáneas.
- **T-03 (FR-036, 037, NFR-007):** hash ficticio para igualar tiempos; forma de `AccountQuery` (FR-046); FR-062/090 hablan de access token y `acr` (desviación `IDP_ADMIN_TOKEN`, decisión 5).
- **T-04 (FR-041, BR-026, NFR-006):** clave de cifrado del secreto TOTP sin variable ni formato (¿`IDP_KEY_MASTER_KEY` o propia?); «último paso TOTP aceptado» por cuenta o por factor; formato y entropía de los 10 códigos de respaldo.
- **T-05 (FR-073, 105, 107, ADR-004):** tipos de evento sin literales cerrados; «identificador de origen único» sin formato; literal del contexto llamador.
- **Transversal:** las rutas HTTP de la API de cuentas están «por definir en el diseño» (SPEC sección 15).

## Tareas

| ID | Tarea | US | Ruta | Estado |
| --- | --- | --- | --- | --- |
| T-01 | Fundación: esqueleto del contexto, migraciones base, UoW, `Clock`, `AdminAuthenticator`, cabeceras comunes y `no-store`, VOs y validación de perfil y contraseña (política, lista filtrada local), puerto `PasswordHasher` (Argon2id) y `EmailSender` | 004 | delegado (escritor) | [x] hecha y verificada contra PostgreSQL real; pendiente de revisión humana |
| T-02 | Registro y verificación de correo: autorregistro, verificación, registro repetido y límite 10/hora por IP en PostgreSQL | 001, 002, 003 | delegado (escritor) | [x] hecha y verificada contra PostgreSQL real; pendiente de revisión humana |
| T-03 | Verificación de contraseña para `authentication`, `AccountQuery` (estado y claims por `sub`) y comprobación de administrador | 011, 013, 017 | delegado (escritor) | [x] hecha y verificada contra PostgreSQL real; pendiente de revisión humana |
| T-04 | Segundos factores: TOTP (secreto cifrado en reposo) y códigos de respaldo | 012 | delegado (escritor) | [x] hecha y verificada contra PostgreSQL real; pendiente de revisión humana |
| T-05 | Auditoría propia y eventos de salida con contrato hacia `audit-and-security`, no funcionales, cableado en `app.rs`, `.env.example`, README y verificación final | 022, 025, 024 | delegado (escritor) | [x] hecha y verificada contra PostgreSQL real; pendiente de revisión humana |

## Verificación exigida por tarea

`cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test` con `TEST_DATABASE_URL` real y con la variable vacía, `grep sea_orm` fuera de `infrastructure`, `grep unsafe`. TDD: RED y GREEN observados cuando haya prueba ejecutable; si no, RED a posteriori por mutación, dicho con honestidad.

## Evidencia T-01 (2026-12-10)

- `src/identity_and_accounts` (registrado en `src/lib.rs`). Dominio: `Email`, `PersonName`, `Alias`, `Phone`, `CalendarDate`, `BirthDate`, `AccountId`, `AdministratorId`, `SecretText`, `CandidatePassword`, `PasswordHash` (redactados), `RawProfile`/`Profile` (`validate` frente a `restore`). Aplicación: puertos `Clock`, `AdminAuthenticator`, `PasswordHasher`, `LeakedPasswordCheck`, `EmailSender`, `UnitOfWork`/`Transaction`; caso de uso `ValidateAccountData`. Infraestructura: `Argon2idPasswordHasher` (19456 KiB, 2 iteraciones, paralelismo 1, mínimos; `IDP_PASSWORD_ARGON2_*`), `LocalLeakedPasswords` (~55 entradas embebidas), `DevEmailSender` (buffer inspeccionable, sin logs), `StaticTokenAdminAuthenticator`, memoria y PostgreSQL (migración base `m20261210_000001_context_base` que fija el esquema `idp_identity_and_accounts` y no crea tablas), `IdentityAdapters`. Interfaz: `build_router` solo con 404 JSON, cabeceras comunes y `no-store`; sin rutas (US-004 solo define reglas).
- Dependencia nueva: `argon2 0.6.0` (`alloc`, `password-hash`), arrastra `blake2`, `password-hash`, `phc`.
- Verificación (padre): `fmt` OK; `clippy -D warnings` OK; `cargo test` con PostgreSQL real **1785 pasan, 0 fallan** (+99); `sea_orm` fuera de `infrastructure` y `unsafe` vacíos.
- RED a posteriori por mutación (4 detectadas: rango de longitud, clave de unicidad del alias, `needs_rehash`, capa `no_store`; edad mínima repetida a mano). Sobrevive la mutación de `commit` no-op de PostgreSQL: sin tablas no es observable hasta T-02.
- Decisiones menores: correo recortado, minúsculas y solo ASCII; alias solo letras ASCII; longitud de contraseña en caracteres, símbolo = cualquier carácter que no sea letra, número ni espacio; `validate_password` consulta la lista filtrada solo si cumple la política y falla cerrado (`CheckUnavailable`); `DevEmailSender` es el adaptador por omisión (sustituir en producción); `no-store` en todas las respuestas del contexto.

## Evidencia T-02 (2026-12-10)

- Dominio: `Account` (`register`/`restore`, `replace_registration`, `verify_email`, `pull_events`; estados `pendiente`/`activa`, origen, aceptación de términos versión "2026-12"), `RegistrationVerification`, `BrowserToken`/`TokenHash`, `VerificationCode`, `SourceIp`, límites en `rate_limit.rs`. Aplicación: `RegisterAccount`, `VerifyEmail`, `ResendVerificationCode`, `RegistrationPolicy`; `Transaction` gana `accounts()`, `verifications()`, `verification_sends()`, `registration_attempts()`. Tablas (migraciones 000002 y 000003): `accounts`, `registration_verifications`, `verification_sends`, `registration_attempts`; candados consultivos por correo y por IP. Rutas: `POST /accounts/register` (202 `{"status":"verification_required"}` + cookie `__Secure-idp_registration`, 24 h, `Path=/accounts`, `HttpOnly; Secure; SameSite=Strict`; 422 con `fields:[{field, rule}]` sin valores; 429 + `Retry-After`), `POST /accounts/verify-email` (200 `verified`, 400 `invalid_code`), `POST /accounts/resend-code` (siempre 202).
- Verificación (padre): `fmt` OK; `clippy -D warnings` OK; `cargo test` con PostgreSQL real **1900 pasan, 0 fallan** (+115); `sea_orm` fuera de `infrastructure` y `unsafe` vacíos; sin dependencias nuevas.
- RED a posteriori por mutación: 30 mutaciones, 29 detectadas; la restante es equivalente (su caso real se cubrió con una prueba nueva).
- Decisiones menores: código hasheado con `PasswordHasher` (Argon2id; 6 dígitos son forzables offline, mandan 10 min y 5 fallos); token de navegador con SHA-256; verificación localizada por el hash del token de la cookie; tiempo homogéneo (siempre se hashean contraseña y código); el código vale mientras `now < emitido + 600 s`; contador de 3 envíos/15 min con reserva devuelta si el correo falla; contador por IP cuenta todo envío de autorregistro (también inválidos); reemplazo conserva `sub` y `created_at`; alias lo ocupa toda cuenta no `deleted`; cuenta `deleted` con el mismo correo se trata como existente; fallo de envío deja una línea sin datos en stderr; eventos acumulados y descartados hasta T-05.

## Dudas de la SPEC surgidas en T-02 (no decididas)

1. FR-016 frente a BR-006: el 422 `alias/taken` revela que el alias está ocupado.
2. El aviso de FR-010 no cuenta contra los 3 envíos/15 min; solo lo acota el límite por IP. ¿Necesita límite propio?
3. Vigencia de la cookie (24 h) y límite exclusivo de los 10 minutos.
4. FR-083..085 y BR-027 (continuar la solicitud pendiente de `authentication`) quedan fuera.
5. Los intentos de registro vencidos solo se purgan al consultar la misma ventana; falta un job de housekeeping (T-05).
6. US-015 deberá relajar las columnas NOT NULL de perfil para altas del administrador.

## Evidencia T-03 (2026-12-10)

- Casos de uso de entrada (en proceso, sin rutas HTTP): `VerifyCredentials::execute(email, &SecretText) -> CredentialsOutcome::{Verified{sub,state}, Rejected}`, `QueryAccount::execute(&AccountId) -> Option<AccountView{state, claims}>` (claims `sub, email, email_verified, given_name, family_name, birthdate, preferred_username?, updated_at`), `CheckAdministrator::execute(&AccountId, AuthenticationLevel) -> AdministratorCheck::{Administrator, MfaRequired, NotAdministrator}`. Puertos `AccountQuery` y `AdministratorQuery` (PostgreSQL sin transacción ni `FOR UPDATE`, memoria sobre estado confirmado). Migración `m20261210_000004_admin_role` (`accounts.admin_role boolean NOT NULL`, CHECK: una cuenta pendiente no tiene rol, FR-103). `RestoredAccount` gana `admin_role`.
- Verificación (padre): `fmt` OK; `clippy -D warnings` OK; `cargo test` con PostgreSQL real **1947 pasan, 0 fallan** (+47); `sea_orm` fuera de `infrastructure` y `unsafe` vacíos; sin dependencias nuevas.
- RED a posteriori por mutación: 15 aplicadas, 14 detectadas; la restante (guarda de hash concurrente en el rehash) se cubrió con una prueba nueva.
- Decisiones menores: autentican activa, desactivada y en borrado; pendiente, borrada, correo inexistente o mal formado y contraseña errónea dan el mismo `Rejected`; una única verificación Argon2id por camino (hash ficticio con los mismos parámetros, cacheado en la instancia: **construir `VerifyCredentials` una sola vez y clonarla**); rehash oportuno en transacción aparte con guarda de concurrencia (si falla, no niega el acceso); `AccountQuery` devuelve `None` para pendiente, borrada y desconocido, sin hash, teléfono ni rol; es administrador solo con estado activa, rol y nivel `MultiFactor`.

## Dudas de la SPEC surgidas en T-03 (no decididas)

1. Si una cuenta `borrada` debe autenticar (se rechazó: FR-034 borra las credenciales).
2. Si `QueryAccount` debe devolver cuentas pendientes (FR-048 solo nombra inexistente y borrada).
3. Qué claims entrega una cuenta desactivada (se devuelven todos con el estado).
4. FR-062/FR-090 hablan de access token y `acr`; la consulta recibe el nivel ya resuelto.
5. OQ-005 de `authorization` puede cambiar la forma de `AccountQuery`.
6. US-013 dice «entre otros» claims; sin lista cerrada.
7. Sin prueba estadística de tiempo (NFR-007): solo igualdad de trabajo.

## Evidencia T-04 (2026-12-10)

- Dominio: `base32` propio (RFC 4648), `TotpSecret` (SHA-1, 6 dígitos, 30 s, ±1 paso, redactado, `zeroize`), `EncryptedSecret`, `SecondFactor` (`Totp`/`Email`, `Pending`/`Active`), `BackupCodeSet` (10 códigos de 10 caracteres base32, `getrandom` sin sesgo, hash Argon2id, un solo uso). Aplicación: puerto `SecretCipher`; casos de uso en proceso `EnrollTotp`, `ConfirmTotp`, `StoreTotpFactor` (vía FR-041), `StoreEmailFactor`, `ListSecondFactors`, `VerifyTotp`, `GenerateBackupCodes`, `UseBackupCode`; `CodeOutcome {Accepted, Rejected}` uniforme. Infraestructura: `AesGcmSecretCipher` (AES-256-GCM, nonce aleatorio, AAD = versión + cuenta, clave `IDP_ACCOUNTS_TOTP_KEY` por `with_totp_key_from_lookup`; sin clave, `NotConfigured` y fallo cerrado). Migración `m20261210_000005_second_factors` (`second_factors`, `backup_codes`, CHECKs, FK internas con cascada); candado consultivo por cuenta.
- Verificación (padre): `fmt` OK; `clippy -D warnings` OK; `cargo test` con PostgreSQL real **2047 pasan, 0 fallan** (+100); `sea_orm` fuera de `infrastructure` y `unsafe` vacíos; sin dependencias nuevas.
- TDD: RED observado antes de implementar en `base32` y `totp` (vectores RFC 4648 y RFC 6238 SHA-1); el resto con RED a posteriori por mutación: 22 mutaciones, 22 detectadas, 0 supervivientes.
- Decisiones menores: conviven la vía de la SPEC (`StoreTotpFactor`: `authentication` entrega secreto y código) y la vía de este contexto (`EnrollTotp` + `ConfirmTotp`); un TOTP activo no se sustituye (`AlreadyEnrolled`), uno pendiente sí; «último paso aceptado» por factor y solo se acepta un paso estrictamente mayor; los códigos de respaldo se generan sin exigir factor previo; se aceptan recortados y en minúsculas; emisor `otpauth://` = `Yimall`; solo cuentas `activa`; sin caso de uso para retirar factores (segundo corte).

## Dudas de la SPEC surgidas en T-04 (no decididas)

1. US-012 dice que `authentication` genera y confirma el secreto; se implementaron ambas vías.
2. Tolerancia ±1 y 6 dígitos vienen de BR-009 de `authentication`; «último paso» por factor, no por cuenta.
3. Cuenta desactivada o en borrado: no puede comprobar factores.
4. Los intentos de código de respaldo y TOTP no se limitan aquí (es de `authentication`).
5. Si guardar códigos de respaldo debe exigir ya un factor activo (FR-044 de `authentication`).
6. Cómo cambiar un TOTP ya activo: exige retirarlo antes y ese camino no existe todavía.
7. Cada intento de código de respaldo cuesta 10 verificaciones Argon2id con transacción y candado abiertos.

## Evidencia T-05 y cierre (2026-12-10)

- Eventos y auditoría: `AccountAuditEvent`/`AuditKind` (13 literales de la decisión 13 más `audit_queried`, solo local), `RequestContext`/`UserAgent` (saneado, ≤256, redactado), `audit_trail` (`outbox_message`, `record`, `record_alone`, `record_best_effort`), `QueryAccountAuditEvents`, `PurgeExpired`. Todos los casos de uso ganan `execute_with_context`; `execute` sigue igual salvo `VerifyCredentials::new` y `QueryAccount::new`, que ahora reciben un reloj. Migraciones 000006 (`outbox`) y 000007 (`audit_events`, `UNIQUE source_event_id`, trigger contra UPDATE/DELETE/TRUNCATE, sin FK a `accounts`); 7 migraciones, 11 tablas.
- Rutas: `GET /admin/accounts/audit-events` (filtros `type`, `sub`, `ip`, `from`, `to`; páginas de 100, `no-store`, autoauditada; 503 sin datos si no puede auditarse; el 400 nombra el parámetro, no el valor); `POST /accounts/register` pasa por `reject_blocked_ip` (429 si la IP está bloqueada).
- Mapeo hacia audit (`origin_context`, `documented_event_types`, `SignalRules::documented`, `DetectionRules::documented`): `second_factor_enrolled`/`second_factor_confirmed` → credential-change (Totp, Create); `backup_codes_generated` → (Totp, Update); `credentials_rejected` y `totp_rejected` → «fallo de credenciales o de factor». Prueba de extremo a extremo `tests/identity_audit_contract.rs`: eventos guardados una vez, 50 rechazos sobre 20 cuentas desde una IP crean una alerta, `second_factor_enrolled` genera un SET `credential-change`.
- Cableado (`src/app.rs`): `IdentityAccounts`, `build_app_with_identity`, `IdentityInitError`, `AuditSecurity::register_subscribers_of`; relay del outbox propio y tarea de limpieza (`IDP_ACCOUNTS_HOUSEKEEPING_INTERVAL_SECS`, 3600 s) con parada ordenada: purga intentos de registro >1 h, envíos >15 min, verificaciones >24 h. Variables: `IDP_DATABASE_URL`, `IDP_ADMIN_TOKEN`, `IDP_ACCOUNTS_TOTP_KEY` (opcional), `IDP_PASSWORD_ARGON2_MEMORY_KIB|ITERATIONS|PARALLELISM`. Un valor inválido detiene el arranque y nombra solo la variable. Documentado en `.env.example` y `README.md`.
- Verificación final (padre, desde `apps/identity-provider`): `fmt` OK; `clippy -D warnings` OK; `cargo test` con PostgreSQL real **2124 pasan, 0 fallan** (+77); sin residuos `*.mutbak`; `sea_orm` fuera de `infrastructure` y `unsafe` vacíos; sin dependencias nuevas en todo el feature salvo `argon2 0.6.0` (T-01).
- RED a posteriori por mutación: 12 aplicadas; 2 supervivientes iniciales (mapeos de `backup_codes_generated` y `second_factor_confirmed`, y literal `credentials_rejected`) cubiertas con pruebas nuevas.
- Decisiones menores: lecturas y rechazos se auditan en una transacción mínima cuyo fallo se traga (no se niega acceso por un fallo de auditoría de lecturas); las escrituras fallan si el evento no puede guardarse; un correo desconocido no genera evento (sin `sub`); un código de respaldo rechazado no tiene literal y no se audita; actores: la propia cuenta en registro/verificación/ConfirmTotp, el contexto `authentication`/`authorization` en el resto, el administrador en la consulta de auditoría.
- Cobertura NFR (US-024): NFR-004, NFR-008 (escaneo de auditoría y outbox buscando secretos y perfil), NFR-013 (inmutabilidad en SQL y HTTP), límite de cuerpo y cierre en fallo de la auditoría sin configurar. **No probados:** NFR-001/002/003 (rendimiento y disponibilidad), NFR-007 (tiempo estadístico), NFR-009..012 (pantallas), NFR-014 (TLS), NFR-015 (copias).

## Dudas de la SPEC surgidas en T-05 (no decididas)

1. FR-105: IP y navegador son opcionales; los eventos sin IP no alimentan detecciones por IP.
2. `CredentialType` de audit no tiene factor de correo ni códigos de respaldo; los mapeos son aproximaciones y `enrolled` y `confirmed` son ambos `Create`.
3. El selector de fallo de credenciales de audit acepta un solo origen: los fallos de `authentication` y de identity no se cuentan juntos sin modificar audit.
4. La escritura de auditoría extra en rutas con `sub` conocido puede añadir una diferencia de tiempo frente a un correo desconocido (NFR-007).
5. Una escritura `account_queried` por lectura frente a NFR-002.
6. La fuerza bruta sobre códigos de respaldo no se cuenta.
7. ¿Es aceptable el literal local `audit_queried`?

## Pendiente de revisión humana

Todo (commit `e3f784f`).

## Siguiente paso

Revisión humana de T-01..T-05 (commit `e3f784f`). `authentication` y `authorization` ya existen y consumen este contexto (2026-12-30); queda el segundo corte de la decisión 1.
