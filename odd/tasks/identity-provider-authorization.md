# Feature: identity-provider · authorization (implementación)

| Campo | Valor |
| --- | --- |
| Estado | T-01..T-14 implementadas y en el repositorio (`4e29285`, 2026-12-25); revisión humana sin registrar |
| Fecha de inicio | 2026-12-23 |
| Fuente | `docs/brain/identity-provider/authorization/SPEC.md` v0.8.2 y sus 25 US |
| Espejo Engram | Pendiente: herramientas Engram no disponibles |
| Regla del proyecto | **No hacer commits** (`CLAUDE.md`) |
| Flujo | Spec-First & ADR → ODD → TDD |

## Objetivo

Implementar el contexto `authorization` (esquema `idp_authorization`) siguiendo la SPEC al pie de la letra y los ADR.

## Instrucción del usuario (2026-12-23)

Actuar como desarrollador backend senior; donde la SPEC no diga nada, aplicar los mejores estándares documentados y lo más viable; el usuario no está disponible: terminar todo el trabajo y anotar aquí toda desviación para revisarla.

## ADR aplicables y cumplimiento

| ADR | Cómo se cumple |
| --- | --- |
| ADR-001 | Rust; sin `unsafe`; `rustfmt` y `clippy` sin advertencias |
| ADR-002 | Esquema propio `idp_authorization`; sin `FOREIGN KEY`/`JOIN` entre esquemas; lecturas sin `FOR UPDATE`; integración por ACL o eventos |
| ADR-003 | `sea_orm` solo en `infrastructure`, con traducción explícita |
| ADR-004 | Outbox propio en la misma transacción que el cambio y la auditoría; relay en proceso; entrega al menos una vez |
| ADR-005 | Entidad SeaORM por tabla en `infrastructure/postgres/entity/`; cada SQL a mano lleva su justificación |

No hay IDP-ADR.

## Alcance

- Se implementan las historias `ready` y las `draft` que solo esperan aprobación (US-006, 015, 021, 022, 024, 025).
- US-011 (OQ-002) y US-017 (OQ-004) están bloqueadas: se implementa la parte segura descrita en D-04 y D-05.
- Fuera: PROP-001, PROP-002, flujo de dispositivo (OQ-016), `implicit`, `password`, `pairwise`.

## Reglas para cada escritor

1. Leer completos antes de escribir: `CLAUDE.md`, `docs/adr/README.md`, `docs/adr/identity-provider/README.md`, ADR-001..005, la SPEC de `authorization`, sus US implicadas y este documento. No editar este documento.
2. TDD: RED observado antes de implementar; decir con honestidad qué se observó.
3. Sin commits, sin `git checkout/restore/stash`.
4. Patrón de persistencia: el de `identity_and_accounts` y `audit_and_security` (entidades, ADR-005).
5. Verificar y reportar: `cargo fmt --check`; `cargo clippy --all-targets -- -D warnings`; `cargo test --no-fail-fast` con PostgreSQL real (`TEST_DATABASE_URL` de `.env.local`, sin imprimirla); `grep sea_orm` fuera de `infrastructure`; `grep unsafe`.
6. No preguntar: ante una duda, elegir la opción que falle cerrada y sea reversible, y reportarla como observación.

## Decisiones tomadas sin el usuario (revisar)

| ID | Decisión |
| --- | --- |
| D-01 | **Vínculo navegador ↔ solicitud (crítico).** La SPEC no ata la solicitud pendiente a un navegador (un atacante podría obtener el código de la víctima). Al reanudar y tras el consentimiento se exigen la cookie `__Host-` `SameSite=Lax` fijada en `/authorize` y una cookie de sesión de ranura que abra el `sid` entregado. Candidata a IDP-ADR. |
| D-02 | Al reanudar se revalidan `auth_time`, `acr` y `max_age` (`prompt=login` exige `auth_time` ≥ creación de la solicitud). Un solo código por solicitud. |
| D-03 | **Consentimiento inexistente.** Adaptador provisional: cliente no activo → `cliente_no_activo`; cliente propio → concedido; terceros → `temporarily_unavailable`. **Los clientes de terceros no pueden completar el flujo** hasta que exista `consent-and-grants`. **Resuelto el 2026-12-30:** lo sustituye el ACL a `consent-and-grants` (`identity-provider-consent-and-grants.md`). |
| D-04 | OQ-002: `client_credentials` concede solicitados ∩ registrados, sin `openid`, `profile`, `email`, `offline_access`; vacío → `invalid_scope`. Los clientes de registro abierto solo obtienen `ssf.manage` (FR-145). |
| D-05 | OQ-004: los tokens con `iat` ≤ `tokens_invalid_before` cuentan como revocados, aun tras reactivar; un barrido periódico registra la revocación y su evento. |
| D-06 | OQ-013: claves del cliente en caché mientras estén frescas (5 min); nunca caducadas ante error. |
| D-07 | OQ-015: authentication pide siempre confirmación de cierre; el rechazo se queda en «sesión sigue abierta», sin redirección. |
| D-08 | Un `sub` de `id_token_hint` distinto del autenticado → `login_required`. |
| D-09 | Un `acr` esencial en `claims` se pasa a authentication como `acr_values` y se verifica. |
| D-10 | Presentar un código canjeado o un refresh rotado revoca aunque lo presente otro cliente autenticado. |
| D-11 | Los ID tokens no pueden revocarse de verdad (FR-059): se registra el `jti`. |
| D-12 | **Conflicto BR-002 (PKCE obligatorio) vs NFR-006:** se mantiene PKCE; la conformidad OIDF Basic/Dynamic probablemente fallará. |
| D-13 | Carrera sin fila que bloquear (un código o token `client_credentials` emitido durante una revocación masiva podría sobrevivir): se cierra con candado `advisory` por cliente/sesión en emisión y revocación (T-09, T-11). |
| D-14 | Orden de bloqueo en PostgreSQL: códigos → familias → tokens de acceso. |
| D-15 | RFC 9207: las respuestas de autorización incluyen `iss` (la SPEC no lo pide; defensa contra *mix-up* del BCP de OAuth). |
| D-16 | Tras un formulario POST, la vuelta al cliente usa una página con `meta` refresh y enlace (un 303 lo bloquea `form-action 'self'`). Ruta `GET /authorize/consent/{id}` inventada para el retorno de consentimiento. Evento local `authorization_code_issued` (más allá de FR-115). |
| D-17 | `client_assertion`: `exp` ≤ ahora + 600 s; `resource` repetible en `/token` (RFC 8707, se aparta de la letra de FR-046); el 429 usa `too_many_requests`; si no se puede auditar o contar, 503. |
| D-18 | El ID token lleva además `sid` y `jti`; claims de `profile`/`email` se dejan a `/userinfo`; `redirect_uri` ausente → `invalid_grant`; cuenta/cliente inactivo o fallo de firma dejan el código sin gastar (503 en firma); la familia de refresh conserva todos los recursos autorizados. |
| D-19 | API de administración de tokens: exige el emisor en `aud` (el admin pide `openid`) y ningún scope, porque la SPEC no nombra ninguno. **Revisar:** un resource server que reciba un token `openid` de administrador con `acr=mfa` podría reutilizarlo aquí; un scope o recurso dedicado lo cerraría (candidata a IDP-ADR). |
| D-20 | `Authorization` solo es contexto requerido de *discovery* cuando está habilitado; se añade `authorization_response_iss_parameter_supported: true`; con authorization habilitado se ignora `IDP_SSF_CLIENTS` (la elegibilidad sale de client-registry). |
| D-21 | Límite de 2 s por llamada de `authorization` a otros contextos, falla cerrado (la SPEC no fija valor; se toma el de `authentication` BR-029 y FR-143). No es configurable; todo puerto nuevo hacia otro contexto debe envolverse con `Deadline`. |

## Observaciones para revisar

- A-01. Divergencia previa con ADR-002: un solo rol de `IDP_DATABASE_URL` para todos los esquemas (el ADR pide rol SQL dedicado por contexto).
- A-02. `client-registry` publica con un publicador `Noop` (señalado en ADR-004): los avisos de suspensión no llegan; se suple con D-05. **Actualización (2026-12-30):** `client-registry` ya publica por su outbox; `authorization` sigue con D-05 y no se suscribe.
- A-03. FR-107 y FR-136 no tienen todavía emisor real (identity no cambia estados; consent no existe): se entregan los casos de uso de entrada con pruebas. Actualización (2026-12-30): FR-136 ya tiene emisor (`consent-and-grants`); FR-107 sigue sin él.
- A-04. `prompt=create` termina en la pantalla de authentication «registro no disponible».
- A-05. T-01: queda el archivo temporal `apps/identity-provider/tests/client_registry_zz_red.rs` (una línea de comentario); `rm` está denegado por las reglas, **borrarlo a mano**.
- A-06. FR-101 del registro es ambiguo; se exige que lo pedido sea exactamente `ssf.manage` (falla cerrado).
- A-07. La migración de `tokens_invalid_before` no rellena clientes ya suspendidos (aún no había tokens). Un cliente revocado se juzga por su estado.
- A-08. T-02: la solicitud pendiente expira exactamente a los 600 s (US-006); el adaptador provisional de authentication la da por viva en el segundo 600.
- A-09. T-02: una autenticación posterior a la solicitud satisface `prompt=login` y `max_age`; `acr` esencial con solo valores no soportados deniega; un fallo de PKCE no quema el código; `login_hint` limitado a 512 caracteres (SPEC sin límite).
- A-10. T-02: `ClientId` admite hasta 128 caracteres visibles (más laxo que el registro, para ejemplos de la SPEC). La SPEC no fija vida máxima de `client_assertion` (decidir en T-07).
- A-11. T-03: `\u0000` en `login_hint`/`claims` lo rechaza `jsonb` como indisponibilidad (T-05 debe rechazar caracteres de control). Las filas de auditoría no guardan el id del mensaje de outbox. No probado: relay contra PostgreSQL, pérdida de la base a mitad de transacción, rendimiento.
- A-12. T-04: `client_secret_jwt` no se implementa (`client-registry` no lo admite y solo guarda hashes). Request object `none` solo si el cliente lo registró. Se comprueban `iss/aud/exp/nbf` si vienen (más estricto). Los `id_token_hint` cifrados se rechazan.
- A-13. T-04: un `id_token_hint` expirado firmado con una clave ya retirada del JWKS se rechaza, aunque FR-030 acepta expirados. Caché de JWKS: re-descarga ante `kid` desconocido como máximo cada 30 s.
- A-14. T-04: `verify_secret` ignora la suspensión (T-07 debe comprobar el estado); `QueryAccount` audita cada consulta; un cliente puede registrar `userinfo_signed_response_alg: none` (T-10).
- A-15. T-05: los parámetros de la query no presentes en el request object se conservan (fusión OIDC, no RFC 9101 estricto); `/authorize` es anónimo y crea una fila por solicitud válida **sin límite de tasa** (revisar); un `POST` entre sitios no recibe la cookie `Lax` y emite otra vinculación; `HEAD` también crea solicitud; límite de cuerpo propio de 256 KiB.
- A-16. T-06: **RED no observado** (código antes que pruebas). El consentimiento se consulta solo por id de solicitud, sin atarse a `sub`; la comprobación de cuenta ocurre dentro de la transacción con bloqueo y sin *timeout* (US-022, T-14). No implementado: re-aceptación de términos. `prompt=none` por `GET` ahora redirige (FR-005) y sustituye la página «Vuelve a la aplicación».
- A-17. T-07: el bloqueo por par se lee antes de procesar (una ráfaga concurrente puede superar 10 intentos); tras un NAT se puede bloquear a un cliente legítimo; sin IP de socket todos comparten `0.0.0.0`.
- A-18. T-08: un `code_verifier` ausente o mal formado se rechaza antes de buscar el código (no revoca si el código ya estaba canjeado); firma y consultas externas ocurren con la fila bloqueada y sin *timeout* (T-14).
- A-19. T-09: un scope retirado del registro tras consentir permanece en la familia; el reuso no se detecta si el cliente está suspendido o sin el grant; `client_credentials` con cliente suspendido a mitad responde `invalid_client` 400 aun con Basic; D-13 sin prueba directa de carrera.
- A-20. T-10: introspección HTTP solo para resource servers del catálogo (contextos internos, en proceso); `/revoke` de token vivo ajeno responde 400 (FR-092); `/introspect` y `/revoke` sin límite de tasa ni bloqueo IP (la SPEC solo los pide en `/token`); sin CORS en `/userinfo`; cada `userinfo` consulta la cuenta y genera auditoría en identity.
- A-21. T-11 (**revisar**): posible hueco de FR-140: si los avisos de sesión cerrada revocan todo antes del aviso de baja de cuenta, ningún evento lleva `account_state` y audit no emite la señal de cuenta. Los avisos de concesión y cuenta no llevan id ni instante (un duplicado tardío revocaría tokens nuevos; falla cerrado).
- A-22. T-11: `/logout` crea filas sin autenticación ni límite de tasa; si ninguna sesión del navegador coincide con el *hint* se vuelve al cliente igualmente; rutas `/logout/resume/{id}`, `?request=` y campo `request` inventados. Una ejecución de `authz_storage_contract` se colgó ~4 min con el mantenimiento en *stub* y no se ha repetido.
- A-23. **Decisión de SPEC pendiente (FR-140):** confirmado el hueco de A-21: si los avisos de sesión revocan todo antes del aviso de baja, no se emite la señal RISC `account-disabled` y `account-purged` puede perder destinatarios. La SPEC solo exige evento «cuando revoca tokens»; no se cambió.
- A-24. T-12: formas de petición y respuesta propias; listado sin total y sin comprobar estado de cuenta por `sub`; sin límite de tasa.
- A-25. T-13: las revocaciones por recuperación de contraseña no generan señal (BR-016/FR-052/053 solo nombran cambio); los eventos de authorization no llevan `correlation_id`, así que la vía de clientes correlacionados de FR-053 queda inactiva.
- A-26. T-13: sin probar `serve()`/`main` con TLS real, rol SQL restringido, navegador real ni `/admin/tokens` con un administrador MFA en la app compuesta. RED solo observado en las reglas de auditoría.
- A-27. Las pruebas PostgreSQL de varios contextos leen `TEST_DATABASE_URL` solo del entorno y **se saltan en silencio** si no se exporta `.env.local`. La verificación válida es la que la exporta.
- A-28. **Prueba intermitente:** `authn_session_lifecycle::postgres::an_unreachable_authorization_keeps_the_notices_pending_until_it_answers` (línea 249) falló una vez con la suite completa (`removed: 0` en vez de 1); pasó 3/3 aislada y en la repetición completa del padre. Causa no investigada.

## Tareas

| ID | Tarea | US | Depende | Estado |
| --- | --- | --- | --- | --- |
| T-01 | `client-registry`: scope base `offline_access`, excepción `ssf.manage` (FR-100/101 del registro), `tokens_invalid_before` al suspender y en `ClientDetail` | 017 | – | [x] |
| T-02 | Dominio, puertos, UoW en memoria y configuración (catálogo de resource servers) | 002, 003 | – | [x] |
| T-03 | PostgreSQL: migraciones, entidades, contract tests, outbox y auditoría | 021 | T-02 | [x] |
| T-04 | ACLs (cliente, claves, cuenta) y JOSE (verificar JWS, cifrar JWE, caché JWKS) | 004, 005 | T-02 | [x] |
| T-05 | `GET/POST /authorize`, página de error, cabeceras | 001–005 | T-03, T-04 | [x] |
| T-06 | Orquestación login/consentimiento, emisión de código, `resume`, cambios en authentication | 006, 007 | T-05 | [x] |
| T-07 | `POST /token`: autenticación de cliente, límite, bloqueo IP | 008, 019 | T-03, T-04 | [x] |
| T-08 | Canje de código y contenido de tokens | 009, 012 | T-06, T-07 | [x] |
| T-09 | Refresh y `client_credentials` | 010, 011 | T-08, T-01 | [x] |
| T-10 | `/userinfo`, `/revoke`, `/introspect`, introspección interna, consulta de pertenencia | 013–015 | T-08 | [x] |
| T-11 | `/logout`, sumidero de sesión cerrada, barrido de suspensión, revocación por cuenta y concesión | 016, 017, 024 | T-06, T-09 | [x] |
| T-12 | API de administración de tokens con token real, `CheckAdministrator` y `acr=mfa` | 020 | T-10 | [x] |
| T-13 | Descubrimiento, cableado en `app.rs`, relay, tipos y reglas de audit | 018, 025 | T-10, T-11 | [x] |
| T-14 | Transversales: fallo cerrado, extremo a extremo, calidad, README, `.env.example`, resumen | 022, 023 | todas | [x] |

Eventos de outbox propuestos: `tokens_revoked_<causa>`, `code_reuse`, `refresh_reuse`, `pkce_failed`, `client_authentication_failed`, `token_rate_limited`; carga con `sub`, `client_ids[]`, `ip`, `correlation_id` como ya lee audit.

Ruta: cada tarea, delegada a un escritor (2+ archivos no triviales). Verificación del orquestador tras cada una.

## Evidencia

- **T-14**: límites de 2 s hacia otros contextos y auditoría de trazabilidad. El escritor: 3291/1 (ver A-28). El padre repitió con `TEST_DATABASE_URL` exportada: `fmt`, `clippy`, 88 suites, 3292/0, 0 `SKIPPED`.

- **T-13**: cableado en `app.rs`, *discovery*, relay del outbox, mantenimiento e integración con audit-and-security. El padre verificó con `TEST_DATABASE_URL` exportada: `fmt`, `clippy`, 87 suites, 3285/0, 0 líneas `SKIPPED`.

- **T-12**: `/admin/tokens` y `/admin/tokens/revoke` con token real, `CheckAdministrator` y `acr=mfa`. El escritor: RED 20/20, `cargo test` 3277/0; el padre repitió `fmt`, `clippy`, `authz_admin`.

- **T-11**: `/logout`, avisos de sesión cerrada, barrido de suspensión, revocación por cuenta y concesión, carreras D-13. Verificado por el padre: `fmt`, `clippy`, `cargo test` completo con PostgreSQL.

- **T-10**: `/userinfo`, `/revoke`, `/introspect`, introspección interna y pertenencia de clientes. El escritor: RED 36/36 (contra *stubs*), `cargo test` 3230/0; el padre repitió `fmt`, `clippy`, `authz_resource_access`.

- **T-09**: `refresh_token` (rotación, reuso) y `client_credentials`. El escritor: RED 28/28, `cargo test` 3194/0; el padre repitió `fmt`, `clippy`, `authz_grants`.

- **T-08**: canje de código, `TokenIssuer`, `revoke_scope`, claims. El escritor: RED 24/24 en memoria y PostgreSQL, `cargo test` 3166/0; el padre repitió `fmt`, `clippy`, `authz_code_exchange`, `authz_resume`.

- **T-07**: marco de `POST /token`, autenticación de cliente reutilizable, límite y bloqueo IP. El escritor: RED con *stubs* (16/16), `cargo test` 3141/0; el padre repitió `fmt`, `clippy`, `authz_token`.

- **T-06**: puertos reales authentication↔authorization, `resume`, consentimiento provisional, emisión de código. Verificado por el padre: `fmt`, `clippy`, `cargo test` completo con PostgreSQL. Pendiente: T-11 debe llamar `lock_revocation` e implementar `SessionEnded`; T-07/08 deben tomar `lock_issuance`.

- **T-05**: `GET/POST /authorize`, página de error, cookie `__Host-idp_authz` (D-01). El escritor: `cargo test` 3114/0; el padre repitió `fmt`, `clippy`, `authz_authorize`.

- **T-04**: puertos ACL y JOSE (JWS/JWE, caché JWKS), sin crates nuevos ni cambios en otros contextos. El escritor: `cargo test` 3096/0; el padre repitió `fmt`, `clippy`, `authz_jose`, `authz_acl`.

- **T-03**: esquema `idp_authorization`, 11 entidades, 5 migraciones, outbox, auditoría inmutable, purga; contrato compartido memoria/PostgreSQL (35). El escritor: `cargo test` 3073/0. El padre repitió `fmt`, `clippy` y el contrato. RED solo por compilación.

- **T-02**: dominio, puertos, adaptadores en memoria y catálogo (`IDP_AUTHZ_RESOURCE_SERVERS`, `IDP_AUTHZ_DEFAULT_RESOURCE_SERVER`; sin ambas el contexto queda deshabilitado). Verificado por el padre: `fmt`, `clippy`, pruebas `authz_*`; el escritor: `cargo test` con PostgreSQL 3038/0. RED solo por compilación.

- **T-01** (2026-12-23): `offline_access` base no predeterminado, `ssf.manage` para clientes confidenciales, `tokens_invalid_before` (migración `m20261223_000004`). El padre actualizó el conteo de migraciones en `storage_contract/postgres_only.rs`. Verificado por el padre: `fmt`, `clippy`, `cargo test` con PostgreSQL.

## Siguiente paso

Revisión humana (ver *Resumen para revisión*). No queda ninguna tarea de implementación abierta.

Actualización (2026-12-30): el usuario subió todo el contexto en un único commit de respaldo, `4e29285` (198 archivos), ya presente en `main` y `develop`; los commits sugeridos más abajo no se hicieron por separado.

## Resumen para revisión

**Estado:** T-01 a T-14 implementadas (commit `4e29285`). Última verificación (2026-12-23, PostgreSQL real): `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test --no-fail-fast` con 3292 superadas, 0 fallidas y 0 omitidas. Los resultados RED/GREEN de cada tarea están en *Evidencia*; en T-06 y en buena parte de T-13 no se observó RED.

**Antes de desplegar (bloqueos funcionales):**
1. ~~Los clientes de terceros no pueden completar el flujo (D-03).~~ Resuelto el 2026-12-30 con `consent-and-grants`.
2. PKCE obligatorio probablemente haga fallar la conformidad Basic/Dynamic OP de NFR-006 (D-12). La conformidad no se ha ejecutado.
3. Las bajas de cuenta no tienen emisor real (A-03). Las revocaciones de concesión sí, desde el 2026-12-30.
4. Un solo rol SQL para todos los esquemas: divergencia con ADR-002 anterior a esta tarea (A-01).

**Decisiones que conviene confirmar:** D-01 (vinculación navegador–solicitud, candidata a IDP-ADR), D-19 (audiencia de la API de administración; riesgo de reutilización del token por un *resource server*), D-21 (límite de 2 s), D-17 (`resource` repetible frente a la letra de FR-046).

**Decisión de SPEC pendiente:** A-23 (señal `account-disabled` que se pierde si las sesiones se cierran antes del aviso de baja; FR-140).

**Trazabilidad incompleta** (auditoría por ids citados en pruebas y muestreo del código, no revisión aserción por aserción):

| Id | Estado |
| --- | --- |
| NFR-001, NFR-002 | Sin medir carga ni disponibilidad. |
| NFR-006 | No ejecutado. |
| NFR-005, NFR-007 | Solo por inspección. |
| NFR-004 | Parcial: no se revisan los logs operativos. |
| FR-035, FR-127 | Sin prueba de comportamiento en `authorization`; `prompt=create` termina en «registro no disponible» (A-04). |
| FR-039 | Parcial: sin re-aceptación de términos. |
| FR-072, FR-106 | Condicionadas por OQ-002 y OQ-004. |
| FR-107, FR-136 | Casos de uso probados, sin emisor. |
| FR-112, FR-137, BR-017 | Parciales (A-24, A-20). |
| FR-140 | Hueco (A-23). |
| FR-046, FR-050, FR-059, FR-064, FR-109 | Desviaciones o límites anotados en D-17, D-11, A-17 a A-19. |
| BR-005, 008, 010, 019, 022, 024, 025, 030–034 | Ninguna prueba cita el id; cubiertas solo en parte vía FR relacionadas. |

**Sin probar:** `serve()`/`main` con TLS real y sus temporizadores, navegador real, carga, y el agotamiento del *pool* durante un bloqueo largo.

**Limpieza pendiente (manual):** borrar `apps/identity-provider/tests/client_registry_zz_red.rs` (A-05).

**Commits sugeridos** (no realizados; todo entró junto en `4e29285`): requisitos previos de `client-registry`; `authorization` (dominio, persistencia y ACL); endpoints; cambios de `authentication` para el retorno; integración en `app.rs` y `audit-and-security`.

**Engram:** copia espejo pendiente; las herramientas de memoria no están disponibles en esta sesión.

