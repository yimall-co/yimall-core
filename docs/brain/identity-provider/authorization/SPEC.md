# SPEC: authorization (autorización de clientes OAuth 2.0 / OpenID Connect)

| Campo | Valor |
| --- | --- |
| Estado | en revisión |
| Versión | 0.8.4 |
| Responsable | `briancastro-bc` |
| Última actualización | 2027-01-01 |
| Relacionado | [README del Identity Provider](../README.md), [SPEC de client-registry](../client-registry/SPEC.md), [SPEC de key-management](../key-management/SPEC.md), [SPEC de authentication](../authentication/SPEC.md), [RFC 6749](https://www.rfc-editor.org/rfc/rfc6749), [RFC 6750](https://www.rfc-editor.org/rfc/rfc6750), [RFC 7636](https://www.rfc-editor.org/rfc/rfc7636), [RFC 7009](https://www.rfc-editor.org/rfc/rfc7009), [RFC 7662](https://www.rfc-editor.org/rfc/rfc7662), [RFC 8176](https://www.rfc-editor.org/rfc/rfc8176), [RFC 8707](https://www.rfc-editor.org/rfc/rfc8707), [RFC 9068](https://www.rfc-editor.org/rfc/rfc9068), [RFC 9700](https://www.rfc-editor.org/rfc/rfc9700), [OpenID Connect Core 1.0](https://openid.net/specs/openid-connect-core-1_0.html), [OpenID Connect RP-Initiated Logout 1.0](https://openid.net/specs/openid-connect-rpinitiated-1_0.html), [RFC 9470](https://www.rfc-editor.org/rfc/rfc9470), [SPEC de identity-and-accounts](../identity-and-accounts/SPEC.md), [SPEC de consent-and-grants](../consent-and-grants/SPEC.md) v0.2.0, [SPEC de audit-and-security](../audit-and-security/SPEC.md) v0.2.0, [ADR-004](../../../adr/ADR-004-use-transactional-outbox-with-in-process-relay-for-guaranteed-integration.md) |

**Convenciones del documento.**

- Los requisitos usan la sintaxis EARS en español: "Cuando…", "Mientras…", "Si…, entonces…", "Donde…", siempre con "deberá".
- "El servidor de autorización" es el sistema que describe este documento: el bounded context `authorization` del Identity Provider.
- Un requisito marcado **(bloqueado por OQ-xxx)** no se puede implementar ni verificar hasta resolver esa pregunta abierta (sección 17).
- Los nombres de parámetros, campos y errores del protocolo (`client_id`, `code_challenge`, `invalid_grant`, etc.) se escriben tal como los definen las RFC y OpenID Connect, sin traducir.
- "Redirigir con error" significa redirigir el navegador a la `redirect_uri` de la solicitud con los parámetros `error`, `error_description` y, si la solicitud lo traía, `state`, en la query (RFC 6749, sección 4.1.2.1).
- "Página de error" es la página HTML mínima de BR-020.

## 1. Resumen

El servidor de autorización implementa el flujo de OAuth 2.0 y OpenID Connect del Identity Provider de Yimall. Recibe las solicitudes de autorización de los clientes registrados en `client-registry`, valida la solicitud (cliente, `redirect_uri`, PKCE, scopes, recursos, request objects y parámetros de OpenID Connect), lleva al usuario por el inicio de sesión de `authentication` y el consentimiento de `consent-and-grants`, y emite el código de autorización. En el endpoint de token canjea ese código, refresca tokens y atiende `client_credentials`, emitiendo access tokens JWT (RFC 9068), ID tokens y refresh tokens opacos firmados por `key-management`. Además expone userinfo, revocación (RFC 7009), introspección (RFC 7662) y cierre de sesión iniciado por el cliente, una API de administración para revocar y consultar tokens, y un registro de auditoría.

## 2. Planteamiento del problema

El Identity Provider de Yimall ya registra clientes (`client-registry`) y gestiona sus claves (`key-management`), pero nadie emite tokens. Sin este contexto:

- las aplicaciones propias de Yimall no pueden iniciar sesión ni obtener tokens para llamar al `resource-server`;
- los integradores externos se registran, pero no pueden usar el protocolo después del registro;
- el `resource-server` no recibe access tokens que pueda verificar para proteger sus recursos;
- los servicios máquina a máquina no obtienen tokens con `client_credentials`.

La RFC 6749 define el marco, pero deja decisiones al servidor (vida de los tokens, formato, PKCE, rotación de refresh tokens, revocación). Este documento fija esas decisiones para el Identity Provider de Yimall.

Objetivos:

1. Emitir tokens con los grant types que admite `client-registry` (`authorization_code`, `refresh_token`, `client_credentials`), con PKCE obligatorio.
2. Cumplir OpenID Connect en los planes de conformidad «Basic OP», «Config OP» y «Dynamic OP» de la OpenID Foundation.
3. Permitir al `resource-server` validar tokens de forma local (JWKS) y saber si siguen activos (introspección).
4. Cortar el acceso de inmediato ante un cliente suspendido o revocado, una cuenta desactivada, un cierre de sesión o un token robado detectado por reuso.

## 3. Objetivos y métricas de éxito

| Objetivo | Métrica | Meta | Cómo se mide |
| --- | --- | --- | --- |
| Conformidad con OpenID Connect | Porcentaje de pruebas que pasan en los planes «Basic OP», «Config OP» y «Dynamic OP» de la suite de conformidad de la OpenID Foundation | 100 % | Ejecución de la suite contra un despliegue de prueba (NFR-006) |
| Apps propias e integradores operan | Clientes propios y de terceros que completan el flujo `authorization_code` con PKCE y llaman al `resource-server` | 100 % de los clientes de prueba | Pruebas de extremo a extremo |
| Corte de acceso inmediato | Tokens que la introspección informa como activos después de una revocación, suspensión, baja de cuenta, cierre de sesión o reuso detectado | 0 | Pruebas de aceptación de las historias de revocación |
| Rendimiento | p95 de `/token`, introspección y userinfo | ≤ 200 ms a 100 solicitudes/s | Prueba de carga (NFR-001) |

## 4. No objetivos

- Autenticar al usuario, mostrar la pantalla de inicio de sesión o mantener la sesión del usuario en el Identity Provider (contexto `authentication`).
- Decidir si hace falta el consentimiento, mostrarlo o guardarlo (contexto `consent-and-grants`).
- Registrar clientes o validar sus metadatos (contexto `client-registry`).
- Generar, custodiar, rotar o publicar claves, o servir el JWKS y el documento de descubrimiento (contexto `key-management`). El servidor de autorización solo pide firmas y descifrados.
- Guardar los datos del usuario que forman los claims (contexto `identity-and-accounts`).
- Proteger los recursos del `resource-server`; este contexto solo le entrega tokens verificables y la introspección.

## 5. Alcance

### Dentro del alcance (MVP)

- Endpoint de autorización con `response_type=code` y PKCE obligatorio con `S256`.
- Endpoint de token con los grant types `authorization_code`, `refresh_token` y `client_credentials`, y los métodos de autenticación de cliente `none`, `client_secret_basic`, `client_secret_post` y `private_key_jwt`.
- Access tokens JWT (RFC 9068) de 15 minutos, ID tokens de 15 minutos y refresh tokens opacos con rotación y detección de reuso.
- Resource Indicators (RFC 8707) con un catálogo de resource-servers en la configuración.
- Parámetros de OpenID Connect: `nonce`, `state`, `prompt`, `max_age`, `acr_values`, `claims`, `login_hint`, `id_token_hint` y request objects por valor (`request`).
- Endpoint userinfo.
- Revocación de tokens (RFC 7009).
- Introspección de tokens (RFC 7662) para los resource-servers.
- Cierre de sesión iniciado por el cliente (OpenID Connect RP-Initiated Logout 1.0).
- Efecto de la suspensión y revocación de clientes y de la baja de cuentas sobre los tokens.
- Campos del documento de descubrimiento que aporta este contexto.
- Límite de intentos fallidos en el endpoint de token.
- API de administración: revocar los tokens de un cliente o de un usuario y consultar los tokens activos.
- Auditoría de emisiones, revocaciones, rechazos de seguridad y consultas del administrador.

### Fuera del alcance

| Ítem | Propuesta |
| --- | --- |
| Aviso de cierre de sesión a los demás clientes (Front-Channel y Back-Channel Logout) | [PROP-001](proposals/PROP-001-front-and-back-channel-logout.md) |
| Request objects por referencia (`request_uri`) | [PROP-002](proposals/PROP-002-request-objects-by-reference.md) |
| Grant types `implicit` y `password` | [PROP-005 de client-registry](../client-registry/proposals/PROP-005-implicit-and-password-grants.md) |
| Subject type `pairwise` | [PROP-003 de client-registry](../client-registry/proposals/PROP-003-pairwise-subject-type.md) |

## 6. Usuarios y actores

| Actor | Descripción | Permisos / capacidades |
| --- | --- | --- |
| Usuario final | Persona dueña de los datos (resource owner) que autoriza a un cliente desde su navegador. | Iniciar el flujo desde un cliente, autenticarse en `authentication`, consentir en `consent-and-grants` y cerrar sesión. |
| Cliente | Aplicación registrada en `client-registry`. Es **pública** si su `token_endpoint_auth_method` es `none` y **confidencial** en otro caso; es **propia** o **de tercero** según su nivel de confianza. | Pedir autorización, canjear códigos, refrescar tokens, usar `client_credentials` (solo confidenciales), llamar a userinfo, revocar sus propios tokens y pedir el cierre de sesión. |
| Resource-server | Servicio que protege recursos y recibe access tokens. Está en el catálogo de resource-servers (BR-011) y es también un cliente confidencial registrado. | Verificar access tokens con el JWKS y consultar la introspección de los tokens dirigidos a él. |
| Administrador | Persona que opera el Identity Provider. Se autentica mediante `identity-and-accounts`. | Revocar todos los tokens de un cliente o de un usuario y consultar los tokens activos. |
| Contextos internos | `client-registry`, `key-management`, `authentication`, `consent-and-grants`, `identity-and-accounts` y `audit-and-security`. | Ver sección 8 (dependencias). |

## 7. Glosario

| Término | Definición | Ejemplo |
| --- | --- | --- |
| Servidor de autorización | Este contexto: emite códigos y tokens (RFC 6749). | |
| Solicitud de autorización | Petición del cliente al endpoint de autorización, a través del navegador del usuario, para obtener un código. | `GET /authorize?response_type=code&client_id=…` |
| Solicitud pendiente | Solicitud de autorización ya validada que espera el resultado del inicio de sesión y del consentimiento. | |
| Código de autorización | Valor de un solo uso que el cliente canjea por tokens en el endpoint de token. Vive 60 segundos (BR-003). | |
| Access token | Token que el cliente presenta al resource-server o a userinfo. Es un JWT firmado (RFC 9068) que vive 15 minutos. | |
| ID token | JWT de OpenID Connect que describe la autenticación del usuario ante el cliente. Vive 15 minutos. | |
| Refresh token | Valor opaco que permite obtener tokens nuevos sin volver a pasar por el navegador. Se guarda solo como hash. | |
| Familia de refresh tokens | Cadena de refresh tokens que nacen de un mismo canje de código: cada uso entrega el siguiente. Vive como máximo 30 días desde que se creó (BR-006). | |
| Rotación | Entregar un refresh token nuevo en cada uso e invalidar el anterior. | |
| Reuso | Presentar un refresh token ya rotado o un código ya canjeado. Indica un posible robo. | |
| PKCE | Proof Key for Code Exchange (RFC 7636). El cliente envía un `code_challenge` al pedir el código y el `code_verifier` al canjearlo. | `code_challenge_method=S256` |
| `S256` | Método de PKCE en el que `code_challenge` = BASE64URL(SHA-256(`code_verifier`)). | |
| Scope | Permiso que pide el cliente. Los scopes base son `openid`, `profile`, `email` y `offline_access` (BR-010). | `openid profile` |
| Recorte de scopes | Conceder solo los scopes pedidos que el cliente tiene registrados, sin rechazar los demás. | |
| `offline_access` | Scope de OpenID Connect que pide un refresh token para acceder sin que el usuario esté presente. | |
| Resource-server | Servicio que protege recursos con access tokens. Se identifica con una URI absoluta. | `https://api.yimall.co` |
| Catálogo de resource-servers | Lista de resource-servers válidos, con su URI, su `client_id` y cuál es el predeterminado. Se define en la configuración (BR-011). | |
| Resource Indicator | Parámetro `resource` (RFC 8707) con el que el cliente indica a qué resource-server va dirigido el access token. | |
| Audiencia (`aud`) | Claim que indica para quién es un token. | |
| Issuer | Identificador del Identity Provider; es el valor de `iss` en los tokens. | `https://idp.yimall.co` |
| Request object | JWT que lleva los parámetros de la solicitud de autorización, firmado y/o cifrado (OpenID Connect Core, sección 6). | |
| `prompt` | Parámetro que pide forzar (`login`, `consent`, `select_account`, `create`) o evitar (`none`) la interacción con el usuario. `create` pide el autorregistro. | `prompt=none` |
| `max_age` | Segundos máximos desde la última autenticación del usuario. | `max_age=300` |
| ACR | Authentication Context Class Reference: nivel de autenticación. Valores admitidos: `pwd` (contraseña) y `mfa` (doble factor). | `acr_values=mfa` |
| `auth_time` | Instante en que el usuario se autenticó por última vez. | |
| Sesión | Sesión del usuario en el Identity Provider, mantenida por `authentication`. | |
| Introspección | Consulta del resource-server para saber si un token sigue activo (RFC 7662). | |
| Revocación | Invalidar un token antes de que expire (RFC 7009 o por las reglas de este documento). | |
| `jti` | Identificador único de un JWT. | |
| Página de error | Página HTML mínima que se muestra cuando no se puede redirigir al cliente (BR-020). | |
| Nivel de confianza | `propio` (cliente de Yimall) o `tercero`; lo define `client-registry`. | |
| Transactional Outbox | Patrón en el que el servidor de autorización guarda el evento en su propio esquema, en la misma transacción que el cambio, y lo entrega después al menos una vez ([ADR-004](../../../adr/ADR-004-use-transactional-outbox-with-in-process-relay-for-guaranteed-integration.md), Aceptado). | — |
| Consulta de pertenencia | Consulta síncrona de `audit-and-security` de los `client_id` con tokens activos para un `sub` (glosario de `audit-and-security`). | — |
| Bloqueo global de IP | Prohibición temporal (1 hora) que decide `audit-and-security` para una IP que ataca muchas cuentas; se consulta con «¿IP bloqueada?» (BR-009 de `audit-and-security`). Es distinto del límite por par (`client_id`, IP) de BR-018. | IP 203.0.113.7 bloqueada 1 hora |
| Cabeceras de seguridad comunes | Cabeceras HTTP que toda respuesta del Identity Provider incluye (BR-010 de `audit-and-security`). | `X-Content-Type-Options: nosniff` |

## 8. Supuestos, restricciones y dependencias

- **Supuestos:**
	- Los clientes ya pasaron las validaciones de metadatos de `client-registry` (redirect URIs, grant types, métodos de autenticación, algoritmos, `jwks`/`jwks_uri`).
	- El usuario usa un navegador para el endpoint de autorización y el cierre de sesión.
- **Restricciones:**
	- Lenguaje Rust y base de datos Postgres (README del Identity Provider y del proyecto).
	- Solo `response_type=code`; los grant types son los de BR-012 de `client-registry`.
	- El catálogo de resource-servers y el de scopes se definen en la configuración; cambiarlos requiere un despliegue.
- **Dependencias:**
	- `client-registry`: consulta síncrona de cada cliente (metadatos, estado y nivel de confianza) y verificación del `client_secret` (FR-085, FR-086 y BR-019 de ese contexto). Este documento responde su OQ-029 (efecto de la suspensión: BR-012). `offline_access` ya figura en los scopes base de su BR-021 (BR-010 de este documento; `client-registry` v0.7.0).
	- `key-management`: firma de access tokens, ID tokens y respuestas de userinfo, y descifrado de request objects (FR-021 a FR-025 de ese contexto). Este documento responde su OQ-001: la vida máxima de un token firmado es 15 minutos (BR-008).
	- `authentication`: autentica al usuario, mantiene la sesión y cierra la sesión. Contrato acordado ([SPEC de authentication](../authentication/SPEC.md) v0.4.0, BR-019, FR-001 a FR-005, FR-052, FR-054 a FR-057): el servidor de autorización redirige el navegador con el identificador opaco de la solicitud pendiente; `authentication` lee de ella `prompt`, `max_age`, `acr_values`, `login_hint` y el `sub` de `id_token_hint`, y devuelve `sub`, `auth_time`, `acr`, `amr` y `sid`, o `cancelado`, `login_required`, `account_selection_required` o `interaction_required`; confirma y cierra la sesión indicada (o devuelve `cierre_rechazado`) y avisa cada sesión cerrada con su `sid` y causa. El flujo de dispositivo sigue abierto (OQ-016).
	- `consent-and-grants`: decide si hace falta el consentimiento, lo muestra y guarda las concesiones. Contrato acordado ([SPEC de consent-and-grants](../consent-and-grants/SPEC.md) v0.2.0, BR-014, BR-015, FR-001, FR-021, FR-035, FR-046 y FR-053; responde OQ-014): el servidor de autorización consulta de forma síncrona la decisión de consentimiento con `sub`, `client_id`, scopes recortados, claims pedidos, la indicación de si `prompt` incluye `consent` y el id de la solicitud pendiente, y recibe `concedido` con scopes y claims, `requerido`, `cliente_no_activo` o el error `temporarily_unavailable`; si es `requerido` y no hay `prompt=none`, redirige el navegador a la pantalla de consentimiento con el id opaco de la solicitud pendiente; al volver, lee el resultado por ese id: `aceptado` con scopes y claims, `rechazado`, `sin_decisión` o `no_encontrado`. `consent-and-grants` lee la solicitud pendiente y avisa, con reintentos hasta que se confirme, la revocación de una concesión con `sub`, `client_id` y causa para que se revoquen los tokens de ese par. El paso por `consent-and-grants` del flujo de dispositivo usa el mismo contrato (FR-009 de ese contexto; OQ-016).
	- `identity-and-accounts`: datos del usuario para los claims, identificador `sub`, estado de la cuenta, avisos de baja y comprobación del administrador. Contrato en su [SPEC](../identity-and-accounts/SPEC.md) (FR-045 a FR-050, FR-062 y FR-095).
	- `resource-server`: verifica los access tokens con el JWKS y consulta la introspección.
	- `audit-and-security` ([SPEC de audit-and-security](../audit-and-security/SPEC.md) v0.2.0): recibe por el `EventBus` con Transactional Outbox ([ADR-004](../../../adr/ADR-004-use-transactional-outbox-with-in-process-relay-for-guaranteed-integration.md), Aceptado) los eventos de revocación y de rechazo (FR-138; BR-001 de ese contexto), con los `client_id` afectados y, en la causa «baja de la cuenta», el estado alcanzado (FR-139, FR-140; FR-052 a FR-055, FR-080 y BR-023 de ese contexto); consulta la introspección como contexto interno (FR-137; FR-037 de ese contexto) y los `client_id` con tokens activos de un `sub` (FR-141); responde «¿IP bloqueada?» para el endpoint de token (FR-142, FR-143); define las cabeceras HTTP de seguridad comunes (FR-144).

## 9. Visión general de la solución

**Flujo con código de autorización (usuario presente).**

1. El cliente genera un `code_verifier`, calcula su `code_challenge` (`S256`) y redirige el navegador del usuario al endpoint de autorización con `client_id`, `redirect_uri`, `response_type=code`, `scope`, `state`, `code_challenge` y, si quiere, `nonce`, `resource`, `prompt`, `max_age`, `acr_values`, `claims`, `login_hint`, `id_token_hint` o un `request` object.
2. El servidor de autorización valida el cliente y la `redirect_uri`. Si alguno falla, muestra una página de error y no redirige. Si fallan otros parámetros, redirige al cliente con el error.
3. Recorta los scopes, resuelve los resource-servers y guarda la solicitud pendiente.
4. Pide a `authentication` que autentique al usuario según `prompt`, `max_age`, `acr_values` y las pistas, y consulta a `consent-and-grants` la decisión de consentimiento de los scopes y claims. Si hace falta el consentimiento, redirige el navegador a la pantalla de consentimiento y, al volver, lee el resultado.
5. Si el usuario se autentica y consiente, emite un código de 60 segundos y redirige al cliente con `code` y `state`.
6. El cliente canjea el código en el endpoint de token con su autenticación y el `code_verifier`. Recibe un access token (15 min), un ID token (15 min, si concedió `openid`) y un refresh token (si concedió `offline_access`).
7. El cliente llama al `resource-server` con el access token. El `resource-server` verifica la firma con el JWKS y, si necesita saber si fue revocado, consulta la introspección.
8. Cuando el access token expira, el cliente usa el refresh token y recibe uno nuevo; el anterior queda invalidado. Si alguien presenta un refresh token ya usado, se revoca toda la familia.

**Máquina a máquina.** Un cliente confidencial pide `grant_type=client_credentials` en el endpoint de token y recibe un access token cuyo `sub` es su `client_id`, sin refresh token ni ID token.

**Cortes de acceso.** Revocar un cliente lo deja sin acceso de inmediato. Suspenderlo, además, revoca para siempre sus tokens. Desactivar o borrar una cuenta revoca los tokens de ese usuario. Cerrar sesión revoca los tokens emitidos en esa sesión. El administrador puede revocar todos los tokens de un cliente o de un usuario.

**Beneficios por actor.** El usuario controla qué comparte y puede cortar el acceso cerrando sesión. El cliente obtiene tokens estándar que funcionan con librerías comunes. El `resource-server` valida de forma local y consulta la revocación solo cuando la necesita. El administrador contiene un incidente con una sola operación.

### UX/UI

El servidor de autorización no tiene pantallas propias, salvo la página de error (BR-020). El aviso de sesión cerrada (FR-104) lo muestra `identity-web` en `/signin/signed-out`, adonde este contexto redirige ([ADR-006](../../../adr/ADR-006-serve-identity-ui-apart-from-the-oidc-engine-on-one-origin.md)); la confirmación del cierre de sesión (FR-100) la muestra `authentication` (FR-054 de ese contexto). Las pantallas de inicio de sesión y de consentimiento son de `authentication` y `consent-and-grants`.

## 10. Requisitos funcionales

### 10.1 Validación del cliente y de la `redirect_uri`

| ID | Requisito | Justificación | Verificación |
| --- | --- | --- | --- |
| FR-001 | Cuando el endpoint de autorización reciba una solicitud por GET con parámetros en la query o por POST con un cuerpo `application/x-www-form-urlencoded`, el servidor de autorización deberá procesar los mismos parámetros de la misma forma. | OpenID Connect Core, sección 3.1.2.1. | prueba |
| FR-002 | Si una solicitud de autorización no incluye `client_id`, o `client-registry` responde que el cliente no existe, entonces el servidor de autorización deberá mostrar la página de error con código 400 y no deberá redirigir. | No hay una `redirect_uri` de confianza (RFC 6749, sección 4.1.2.1; BR-020). | prueba |
| FR-003 | Si una solicitud de autorización no incluye `redirect_uri`, entonces el servidor de autorización deberá mostrar la página de error con código 400 y no deberá redirigir. | `redirect_uri` es obligatoria en OpenID Connect (Core, sección 3.1.2.1). | prueba |
| FR-004 | Si la `redirect_uri` de una solicitud de autorización no coincide carácter por carácter con una de las registradas para el cliente, entonces el servidor de autorización deberá mostrar la página de error con código 400 y no deberá redirigir. | Coincidencia exacta (BR-016 de `client-registry`; RFC 9700, sección 4.1). | prueba |
| FR-005 | Si el cliente de una solicitud de autorización está suspendido o revocado, entonces el servidor de autorización deberá mostrar la página de error con código 400 y no deberá redirigir. | No se redirige a un cliente que ya no es de confianza (BR-012, BR-013, BR-020; respuesta a OQ-006). | prueba |
| FR-006 | Cuando el servidor de autorización muestre la página de error, deberá incluir un mensaje genérico y un identificador de correlación que también quede en el registro de operación, sin detalles internos. | BR-020. | prueba |

### 10.2 Validación de los demás parámetros

Todos los errores de esta sección se informan con "redirigir con error" (convenciones), porque el cliente y la `redirect_uri` ya son válidos.

| ID | Requisito | Justificación | Verificación |
| --- | --- | --- | --- |
| FR-007 | Si una solicitud de autorización no incluye `response_type`, o un parámetro aparece más de una vez, entonces el servidor de autorización deberá redirigir con el error `invalid_request`. | RFC 6749, secciones 3.1 y 4.1.2.1. | prueba |
| FR-008 | Si `response_type` es distinto de `code`, entonces el servidor de autorización deberá redirigir con el error `unsupported_response_type`. | BR-001. | prueba |
| FR-009 | Si el cliente no tiene `authorization_code` en sus `grant_types`, entonces el servidor de autorización deberá redirigir con el error `unauthorized_client`. | RFC 6749, sección 4.1.2.1. | prueba |
| FR-010 | Si `response_mode` está presente y es distinto de `query`, entonces el servidor de autorización deberá redirigir con el error `invalid_request`. | Solo se responde en la query (BR-001). | prueba |
| FR-011 | Si una solicitud de autorización no incluye `code_challenge`, entonces el servidor de autorización deberá redirigir con el error `invalid_request`. | PKCE obligatorio (BR-002; RFC 7636, sección 4.4.1). | prueba |
| FR-012 | Si `code_challenge_method` no está presente o es distinto de `S256`, entonces el servidor de autorización deberá redirigir con el error `invalid_request`. | Solo `S256`; sin método la RFC 7636 asume `plain`, que no se admite (BR-002). | prueba |
| FR-013 | Si `code_challenge` no tiene exactamente 43 caracteres del alfabeto base64url sin relleno, entonces el servidor de autorización deberá redirigir con el error `invalid_request`. | Longitud de un SHA-256 en base64url (RFC 7636, sección 4.2). | prueba |
| FR-014 | Si `max_age` está presente y no es un entero mayor o igual que 0, entonces el servidor de autorización deberá redirigir con el error `invalid_request`. | OpenID Connect Core, sección 3.1.2.1. | prueba |
| FR-015 | Si `prompt` contiene un valor distinto de `none`, `login`, `consent`, `select_account` y `create`, o contiene `none` junto con otro valor, entonces el servidor de autorización deberá redirigir con el error `invalid_request`. | OpenID Connect Core, sección 3.1.2.1; BR-030. | prueba |
| FR-016 | Si `claims` está presente y no es un objeto JSON válido según OpenID Connect Core, sección 5.5, entonces el servidor de autorización deberá redirigir con el error `invalid_request`. | Parámetro `claims` en el MVP. | prueba |

### 10.3 Scopes y recursos

| ID | Requisito | Justificación | Verificación |
| --- | --- | --- | --- |
| FR-017 | Cuando una solicitud de autorización incluya `scope`, el servidor de autorización deberá considerar solo los scopes pedidos que el cliente tiene registrados. | Recorte (BR-009). | prueba |
| FR-018 | Cuando una solicitud de autorización no incluya `scope`, el servidor de autorización deberá considerar todos los scopes registrados del cliente. | Valor por defecto (BR-009; RFC 6749, sección 3.3). | prueba |
| FR-019 | Si después del recorte no queda ningún scope, entonces el servidor de autorización deberá redirigir con el error `invalid_scope`. | BR-009. | prueba |
| FR-020 | Si un valor de `resource` no es una URI absoluta, contiene un fragmento o no está en el catálogo de resource-servers, entonces el servidor de autorización deberá responder con el error `invalid_target`, redirigiendo en el endpoint de autorización y con código 400 en el endpoint de token. | RFC 8707, sección 2; BR-011. | prueba |
| FR-021 | Cuando una solicitud de autorización o de `client_credentials` no incluya `resource`, el servidor de autorización deberá usar el resource-server predeterminado del catálogo. | BR-011. | prueba |
| FR-022 | Si una solicitud de token por `authorization_code` o `refresh_token` incluye un `resource` que no estaba en la autorización original, entonces el servidor de autorización deberá responder con código 400 y el error `invalid_target`. | Un token no puede ampliar sus recursos (RFC 8707, sección 2.2). | prueba |
| FR-023 | Cuando una solicitud de token por `authorization_code` o `refresh_token` incluya `resource`, el servidor de autorización deberá emitir el access token solo para esos resource-servers. | RFC 8707, sección 2.2. | prueba |

### 10.4 Request objects y parámetros de OpenID Connect

| ID | Requisito | Justificación | Verificación |
| --- | --- | --- | --- |
| FR-024 | Cuando una solicitud de autorización incluya `request` cifrado (JWE), el servidor de autorización deberá pedir a `key-management` que lo descifre y, si `key-management` rechaza el descifrado, redirigir con el error `invalid_request_object`. Si `key-management` no responde, aplica FR-121. | OpenID Connect Core, sección 6.3.1; FR-023 y FR-024 de `key-management`. | prueba |
| FR-025 | Si el request object está firmado y la firma no se verifica con las claves registradas del cliente (`jwks` o `jwks_uri`), entonces el servidor de autorización deberá redirigir con el error `invalid_request_object`. | OpenID Connect Core, sección 6.3.2. | prueba |
| FR-026 | Si el cliente registró `request_object_signing_alg` y el request object usa otro algoritmo, entonces el servidor de autorización deberá redirigir con el error `invalid_request_object`. | OpenID Connect Registration, sección 2. | prueba |
| FR-027 | Si `client_id` o `response_type` del request object difieren de los de la query, o el request object no tiene la estructura de un JWT, entonces el servidor de autorización deberá redirigir con el error `invalid_request_object`. | OpenID Connect Core, sección 6.3.3. | prueba |
| FR-028 | Cuando una solicitud de autorización incluya un request object válido, el servidor de autorización deberá usar los parámetros del request object en lugar de los de la query. | OpenID Connect Core, sección 6.3.3. | prueba |
| FR-029 | Si una solicitud de autorización incluye `request_uri`, entonces el servidor de autorización deberá redirigir con el error `request_uri_not_supported`. | Solo request objects por valor (BR-024; PROP-002). | prueba |
| FR-030 | Cuando una solicitud de autorización incluya `id_token_hint`, el servidor de autorización deberá verificar que es un ID token firmado por el Identity Provider, aunque esté expirado, y, si no lo es, redirigir con el error `invalid_request`. | OpenID Connect Core, sección 3.1.2.1. | prueba |
| FR-031 | Cuando una solicitud de autorización incluya `acr_values`, el servidor de autorización deberá descartar los valores distintos de `pwd` y `mfa` y tratar la solicitud como si no incluyera `acr_values` si no queda ninguno. | `acr_values` es voluntario (OpenID Connect Core, sección 3.1.2.1; BR-016). | prueba |

### 10.5 Inicio de sesión y consentimiento

| ID | Requisito | Justificación | Verificación |
| --- | --- | --- | --- |
| FR-032 | Cuando una solicitud de autorización sea válida, el servidor de autorización deberá guardarla como solicitud pendiente y redirigir el navegador a `authentication` con el identificador opaco de la solicitud pendiente; `authentication` lee de ella `prompt`, `max_age`, los `acr_values` resultantes de FR-031, `login_hint` y el `sub` de `id_token_hint`. | BR-022; BR-019 de `authentication`. | prueba |
| FR-033 | Mientras exista una sesión válida y la solicitud no incluya `prompt=login`, `prompt=select_account`, `prompt=create` ni un `max_age` superado, el servidor de autorización deberá continuar sin pedir al usuario que vuelva a autenticarse. | Inicio de sesión único. | prueba |
| FR-034 | Cuando la solicitud incluya `prompt=login`, o un `max_age` menor que los segundos transcurridos desde `auth_time`, el servidor de autorización deberá pedir a `authentication` que vuelva a autenticar al usuario. | OpenID Connect Core, sección 3.1.2.1. | prueba |
| FR-035 | Cuando la solicitud incluya `prompt=select_account`, el servidor de autorización deberá pedir a `authentication` que el usuario elija la cuenta. | OpenID Connect Core, sección 3.1.2.1. | prueba |
| FR-127 | Cuando la solicitud incluya `prompt=create`, el servidor de autorización deberá redirigir a `authentication` aunque exista una sesión válida, para que lleve al usuario al autorregistro. | BR-030; FR-094 de `authentication`. | prueba |
| FR-036 | Cuando el usuario quede autenticado, el servidor de autorización deberá consultar a `consent-and-grants` la decisión de consentimiento con el `sub`, el `client_id`, los scopes recortados, los claims pedidos con el parámetro `claims`, la indicación de si `prompt` incluye `consent` y el id de la solicitud pendiente. | BR-022; FR-001 y BR-014 de `consent-and-grants` (respuesta a OQ-014). | prueba |
| FR-037 | Mientras la solicitud incluya `prompt=none`, si no hay sesión válida o `max_age` se superó, entonces el servidor de autorización deberá redirigir con el error `login_required`. | OpenID Connect Core, sección 3.1.2.6. | prueba |
| FR-038 | Mientras la solicitud incluya `prompt=none`, si la decisión de `consent-and-grants` es `requerido`, entonces el servidor de autorización deberá redirigir con el error `consent_required`. | OpenID Connect Core, sección 3.1.2.6; FR-001 de `consent-and-grants` (respuesta a OQ-014). | prueba |
| FR-039 | Mientras la solicitud incluya `prompt=none`, si el usuario de la sesión es distinto del `sub` de `id_token_hint` o hace falta otra interacción (por ejemplo, subir a `mfa` o aceptar términos nuevos), entonces el servidor de autorización deberá redirigir con el error `login_required` o `interaction_required`, respectivamente. | OpenID Connect Core, secciones 3.1.2.1 y 3.1.2.6. | prueba |
| FR-040 | Si el usuario cancela el inicio de sesión o el resultado de consentimiento leído es `rechazado`, entonces el servidor de autorización deberá redirigir con el error `access_denied`. | RFC 6749, sección 4.1.2.1; FR-020 y FR-021 de `consent-and-grants` (respuesta a OQ-014). | prueba |
| FR-041 | Si `claims` pide `acr` como esencial con valores admitidos y `authentication` devuelve un ACR que no está entre ellos, entonces el servidor de autorización deberá redirigir con el error `access_denied`. | OpenID Connect Core, sección 5.5.1.1. | prueba |
| FR-042 | Cuando la decisión de `consent-and-grants` sea `concedido` o el resultado de consentimiento leído sea `aceptado`, el servidor de autorización deberá conceder solo los scopes que quedaron tras el recorte y que vienen en esa respuesta. | BR-009, BR-022; FR-001 y FR-021 de `consent-and-grants` (respuesta a OQ-014). | prueba |
| FR-125 | Mientras la solicitud incluya `prompt=none`, si `authentication` devuelve `account_selection_required`, entonces el servidor de autorización deberá redirigir con el error `account_selection_required`. | OpenID Connect Core, sección 3.1.2.6; FR-020 de `authentication`. | prueba |
| FR-131 | Mientras la solicitud no incluya `prompt=none`, cuando la decisión de `consent-and-grants` sea `requerido`, el servidor de autorización deberá redirigir el navegador a la pantalla de consentimiento con el id opaco de la solicitud pendiente. | BR-022; BR-014 de `consent-and-grants` (Usuario, 2026-12-06 (SPEC de consent-and-grants v0.2.0)). | prueba |
| FR-132 | Cuando el navegador vuelva de `consent-and-grants` con el id de la solicitud pendiente, el servidor de autorización deberá leer el resultado de consentimiento por ese id y continuar según FR-042 si es `aceptado` o según FR-040 si es `rechazado`. | BR-014, BR-015 y FR-021 de `consent-and-grants` (Usuario, 2026-12-06 (SPEC de consent-and-grants v0.2.0)). | prueba |
| FR-133 | Si el resultado de consentimiento leído es `no_encontrado`, entonces el servidor de autorización deberá mostrar la página de error y no deberá emitir el código. | Mismo comportamiento que FR-119 (BR-026); FR-053 de `consent-and-grants` (Usuario, 2026-12-06 (SPEC de consent-and-grants v0.2.0)). | prueba |
| FR-134 | Si el resultado de consentimiento leído es `sin_decisión`, entonces el servidor de autorización deberá mostrar la página de error y no deberá emitir el código, igual que en FR-119 y FR-133. | Respuesta a OQ-017 (Usuario, 2026-12-06); FR-042 (sin consentimiento no se concede nada); FR-021 de `consent-and-grants`. | prueba |
| FR-135 | Si la decisión de `consent-and-grants` es `cliente_no_activo`, entonces el servidor de autorización deberá mostrar la página de error con código 400 y no deberá redirigir, igual que en FR-005. | BR-012, BR-013; FR-007 y BR-008 de `consent-and-grants` (Usuario, 2026-12-06 (SPEC de consent-and-grants v0.2.0)). | prueba |

### 10.6 Emisión del código de autorización

| ID | Requisito | Justificación | Verificación |
| --- | --- | --- | --- |
| FR-043 | Cuando el usuario quede autenticado y consienta, el servidor de autorización deberá emitir un código de autorización y redirigir a la `redirect_uri` con `code` y, si la solicitud lo traía, `state`. | RFC 6749, sección 4.1.2. | prueba |
| FR-044 | Cuando el servidor de autorización emita un código, deberá asociarle el cliente, la `redirect_uri`, el `code_challenge`, los scopes concedidos, los resource-servers, `nonce`, los claims pedidos, el `sub`, `auth_time`, el ACR obtenido, el `amr` y la sesión (`sid`). | Datos necesarios para el canje y los tokens (sección 12). | inspección |
| FR-045 | Cuando un código cumpla 60 segundos desde su emisión, el servidor de autorización deberá tratarlo como expirado. | BR-003. | prueba |

### 10.7 Endpoint de token: autenticación del cliente

| ID | Requisito | Justificación | Verificación |
| --- | --- | --- | --- |
| FR-046 | Si una solicitud al endpoint de token no usa POST con un cuerpo `application/x-www-form-urlencoded`, o un parámetro aparece más de una vez, entonces el servidor de autorización deberá responder con código 400 y el error `invalid_request`. | RFC 6749, secciones 3.2 y 3.1. | prueba |
| FR-047 | Cuando el servidor de autorización responda en el endpoint de token, deberá incluir las cabeceras `Cache-Control: no-store` y `Pragma: no-cache` y un cuerpo JSON. | RFC 6749, secciones 5.1 y 5.2. | prueba |
| FR-048 | Cuando el endpoint de token reciba una solicitud, el servidor de autorización deberá autenticar al cliente solo con el `token_endpoint_auth_method` que tiene registrado. | RFC 6749, sección 2.3; BR-015 de `client-registry`. | prueba |
| FR-049 | Cuando el método registrado sea `client_secret_basic` o `client_secret_post`, el servidor de autorización deberá pedir a `client-registry` que verifique el `client_secret` recibido. | FR-086 de `client-registry`. | prueba |
| FR-050 | Cuando el método registrado sea `private_key_jwt`, el servidor de autorización deberá aceptar el `client_assertion` solo si su `iss` y su `sub` son el `client_id`, su `aud` contiene el endpoint de token o el issuer, `exp` es futuro, su `jti` no se usó antes y la firma se verifica con las claves registradas del cliente y el algoritmo de `token_endpoint_auth_signing_alg`. | RFC 7523, sección 3; OpenID Connect Core, sección 9. | prueba |
| FR-051 | Cuando el método registrado sea `none`, el servidor de autorización deberá exigir `client_id` en el cuerpo y ninguna credencial de cliente. | Cliente público (RFC 6749, sección 2.1). | prueba |
| FR-052 | Si la autenticación del cliente falla, el cliente no existe, está suspendido o revocado, usa un método distinto del registrado o presenta más de un método, entonces el servidor de autorización deberá responder con el error `invalid_client`, con código 401 y la cabecera `WWW-Authenticate` cuando el cliente usó la cabecera `Authorization`, y con código 400 en otro caso. | RFC 6749, sección 5.2; BR-012, BR-013. | prueba |
| FR-053 | Si `grant_type` no es `authorization_code`, `refresh_token` ni `client_credentials`, entonces el servidor de autorización deberá responder con código 400 y el error `unsupported_grant_type`. | BR-001. | prueba |
| FR-054 | Si el cliente no tiene registrado el `grant_type` que pide, entonces el servidor de autorización deberá responder con código 400 y el error `unauthorized_client`. | RFC 6749, sección 5.2. | prueba |

### 10.8 Canje del código de autorización

| ID | Requisito | Justificación | Verificación |
| --- | --- | --- | --- |
| FR-055 | Si el `code` no existe, expiró o se emitió para otro cliente, entonces el servidor de autorización deberá responder con código 400 y el error `invalid_grant`. | RFC 6749, sección 5.2. | prueba |
| FR-056 | Si la `redirect_uri` del canje no es idéntica a la de la solicitud de autorización, entonces el servidor de autorización deberá responder con código 400 y el error `invalid_grant`. | RFC 6749, sección 4.1.3. | prueba |
| FR-057 | Si el canje no incluye `code_verifier`, o este no tiene entre 43 y 128 caracteres del conjunto `[A-Z] [a-z] [0-9] - . _ ~`, entonces el servidor de autorización deberá responder con código 400 y el error `invalid_request`. | RFC 7636, sección 4.1. | prueba |
| FR-058 | Si BASE64URL(SHA-256(`code_verifier`)) no es igual al `code_challenge` del código, entonces el servidor de autorización deberá responder con código 400 y el error `invalid_grant`. | RFC 7636, sección 4.6. | prueba |
| FR-059 | Si un código ya canjeado se presenta de nuevo, entonces el servidor de autorización deberá responder con código 400 y el error `invalid_grant` y revocar los access tokens, el ID token y la familia de refresh tokens emitidos con ese código. | BR-003 (RFC 6749, sección 4.1.2). | prueba |
| FR-060 | Cuando el canje sea válido, el servidor de autorización deberá marcar el código como canjeado y responder con código 200, `access_token`, `token_type` igual a `Bearer`, `expires_in` igual a 900 y `scope` con los scopes concedidos. | RFC 6749, sección 5.1; BR-004. | prueba |
| FR-061 | Cuando el canje sea válido y los scopes concedidos incluyan `openid`, el servidor de autorización deberá incluir `id_token` en la respuesta. | OpenID Connect Core, sección 3.1.3.3. | prueba |
| FR-062 | Cuando el canje sea válido y se cumplan las condiciones de BR-007, el servidor de autorización deberá crear una familia de refresh tokens e incluir su primer `refresh_token` en la respuesta. | BR-006, BR-007. | prueba |

### 10.9 Refresh tokens

| ID | Requisito | Justificación | Verificación |
| --- | --- | --- | --- |
| FR-063 | Cuando un cliente presente un refresh token vigente de su familia, el servidor de autorización deberá emitir un access token nuevo y un refresh token nuevo de la misma familia, e invalidar el refresh token presentado. | Rotación (BR-006). | prueba |
| FR-064 | Si se presenta un refresh token ya rotado, entonces el servidor de autorización deberá responder con código 400 y el error `invalid_grant` y revocar la familia completa y los access tokens emitidos con ella. | Detección de reuso (BR-006; RFC 9700, sección 4.14.2). | prueba |
| FR-065 | Si el refresh token no existe, está revocado, se emitió para otro cliente o su familia cumplió 30 días desde su creación, entonces el servidor de autorización deberá responder con código 400 y el error `invalid_grant`. | BR-006. | prueba |
| FR-066 | Cuando una solicitud de refresh incluya `scope`, el servidor de autorización deberá conceder solo esos scopes, y si alguno no estaba concedido en la familia, deberá responder con código 400 y el error `invalid_scope`. | RFC 6749, sección 6. | prueba |
| FR-067 | Cuando una solicitud de refresh no incluya `scope`, el servidor de autorización deberá conceder los scopes de la familia. | RFC 6749, sección 6. | prueba |
| FR-068 | Cuando el servidor de autorización emita un refresh token nuevo, deberá mantener la fecha de expiración de la familia, sin extenderla. | La vida máxima se cuenta desde la creación de la familia (BR-006). | prueba |
| FR-069 | Cuando un refresh sea válido y los scopes incluyan `openid`, el servidor de autorización deberá incluir un ID token nuevo con el mismo `sub`, el mismo `auth_time`, el mismo `acr` y el mismo `amr` que el original, y sin `nonce`. | OpenID Connect Core, sección 12.2 (respuesta a OQ-007); BR-029. | prueba |

### 10.10 `client_credentials`

| ID | Requisito | Justificación | Verificación |
| --- | --- | --- | --- |
| FR-070 | Si un cliente con `token_endpoint_auth_method` igual a `none` pide `client_credentials`, entonces el servidor de autorización deberá responder con código 400 y el error `unauthorized_client`. | Solo clientes confidenciales (RFC 6749, sección 4.4). | prueba |
| FR-071 | Cuando una solicitud de `client_credentials` sea válida, el servidor de autorización deberá emitir un access token cuyo `sub` es el `client_id`, sin refresh token ni ID token. | RFC 6749, sección 4.4.3; RFC 9068, sección 2.2; BR-007. | prueba |
| FR-072 | Cuando una solicitud de `client_credentials` pida scopes, el servidor de autorización deberá conceder los scopes que defina OQ-002. **(bloqueado por OQ-002)** | Los scopes de máquina a máquina no están definidos. | prueba |

### 10.11 Contenido de los tokens

| ID | Requisito | Justificación | Verificación |
| --- | --- | --- | --- |
| FR-073 | Cuando el servidor de autorización emita un access token, deberá pedir a `key-management` que lo firme como JWT con RS256 y la cabecera `typ` igual a `at+jwt`. | RFC 9068, sección 2.1; BR-025 (respuesta a OQ-003). | prueba |
| FR-074 | Cuando el servidor de autorización emita un access token, deberá incluir los claims `iss`, `sub`, `aud`, `client_id`, `iat`, `exp` (15 minutos después de `iat`), `jti` y `scope` y, si hay usuario, `auth_time` y `acr`. | RFC 9068, sección 2.2; BR-004. | prueba |
| FR-075 | Cuando el servidor de autorización emita un access token, deberá poner en `aud` los resource-servers resueltos y, si se concedió `openid`, también el issuer. | BR-011. | prueba |
| FR-076 | Cuando el servidor de autorización emita un ID token, deberá incluir `iss`, `sub`, `aud` (el `client_id`), `iat`, `exp` (15 minutos después de `iat`), `auth_time`, `acr`, `amr` y, si la solicitud lo traía, `nonce`. | OpenID Connect Core, sección 2; BR-005, BR-029. | prueba |
| FR-077 | Cuando el servidor de autorización emita un ID token, deberá pedir a `key-management` que lo firme con el `id_token_signed_response_alg` del cliente. | FR-021 de `key-management`. | prueba |
| FR-078 | Donde el cliente registró `id_token_encrypted_response_alg`, el servidor de autorización deberá cifrar el ID token firmado con la clave de cifrado del cliente y los `alg` y `enc` registrados. | OpenID Connect Core, sección 10.2; el cifrado con claves del cliente es de este contexto (no objetivo de `key-management`). | prueba |
| FR-079 | Cuando el parámetro `claims` pida claims para el ID token, el servidor de autorización deberá incluir los que el usuario consintió y su cuenta tiene. | OpenID Connect Core, sección 5.5. | prueba |
| FR-080 | El servidor de autorización deberá usar como `sub` el identificador estable de la cuenta que entrega `identity-and-accounts` (UUID versión 4), el mismo para todos los clientes. | Subject type `public` (PROP-003 de `client-registry`). | inspección |

### 10.12 Userinfo

| ID | Requisito | Justificación | Verificación |
| --- | --- | --- | --- |
| FR-081 | Cuando userinfo reciba por GET o POST un access token en la cabecera `Authorization: Bearer` o en el cuerpo del POST, el servidor de autorización deberá validarlo: firma, `exp`, que no esté revocado, que `aud` incluya el issuer y que `scope` incluya `openid`. | RFC 6750, secciones 2.1 y 2.2; BR-011. | prueba |
| FR-082 | Si la solicitud a userinfo no incluye access token, entonces el servidor de autorización deberá responder con código 401 y la cabecera `WWW-Authenticate: Bearer` sin código de error. | RFC 6750, sección 3.1. | prueba |
| FR-083 | Si el access token es inválido, expiró, está revocado o su `aud` no incluye el issuer, entonces el servidor de autorización deberá responder con código 401 y el error `invalid_token` en `WWW-Authenticate`. | RFC 6750, sección 3.1. | prueba |
| FR-084 | Si el access token no incluye el scope `openid`, entonces el servidor de autorización deberá responder con código 403 y el error `insufficient_scope`. | RFC 6750, sección 3.1. | prueba |
| FR-085 | Cuando el access token sea válido, el servidor de autorización deberá devolver `sub` y los claims estándar de los scopes concedidos (`profile`, `email`) y de la parte `userinfo` del parámetro `claims`, que la cuenta tenga, omitiendo los que no tenga. El teléfono no se entrega. | OpenID Connect Core, secciones 5.3 y 5.4; FR-046 y FR-047 de `identity-and-accounts`. | prueba |
| FR-086 | Donde el cliente registró `userinfo_signed_response_alg`, el servidor de autorización deberá devolver userinfo como JWT firmado con ese algoritmo, con `iss` y `aud`, y tipo de contenido `application/jwt`; en otro caso, como JSON. | OpenID Connect Core, sección 5.3.2. | prueba |
| FR-087 | Donde el cliente registró `userinfo_encrypted_response_alg`, el servidor de autorización deberá cifrar la respuesta de userinfo con la clave de cifrado del cliente y los `alg` y `enc` registrados. | OpenID Connect Core, sección 5.3.2. | prueba |

### 10.13 Revocación (RFC 7009)

| ID | Requisito | Justificación | Verificación |
| --- | --- | --- | --- |
| FR-088 | Cuando el endpoint de revocación reciba una solicitud, el servidor de autorización deberá autenticar al cliente como en el endpoint de token (FR-048 a FR-052). | RFC 7009, sección 2.1. | prueba |
| FR-089 | Cuando un cliente revoque un refresh token suyo, el servidor de autorización deberá revocar la familia completa y los access tokens emitidos con ella, y responder con código 200. | BR-021. | prueba |
| FR-090 | Cuando un cliente revoque un access token suyo, el servidor de autorización deberá revocar ese access token y responder con código 200. | RFC 7009, sección 2.1. | prueba |
| FR-091 | Si el token a revocar no existe, ya expiró o ya está revocado, entonces el servidor de autorización deberá responder con código 200 sin cambiar nada. | RFC 7009, sección 2.2. | prueba |
| FR-092 | Si el token a revocar se emitió para otro cliente, entonces el servidor de autorización no deberá revocarlo y deberá responder con código 400 y el error `invalid_request`. | RFC 7009, sección 2.1 (respuesta a OQ-010). | prueba |
| FR-093 | Cuando la solicitud incluya `token_type_hint`, el servidor de autorización deberá buscar primero ese tipo de token y, si no lo encuentra, buscar en el otro. | RFC 7009, sección 2.1. | prueba |

### 10.14 Introspección (RFC 7662)

| ID | Requisito | Justificación | Verificación |
| --- | --- | --- | --- |
| FR-094 | Cuando el endpoint de introspección reciba una solicitud, el servidor de autorización deberá autenticar al llamante como cliente registrado, de la misma forma que en el endpoint de token. | Respuesta de la ronda 5 (2026-11-24); RFC 7662, sección 2.1. | prueba |
| FR-095 | Si el cliente autenticado no es un resource-server del catálogo ni un contexto interno del Identity Provider, entonces el servidor de autorización deberá responder con código 403 y el error `unauthorized_client`. | BR-017 (respuesta a OQ-011; modificada, Usuario, 2026-12-06). | prueba |
| FR-096 | Cuando un resource-server consulte un access token activo cuyo `aud` lo incluye, el servidor de autorización deberá responder `active: true` con `scope`, `client_id`, `sub`, `aud`, `iss`, `exp`, `iat`, `jti` y `token_type`. | RFC 7662, sección 2.2. | prueba |
| FR-097 | Si el token consultado no existe, expiró, está revocado, es un refresh token, su `aud` no incluye al resource-server que consulta (esta comprobación no aplica a los contextos internos del Identity Provider, FR-137), su cliente está suspendido o revocado, o su cuenta está desactivada o borrada, entonces el servidor de autorización deberá responder con código 200 y solo `{"active": false}`. | RFC 7662, secciones 2.2 y 4; BR-012, BR-013, BR-014, BR-017 (modificada, Usuario, 2026-12-06). El caso de suspensión depende del mecanismo de OQ-004; el de cuenta, de FR-107. | prueba |
| FR-137 | Cuando un contexto interno del Identity Provider (por ejemplo `consent-and-grants` o `audit-and-security`) consulte un access token activo, el servidor de autorización deberá responder `active: true` con los campos de FR-096, sin comprobar que el `aud` del token lo incluya. | BR-017 (modificada, Usuario, 2026-12-06); FR-026 de `consent-and-grants`; FR-037 de `audit-and-security` (Usuario, 2026-12-07 (SPEC de audit-and-security v0.2.0)). | prueba |

### 10.15 Cierre de sesión (RP-Initiated Logout)

| ID | Requisito | Justificación | Verificación |
| --- | --- | --- | --- |
| FR-098 | Cuando el endpoint de cierre de sesión reciba una solicitud por GET o POST, el servidor de autorización deberá aceptar `id_token_hint`, `client_id`, `post_logout_redirect_uri`, `state` y `logout_hint`. | OpenID Connect RP-Initiated Logout 1.0, sección 2. | prueba |
| FR-099 | Si `id_token_hint` no es un ID token firmado por el Identity Provider, o su `aud` no coincide con el `client_id` recibido, entonces el servidor de autorización deberá mostrar la página de error sin cerrar la sesión. | RP-Initiated Logout 1.0, sección 2. | prueba |
| FR-100 | Si la solicitud de cierre de sesión no incluye `id_token_hint`, entonces el servidor de autorización deberá pedir a `authentication` que el usuario confirme el cierre antes de hacerlo (FR-054 de `authentication`). | Evita cierres de sesión forzados por terceros (RP-Initiated Logout 1.0, sección 2). | prueba |
| FR-101 | Cuando el cierre de sesión proceda, el servidor de autorización deberá pedir a `authentication` que cierre la sesión indicada, pasándole el `sub` de `id_token_hint` y `logout_hint` si vienen. | BR-022; FR-054 a FR-056 de `authentication`. | prueba |
| FR-102 | Cuando el cierre de sesión proceda, el servidor de autorización deberá revocar todas las familias de refresh tokens (incluidas las de `offline_access`) y todos los access tokens emitidos en esa sesión. | BR-015. | prueba |
| FR-103 | Cuando el cierre de sesión proceda y `post_logout_redirect_uri` coincida exactamente con una registrada del cliente identificado por `id_token_hint` o `client_id`, el servidor de autorización deberá redirigir a ella con `state` si venía. | RP-Initiated Logout 1.0, sección 3. | prueba |
| FR-104 | Si `post_logout_redirect_uri` no está registrada para el cliente, o no se puede identificar al cliente, entonces el servidor de autorización no deberá redirigir al cliente y deberá llevar el navegador a la pantalla de sesión cerrada de `identity-web` (`/signin/signed-out`). | RP-Initiated Logout 1.0, sección 3. | prueba |
| FR-126 | Cuando `authentication` avise el cierre de una sesión con su `sid` y causa (cierre de sesión, baja de cuenta, recuperación de contraseña, cambio de contraseña o expiración), el servidor de autorización deberá revocar todas las familias de refresh tokens (incluidas las de `offline_access`) y todos los access tokens emitidos en esa sesión. | BR-015; FR-052, FR-053 y BR-026 de `authentication`. | prueba |

### 10.16 Estado del cliente y de la cuenta

| ID | Requisito | Justificación | Verificación |
| --- | --- | --- | --- |
| FR-105 | Cuando el servidor de autorización atienda una solicitud de autorización, de token, de revocación, de userinfo o de introspección, deberá consultar a `client-registry` en ese momento el estado del cliente implicado. | BR-019 de `client-registry`. | prueba |
| FR-106 | Cuando un cliente quede suspendido, el servidor de autorización deberá revocar de forma permanente todos los tokens emitidos al cliente hasta ese momento, de modo que sigan revocados aunque el cliente se reactive. **(bloqueado por OQ-004 en la parte de clientes)** | BR-012. | prueba |
| FR-107 | Cuando `identity-and-accounts` avise que una cuenta quedó desactivada, en borrado o borrada, el servidor de autorización deberá revocar todos los tokens emitidos para ese usuario y confirmar el aviso, aunque ya lo hubiera recibido. | BR-014; FR-049 y FR-050 de `identity-and-accounts`. | prueba |
| FR-128 | Cuando el servidor de autorización vaya a emitir un código o un token para un usuario, deberá consultar a `identity-and-accounts` el estado de su cuenta en ese momento. | BR-014; FR-046 de `identity-and-accounts`. | prueba |
| FR-129 | Si la cuenta consultada no está activa, entonces el servidor de autorización no deberá emitir nada y deberá responder `invalid_grant` en el endpoint de token o redirigir con el error `access_denied` en la autorización. | BR-014; RFC 6749, secciones 4.1.2.1 y 5.2. | prueba |
| FR-136 | Cuando `consent-and-grants` avise la revocación de una concesión con `sub`, `client_id` y causa, el servidor de autorización deberá revocar todos los access tokens y familias de refresh tokens de ese par (`sub`, `client_id`) y confirmar el aviso; si el aviso ya se aplicó, deberá confirmarlo sin volver a aplicarlo. | BR-006, FR-035, FR-036 y FR-043 de `consent-and-grants` (Usuario, 2026-12-06 (SPEC de consent-and-grants v0.2.0)); mismo criterio que FR-107. | prueba |

### 10.17 Descubrimiento

| ID | Requisito | Justificación | Verificación |
| --- | --- | --- | --- |
| FR-108 | El servidor de autorización deberá entregar a `key-management` para el documento de descubrimiento: `issuer`, `authorization_endpoint`, `token_endpoint`, `userinfo_endpoint`, `revocation_endpoint`, `introspection_endpoint`, `end_session_endpoint`, `scopes_supported`, `response_types_supported` (`code`), `response_modes_supported` (`query`), `grant_types_supported`, `code_challenge_methods_supported` (`S256`), `token_endpoint_auth_methods_supported`, `revocation_endpoint_auth_methods_supported`, `introspection_endpoint_auth_methods_supported`, `subject_types_supported` (`public`), `claims_supported`, `claims_parameter_supported` (`true`), `request_parameter_supported` (`true`), `request_uri_parameter_supported` (`false`), `acr_values_supported` (`pwd`, `mfa`) y `prompt_values_supported` (`none`, `login`, `consent`, `select_account`, `create`). | FR-029 de `key-management`; OpenID Connect Discovery 1.0, sección 3; RFC 8414. | prueba |

### 10.18 Límite de intentos en el endpoint de token

| ID | Requisito | Justificación | Verificación |
| --- | --- | --- | --- |
| FR-109 | Cuando un par (`client_id`, dirección IP) acumule 10 respuestas `invalid_client` o `invalid_grant` del endpoint de token en los últimos 5 minutos, el servidor de autorización deberá responder a las solicitudes siguientes de ese par, durante 300 segundos, con código 429 y la cabecera `Retry-After: 300`, sin procesarlas. | Frena la fuerza bruta de secretos y códigos (BR-018). | prueba |

### 10.19 API de administración

| ID | Requisito | Justificación | Verificación |
| --- | --- | --- | --- |
| FR-110 | Cuando el administrador pida revocar los tokens de un `client_id`, el servidor de autorización deberá revocar todos los access tokens y familias de refresh tokens de ese cliente y devolver cuántos revocó. | Contención de incidentes (ronda 2, 2026-11-24). | prueba |
| FR-111 | Cuando el administrador pida revocar los tokens de un usuario (`sub`), el servidor de autorización deberá revocar todos sus access tokens y familias de refresh tokens, de todos los clientes, y devolver cuántos revocó, aunque sean 0. | Ronda 2, 2026-11-24. | prueba |
| FR-112 | Cuando el administrador consulte los tokens activos de un `client_id` o de un `sub`, el servidor de autorización deberá devolver, por cada token o familia, su identificador, tipo, `client_id`, `sub`, scopes, `aud`, instante de emisión e instante de expiración, nunca el valor del token ni su hash. | Ronda 2, 2026-11-24; NFR-004. | prueba |
| FR-113 | Si el administrador pide revocar o consultar los tokens de un `client_id` que `client-registry` no conoce, entonces el servidor de autorización deberá responder con código 404 y el error `not_found`. | BR-019; FR-095 de `client-registry`. | prueba |
| FR-114 | Si una solicitud a la API de administración no está autenticada, entonces el servidor de autorización deberá responder con código 401 y el error `unauthenticated`; si la hace alguien autenticado que no es administrador, con código 403 y el error `forbidden`; y si está mal formada, con código 400 y el error `invalid_request`. En todos los casos, sin ejecutar la operación. El administrador sin `mfa` se rige por FR-130. | BR-019. | prueba |
| FR-130 | Si el access token es válido y su cuenta es administradora activa, pero su `acr` no es `mfa`, entonces el servidor de autorización deberá responder con código 401 y el error `insufficient_user_authentication`, también en `WWW-Authenticate` con `acr_values="mfa"`, sin ejecutar la operación. | BR-019; RFC 9470, sección 3; FR-095 de `identity-and-accounts`. | prueba |

### 10.20 Auditoría

| ID | Requisito | Justificación | Verificación |
| --- | --- | --- | --- |
| FR-115 | Cuando el servidor de autorización emita un access token, un ID token o un refresh token, deberá guardar un evento de auditoría con el tipo de token, `client_id`, `sub`, `jti` o identificador de familia, scopes, `aud` e instante, sin el valor del token. | Ronda 7, 2026-11-24. | prueba |
| FR-116 | Cuando el servidor de autorización revoque tokens, deberá guardar un evento de auditoría con los tokens o familias afectados, el instante y la causa: cliente (RFC 7009), administrador, suspensión del cliente, baja de la cuenta, cierre de sesión, recuperación de contraseña, cambio de contraseña, expiración de la sesión, revocación de concesión, reuso de código o reuso de refresh token. | Ronda 7, 2026-11-24; FR-126; FR-136. | prueba |
| FR-117 | Cuando el servidor de autorización rechace una solicitud por reuso de código, reuso de refresh token, fallo de PKCE, fallo de autenticación del cliente o límite de intentos, deberá guardar un evento de auditoría con el motivo, el `client_id` recibido, la dirección IP y el instante. | Ronda 7, 2026-11-24. | prueba |
| FR-118 | Cuando el administrador consulte los tokens activos o revoque tokens, el servidor de autorización deberá guardar un evento de auditoría con el administrador, la operación, el filtro (`client_id` o `sub`) y el instante. | Ronda 7, 2026-11-24. | prueba |

### 10.21 Requisitos añadidos al responder las preguntas abiertas

| ID | Requisito | Justificación | Verificación |
| --- | --- | --- | --- |
| FR-119 | Si el usuario vuelve de `authentication` o de `consent-and-grants` cuando la solicitud pendiente cumplió 10 minutos o ya no existe, entonces el servidor de autorización deberá mostrar la página de error y no deberá emitir el código. | BR-026 (respuesta a OQ-009). | prueba |
| FR-120 | Si `client-registry`, `key-management` o `identity-and-accounts` no responden al atender el endpoint de token, la revocación, la introspección o userinfo, entonces el servidor de autorización deberá responder con código 503 y el error `temporarily_unavailable`, sin emitir, revocar ni validar tokens. | BR-027 (respuesta a OQ-012). | prueba |
| FR-121 | Si una dependencia interna no responde al atender una solicitud de autorización, entonces el servidor de autorización deberá redirigir con el error `temporarily_unavailable` cuando ya validó el cliente y la `redirect_uri`, y mostrar la página de error en otro caso. | BR-027 (respuesta a OQ-012). | prueba |
| FR-122 | Si el parámetro `request` supera 64 KB, entonces el servidor de autorización deberá redirigir con el error `invalid_request_object`. | BR-028 (respuesta a OQ-008). | prueba |
| FR-123 | Si `state` o `nonce` superan 512 caracteres, entonces el servidor de autorización deberá redirigir con el error `invalid_request`. | BR-028 (respuesta a OQ-008). | prueba |
| FR-124 | Cuando el administrador consulte los tokens activos, el servidor de autorización deberá devolver los resultados en páginas de 100 elementos como máximo. | BR-028 (respuesta a OQ-008). | prueba |

### 10.22 Integración con `audit-and-security`

| ID | Requisito | Justificación | Verificación |
| --- | --- | --- | --- |
| FR-138 | Cuando el servidor de autorización guarde un evento de auditoría de revocación (FR-116), con cualquiera de sus causas, o de rechazo (FR-117), deberá publicarlo en el `EventBus` con Transactional Outbox, en la misma transacción que la auditoría local y con un identificador del evento de origen único. | BR-031; BR-001, BR-002 y FR-001 de `audit-and-security` (Usuario, 2026-12-07 (SPEC de audit-and-security v0.2.0)); [ADR-004](../../../adr/ADR-004-use-transactional-outbox-with-in-process-relay-for-guaranteed-integration.md) (Aceptado). | prueba |
| FR-139 | Cuando el servidor de autorización guarde un evento de auditoría de revocación, deberá incluir en él los `client_id` de los tokens o familias afectados, cada uno con su `sub`. | BR-031; FR-052 de `audit-and-security` (Usuario, 2026-12-07 (SPEC de audit-and-security v0.2.0)). | prueba |
| FR-140 | Cuando el servidor de autorización revoque tokens por un aviso de `identity-and-accounts` (FR-107), deberá indicar en el evento de revocación con causa «baja de la cuenta» el estado que alcanzó la cuenta: `desactivada`, `en borrado` o `borrada`. El evento con esa misma causa originado por un aviso de cierre de sesión de `authentication` (FR-126) no deberá llevar estado. | BR-031; FR-054, FR-055, FR-080 y BR-023 de `audit-and-security` (Usuario, 2026-12-07 (SPEC de audit-and-security v0.2.0)); Usuario, 2026-12-08 (respuesta a OQ-018): solo el evento con estado origina señales RISC `account-*`. | prueba |
| FR-141 | Cuando `audit-and-security` consulte los `client_id` con tokens activos de un `sub`, el servidor de autorización deberá devolver en ese momento cada `client_id` distinto que tenga al menos un access token o una familia de refresh tokens activos para ese `sub`. | BR-034; consulta de pertenencia de BR-015 de `audit-and-security` (Usuario, 2026-12-07 (SPEC de audit-and-security v0.2.0)); tokens activos como en FR-112, incluidas las familias de refresh tokens (Usuario, 2026-12-08). | prueba |
| FR-142 | Mientras `audit-and-security` responda que una IP está bloqueada, el servidor de autorización deberá responder a las peticiones de esa IP al endpoint de token con código 429 y la cabecera `Retry-After` igual a los segundos que faltan para que expire el bloqueo, sin procesar la petición. | BR-032; FR-025 y FR-028 de `audit-and-security` (Usuario, 2026-12-07 (SPEC de audit-and-security v0.2.0)). | prueba |
| FR-143 | Si la consulta «¿IP bloqueada?» a `audit-and-security` no responde en 2 segundos o devuelve un error, entonces el servidor de autorización deberá atender la petición como si la IP no estuviera bloqueada y registrar el fallo de la consulta en su log. | BR-032; FR-029 de `audit-and-security` (falla abierta). | prueba |
| FR-144 | El servidor de autorización deberá incluir en todas sus respuestas HTTP, incluidas sus páginas, las cabeceras de seguridad comunes de FR-030 a FR-035 de `audit-and-security`. | BR-033; BR-010 de `audit-and-security` (Usuario, 2026-12-07 (SPEC de audit-and-security v0.2.0)); FR-047 ya exige `Cache-Control: no-store` en el endpoint de token. | prueba |
| FR-145 | Si un cliente cuyo origen del registro es abierto (registrado sin initial access token, según `client-registry`) pide `client_credentials` con un scope distinto de `ssf.manage`, entonces el servidor de autorización deberá responder con código 400 y el error `invalid_scope`, sin emitir el token. | BR-003 de `client-registry` y BR-020 de `audit-and-security`; FR-101 y FR-107 de `client-registry`; RFC 6749, sección 5.2; Usuario, 2026-12-08 (respuesta a OQ-035 de `client-registry`). | prueba |

## 11. Reglas de negocio y flujos

### Reglas de negocio

| ID | Regla | Aplica a | Fuente |
| --- | --- | --- | --- |
| BR-001 | Solo se admite `response_type=code`, respondido en la query. Los grant types son `authorization_code`, `refresh_token` y `client_credentials` (BR-012 de `client-registry`). | FR-008, FR-010, FR-053 | `client-registry`, 2026-11-23 |
| BR-002 | PKCE es obligatorio para todo cliente que use `authorization_code`, público o confidencial, y solo con `S256`. | FR-011 a FR-013, FR-057, FR-058 | Usuario, 2026-11-24 |
| BR-003 | Un código de autorización es de un solo uso y vive 60 segundos. Si se canjea por segunda vez, se rechaza y se revocan los tokens emitidos con él. | FR-045, FR-059 | Usuario, 2026-11-24 |
| BR-004 | El access token es un JWT (RFC 9068) que vive 15 minutos. | FR-060, FR-073, FR-074 | Usuario, 2026-11-24 |
| BR-005 | El ID token vive 15 minutos, igual que el access token. | FR-076 | Usuario, 2026-11-24 |
| BR-006 | El refresh token es opaco y se guarda solo como hash. Rota en cada uso; si se presenta uno ya rotado, se revocan la familia completa y sus access tokens. Una familia vive como máximo 30 días desde su creación, sin extenderse al rotar. | FR-062 a FR-068 | Usuario, 2026-11-24 |
| BR-007 | Solo se emite un refresh token si el cliente tiene registrado el grant `refresh_token` y el usuario consintió el scope `offline_access`. Nunca se emite con `client_credentials`. | FR-062, FR-071 | Usuario, 2026-11-24 |
| BR-008 | La vida máxima de un token firmado por el Identity Provider es 15 minutos (access token e ID token; el refresh token no se firma). Responde la OQ-001 de `key-management`. | FR-074, FR-076 | Usuario, 2026-11-24 |
| BR-009 | Los scopes pedidos que el cliente no tiene registrados se recortan. Sin `scope` se usan todos los registrados del cliente. Si el recorte deja la lista vacía, se responde `invalid_scope`. | FR-017 a FR-019, FR-042 | Usuario, 2026-11-24 |
| BR-010 | `offline_access` es un scope base, permitido para los niveles de confianza propio y tercero. Requiere añadirlo a la BR-021 de `client-registry`. | FR-062 | Usuario, 2026-11-24 |
| BR-011 | El catálogo de resource-servers se define en la configuración (URI, `client_id` y cuál es el predeterminado); cambiarlo requiere un despliegue. Sin `resource` se usa el predeterminado. El `aud` del access token son los resource-servers resueltos y, si se concedió `openid`, también el issuer, para que userinfo lo acepte. | FR-020 a FR-023, FR-075, FR-081 | Usuario, 2026-11-24 |
| BR-012 | Suspender un cliente bloquea la emisión de tokens y revoca para siempre los ya emitidos; al reactivarlo empieza de cero. Responde la OQ-029 de `client-registry`. | FR-005, FR-052, FR-097, FR-106 | Usuario, 2026-11-24 |
| BR-013 | Un cliente revocado en `client-registry` pierde el acceso desde ese momento (BR-019 de ese contexto). | FR-005, FR-052, FR-097, FR-105 | `client-registry`, 2026-11-23 |
| BR-014 | Si `identity-and-accounts` desactiva una cuenta, inicia su borrado o la borra, lo avisa con reintentos; se revocan todos sus tokens y no se emiten tokens nuevos para ella. Además, el estado se consulta en cada emisión. | FR-097, FR-107, FR-128, FR-129 | Usuario, 2026-11-24; Usuario, 2026-12-02 (OQ-004, OQ-005) |
| BR-015 | Cerrar una sesión, por cualquiera de las causas que avisa `authentication` (cierre de sesión, baja de cuenta, recuperación de contraseña, cambio de contraseña o expiración), revoca todos los tokens emitidos en esa sesión, incluidos los de `offline_access`. | FR-102, FR-126 | Usuario, 2026-11-24; Usuario, 2026-11-26 (SPEC de authentication, BR-026) |
| BR-016 | Los valores de ACR admitidos son `pwd` (contraseña) y `mfa` (doble factor). | FR-031, FR-041, FR-108 | Usuario, 2026-11-24 |
| BR-017 | Solo los resource-servers del catálogo y los contextos internos del Identity Provider (por ejemplo `consent-and-grants`, FR-026 de ese contexto, y `audit-and-security`, FR-037 de ese contexto) consultan la introspección, autenticados como clientes registrados. Para un resource-server, un token cuyo `aud` no lo incluye se informa como inactivo; esa comprobación de `aud` no aplica a los contextos internos. | FR-094 a FR-097, FR-137 | Usuario, 2026-11-24; Usuario, 2026-12-06; Usuario, 2026-12-07 (SPEC de audit-and-security v0.2.0) |
| BR-018 | Límite del endpoint de token: 10 respuestas `invalid_client` o `invalid_grant` en 5 minutos por par (`client_id`, IP) bloquean ese par 300 segundos con código 429 y `Retry-After: 300`. | FR-109 | Usuario, 2026-11-24 |
| BR-019 | La API de administración rechaza con un cuerpo JSON `{error, error_description}` y los códigos comunes con `client-registry` y `key-management`: 401 `unauthenticated` o, si un administrador se autenticó sin `mfa`, 401 `insufficient_user_authentication` (RFC 9470), 403 `forbidden`, 400 `invalid_request`, 404 `not_found`. | FR-113, FR-114, FR-130 | Usuario, 2026-11-24; Usuario, 2026-12-02 (BR-021 de `identity-and-accounts`) |
| BR-020 | Si no se puede confiar en la `redirect_uri` (cliente desconocido, sin `redirect_uri` o no registrada), se muestra una página HTML mínima con un mensaje genérico y un identificador de correlación, sin redirigir. | FR-002 a FR-004, FR-006 | Usuario, 2026-11-24 |
| BR-021 | Revocar un refresh token revoca su familia y los access tokens emitidos con ella. | FR-089 | Usuario, 2026-11-24 |
| BR-022 | El servidor de autorización solo orquesta: valida, delega el inicio de sesión a `authentication` y el consentimiento a `consent-and-grants`, y emite. No muestra pantallas de login ni de consentimiento ni guarda sesiones o consentimientos. | FR-032 a FR-042, FR-101, FR-131 a FR-135 | Usuario, 2026-11-24 |
| BR-023 | Los registros de tokens (expirados o revocados) y los eventos de auditoría se conservan indefinidamente, igual que en `client-registry`. | NFR-008 | Usuario, 2026-11-24 |
| BR-024 | Los request objects solo se admiten por valor (`request`), no por referencia (`request_uri`). | FR-029 | Usuario, 2026-11-24 |
| BR-025 | Los access tokens se firman con RS256. | FR-073 | Usuario, 2026-11-24 (OQ-003) |
| BR-026 | Una solicitud pendiente vive 10 minutos; si expira, el flujo debe empezar de nuevo. | FR-119 | Usuario, 2026-11-24 (OQ-009) |
| BR-027 | Si una dependencia interna no responde, el servidor de autorización falla cerrado: nunca emite, revoca ni valida tokens sin ella. | FR-120, FR-121 | Usuario, 2026-11-24 (OQ-012) |
| BR-028 | Límites: `request` de 64 KB como máximo; `state` y `nonce` de 512 caracteres como máximo; la consulta del administrador se pagina de 100 en 100. | FR-122 a FR-124 | Usuario, 2026-11-24 (OQ-008) |
| BR-029 | Los valores de `amr` (RFC 8176) los da `authentication`: `["pwd"]` o `["pwd","otp","mfa"]` (BR-005 de `authentication`). | FR-044, FR-069, FR-076 | Usuario, 2026-11-26 (SPEC de authentication) |
| BR-030 | Un cliente puede abrir el autorregistro con `prompt=create` (Initiating User Registration via OpenID Connect 1.0). | FR-015, FR-108, FR-127 | Usuario, 2026-12-02 (BR-027 de `identity-and-accounts`) |
| BR-031 | Los eventos de auditoría de revocación, con cualquiera de las causas de FR-116, y de rechazo de FR-117 se publican además en el `EventBus` con Transactional Outbox ([ADR-004](../../../adr/ADR-004-use-transactional-outbox-with-in-process-relay-for-guaranteed-integration.md), Aceptado): se guardan en el esquema propio en la misma transacción que la auditoría local, con un identificador del evento de origen único, y se entregan al menos una vez. Los eventos de revocación incluyen los `client_id` afectados, cada uno con su `sub`, y, en la causa «baja de la cuenta» originada por el aviso de `identity-and-accounts`, el estado alcanzado (`desactivada`, `en borrado` o `borrada`); la originada por el cierre de sesión de `authentication` no lleva estado (Usuario, 2026-12-08, OQ-018). La auditoría local sigue siendo la fuente de verdad. | FR-138 a FR-140 | Usuario, 2026-12-07 (SPEC de audit-and-security v0.2.0); BR-001, BR-002, BR-016 y BR-023 de `audit-and-security` |
| BR-032 | Bloqueo global de IP: antes de procesar una petición al endpoint de token, el servidor de autorización pregunta a `audit-and-security` «¿IP bloqueada?» con 2 segundos de espera; si está bloqueada responde 429 con `Retry-After` igual a los segundos restantes; ante error o tiempo agotado falla abierto (atiende la petición y lo registra en su log). El límite por par de BR-018 se conserva. | FR-142, FR-143 | Usuario, 2026-12-07 (SPEC de audit-and-security v0.2.0); BR-009 y BR-011 de `audit-and-security` |
| BR-033 | Todas las respuestas HTTP del servidor de autorización, incluidas sus páginas, incluyen las cabeceras de seguridad comunes de BR-010 de `audit-and-security`; una página puede endurecer su `Content-Security-Policy`, nunca relajarla. | FR-144 | Usuario, 2026-12-07 (SPEC de audit-and-security v0.2.0); BR-010 de `audit-and-security` |
| BR-034 | Consulta de pertenencia: `audit-and-security` pregunta de forma síncrona qué `client_id` tienen tokens activos para un `sub`, para calcular los destinatarios de sus señales. | FR-141 | Usuario, 2026-12-07 (SPEC de audit-and-security v0.2.0); BR-015 de `audit-and-security` |

### Flujos

**Flujo con código de autorización y PKCE.**

```mermaid
sequenceDiagram
	autonumber
	participant U as Usuario (navegador)
	participant C as Cliente
	participant AZ as authorization
	participant CR as client-registry
	participant AU as authentication
	participant CG as consent-and-grants
	participant KM as key-management
	C->>U: Redirige a /authorize (code_challenge S256, state, nonce, resource)
	U->>AZ: Solicitud de autorización
	AZ->>CR: Consulta el cliente (FR-105)
	CR-->>AZ: Metadatos, estado y nivel
	AZ->>AZ: Valida redirect_uri, PKCE, scopes, resource (FR-002…FR-031)
	AZ->>AU: Redirige con el identificador de la solicitud pendiente (FR-032)
	AU-->>AZ: sub, auth_time, acr, amr, sid
	AZ->>CG: Decisión de consentimiento (FR-036)
	CG-->>AZ: concedido(scopes, claims) o requerido
	opt requerido y sin prompt=none
		AZ->>U: Redirige a la pantalla de consentimiento con el id (FR-131)
		U->>CG: Acepta o rechaza
		CG-->>U: Redirige a authorization con el id
		U->>AZ: Vuelve con el id
		AZ->>CG: Lee el resultado por el id (FR-132)
		CG-->>AZ: aceptado(scopes, claims) o rechazado
	end
	AZ->>U: Redirige a redirect_uri con code y state (FR-043)
	U->>C: code
	C->>AZ: POST /token (code, code_verifier, autenticación)
	AZ->>CR: Verifica el cliente y su secreto (FR-049)
	AZ->>AZ: Valida código y PKCE (FR-055…FR-058)
	AZ->>KM: Firma access token e ID token (FR-073, FR-077)
	AZ-->>C: access_token, id_token, refresh_token (FR-060…FR-062)
```

**Validación de la solicitud de autorización.**

```mermaid
flowchart TD
	A[Solicitud de autorización] --> B{¿client_id conocido y redirect_uri registrada?}
	B -->|No| E[Página de error, sin redirigir]
	B -->|Sí| S{¿Cliente activo?}
	S -->|No| E
	S -->|Sí| P{¿response_type, PKCE, prompt, max_age, claims, request válidos?}
	P -->|No| R[Redirigir con error]
	P -->|Sí| K[Recortar scopes y resolver resource]
	K --> V{¿Quedan scopes y resource válido?}
	V -->|No| R
	V -->|Sí| L[authentication y consent-and-grants]
	L -->|Cancela o rechaza| R
	L -->|cliente_no_activo| E
	L -->|prompt=none sin sesión o sin consentimiento| R
	L -->|Autenticado y consentido| O[Emitir código y redirigir]
```

**Ciclo de vida de una familia de refresh tokens.**

```mermaid
stateDiagram-v2
	[*] --> Activa: Canje de código con offline_access (FR-062)
	Activa --> Activa: Refresh válido: rota el token (FR-063)
	Activa --> Revocada: Reuso de un token rotado (FR-064)
	Activa --> Revocada: Revocación RFC 7009 (FR-089)
	Activa --> Revocada: Cierre de sesión (FR-102)
	Activa --> Revocada: Aviso de sesión cerrada por authentication (FR-126)
	Activa --> Revocada: Suspensión del cliente o baja de la cuenta (FR-106, FR-107)
	Activa --> Revocada: Administrador (FR-110, FR-111)
	Activa --> Revocada: Revocación de la concesión avisada por consent-and-grants (FR-136)
	Activa --> Revocada: Reuso del código que la originó (FR-059)
	Activa --> Expirada: 30 días desde la creación (FR-065)
	Revocada --> [*]
	Expirada --> [*]
```

### Matriz CRUD

| Entidad | Usuario final | Cliente | Resource-server | Administrador | `authentication` / `consent-and-grants` |
| --- | --- | --- | --- | --- | --- |
| Solicitud pendiente | C (al iniciar el flujo) | — | — | — | R |
| Código de autorización | — | R (canje), U (marcar canjeado) | — | — | — |
| Access token | D (cierre de sesión) | C (por grant), D (revocar) | R (introspección) | R, D | D (`consent-and-grants`: aviso de revocación de concesión, FR-136) |
| Familia de refresh tokens | D (cierre de sesión) | C, U (rotar), D (revocar) | — | R, D | D (`consent-and-grants`: aviso de revocación de concesión, FR-136) |
| Catálogo de resource-servers | — | — | — | — (configuración, BR-011) | — |
| Evento de auditoría | — | — | — | — (consulta fuera del MVP de este contexto) | — |

## 12. Datos

| Entidad | Campo | Tipo | Obligatorio | Validación | Notas |
| --- | --- | --- | --- | --- | --- |
| Solicitud pendiente | identificador | texto aleatorio | sí | NFR-007 | Vive 10 minutos (BR-026) |
| Solicitud pendiente | parámetros validados | estructura | sí | FR-007 a FR-031 | Incluye `state`, `nonce`, `code_challenge`, scopes recortados, resources, `claims`, `prompt`, `max_age`, `acr_values` |
| Código de autorización | valor | texto aleatorio | sí | NFR-007 | Un solo uso |
| Código de autorización | asociaciones | estructura | sí | FR-044 | Cliente, `redirect_uri`, `code_challenge`, scopes, resources, `nonce`, claims, `sub`, `auth_time`, `acr`, `amr`, sesión (`sid`) |
| Código de autorización | emitido / canjeado | instante | sí / no | BR-003 | Expira a los 60 s |
| Access token | `jti` | texto aleatorio | sí | NFR-007 | Se guarda para revocación e introspección |
| Access token | `client_id`, `sub`, scopes, `aud`, `iat`, `exp` | varios | sí | FR-074, FR-075 | |
| Access token | origen | referencia | sí | — | Código, familia de refresh tokens o `client_credentials`; sesión si hay usuario |
| Access token | estado | activo \| revocado | sí | — | Con causa e instante de revocación |
| Familia de refresh tokens | identificador | texto aleatorio | sí | NFR-007 | |
| Familia de refresh tokens | `client_id`, `sub`, scopes, resources, sesión | varios | sí | — | |
| Familia de refresh tokens | creada / expira | instante | sí | BR-006 | `expira` = `creada` + 30 días |
| Familia de refresh tokens | estado | activa \| revocada \| expirada | sí | — | Con causa e instante de revocación |
| Refresh token | hash del valor | texto | sí | NFR-003 | Nunca el valor en claro |
| Refresh token | estado | vigente \| rotado | sí | BR-006 | Solo un vigente por familia |
| Assertion de cliente usada | `jti`, `client_id`, `exp` | varios | sí | FR-050 | Evita la repetición de un `client_assertion` hasta su `exp` |
| Contador de intentos | par (`client_id`, IP), fallos, bloqueado hasta | varios | sí | BR-018 | |
| Catálogo de resource-servers | URI, `client_id`, predeterminado | configuración | sí | BR-011 | Exactamente uno predeterminado |
| Evento de auditoría | tipo, actor, `client_id`, `sub`, tokens afectados, causa, IP, instante | varios | según tipo | FR-115 a FR-118 | Sin valores de tokens, secretos ni `code_verifier` |

- **Retención y privacidad:** los registros de tokens expirados o revocados y los eventos de auditoría se conservan indefinidamente (BR-023). El `sub`, la dirección IP y los claims son datos personales; los claims no se guardan en este contexto, se consultan a `identity-and-accounts` en cada emisión. Los valores de códigos, tokens, secretos y `code_verifier` nunca se escriben en registros ni en la auditoría (NFR-004).

## 13. Casos límite y manejo de errores

| Categoría | Caso | Comportamiento esperado | Requisito |
| --- | --- | --- | --- |
| Nulo / vacío | Sin `client_id` o `redirect_uri` | Página de error, sin redirigir | FR-002, FR-003 |
| Nulo / vacío | Sin `scope` | Se usan los scopes registrados del cliente | FR-018 |
| Nulo / vacío | Recorte que deja la lista vacía | `invalid_scope` | FR-019 |
| Nulo / vacío | Sin `resource` | Resource-server predeterminado | FR-021 |
| Nulo / vacío | Sin `code_challenge` o sin método | `invalid_request` | FR-011, FR-012 |
| Nulo / vacío | Canje sin `code_verifier` | `invalid_request` | FR-057 |
| Nulo / vacío | `acr_values` solo con valores no admitidos | Se trata como si no viniera | FR-031 |
| Duplicados / idempotencia | Parámetro repetido | `invalid_request` | FR-007, FR-046 |
| Duplicados / idempotencia | Código canjeado dos veces | `invalid_grant` y revocación de lo emitido | FR-059 |
| Duplicados / idempotencia | Refresh token rotado presentado de nuevo | `invalid_grant` y revocación de la familia | FR-064 |
| Duplicados / idempotencia | `client_assertion` con un `jti` ya usado | `invalid_client` | FR-050, FR-052 |
| Duplicados / idempotencia | Revocar un token ya revocado | 200 sin cambios | FR-091 |
| Duplicados / idempotencia | Aviso repetido de revocación de una concesión | Se confirma sin volver a aplicarlo | FR-136 |
| Concurrencia | Dos canjes simultáneos del mismo código | Solo uno obtiene tokens; el otro se trata como reuso | FR-059 |
| Concurrencia | Dos refresh simultáneos con el mismo refresh token | Solo uno rota; el otro se trata como reuso y revoca la familia | FR-063, FR-064 |
| Concurrencia | Cliente suspendido mientras canjea un código | La consulta síncrona lo ve suspendido: `invalid_client` | FR-052, FR-105 |
| Concurrencia | Cliente suspendido o revocado entre la validación y la decisión de consentimiento | `consent-and-grants` responde `cliente_no_activo`: página de error con código 400, sin redirigir | FR-135 |
| Permisos | `client_credentials` desde un cliente público | `unauthorized_client` | FR-070 |
| Permisos | Administrador con un token sin `mfa` | 401 `insufficient_user_authentication`, sin ejecutar la operación | FR-130 |
| Permisos | Refresco con una cuenta en borrado | `invalid_grant` | FR-128, FR-129 |
| Permisos | Introspección de un token de otra audiencia | `{"active": false}` | FR-097 |
| Permisos | Introspección desde un cliente que no es resource-server ni contexto interno | 403 `unauthorized_client` | FR-095 |
| Permisos | Introspección desde un contexto interno (`consent-and-grants` o `audit-and-security`) de un token cuyo `aud` no lo incluye | Se informa según su estado, sin comprobar el `aud` | FR-137 |
| Permisos | Revocar un token de otro cliente | No se revoca; 400 `invalid_request` | FR-092 |
| Permisos | Userinfo con access token sin `openid` | 403 `insufficient_scope` | FR-084 |
| Permisos | Refresh que amplía scopes | `invalid_scope` | FR-066 |
| Permisos | `resource` en el canje que no estaba en la autorización | `invalid_target` | FR-022 |
| Límites | Código a los 60 s o más | `invalid_grant` | FR-045, FR-055 |
| Límites | Familia de refresh tokens con 30 días o más | `invalid_grant` | FR-065 |
| Límites | Un par acumula 10 fallos en 5 minutos | Toda solicitud de ese par durante 300 s recibe 429 con `Retry-After: 300` | FR-109 |
| Límites | `request` de más de 64 KB; `state` o `nonce` de más de 512 caracteres | `invalid_request_object` / `invalid_request` | FR-122, FR-123 |
| Límites | El usuario vuelve del login o del consentimiento después de 10 minutos | Página de error, sin código | FR-119 |
| Límites | El resultado de consentimiento leído es `no_encontrado` | Página de error, sin código | FR-133 |
| Límites | El navegador vuelve de `consent-and-grants` sin que el usuario haya decidido (`sin_decisión`) | Página de error, sin código | FR-134 |
| Fallo externo | `client-registry` no responde | Falla cerrado: 503 `temporarily_unavailable` o página de error | FR-120, FR-121 |
| Fallo externo | `key-management` no responde o rechaza la firma (por ejemplo, sin clave maestra) | Falla cerrado: 503 `temporarily_unavailable` | FR-120 |
| Fallo externo | `jwks_uri` del cliente inaccesible al verificar un `client_assertion` o un request object | Por definir | OQ-013 |
| Fallo externo | `identity-and-accounts` no responde | Falla cerrado: 503 `temporarily_unavailable` o redirigir con `temporarily_unavailable` | FR-120, FR-121 |
| Fallo externo | `authentication` o `consent-and-grants` no responden | `authentication`: muestra su página de error tras 2 segundos (FR-089 y FR-090 de `authentication`); el usuario no vuelve y la solicitud pendiente expira (FR-119). `consent-and-grants`: si no responde a la decisión o responde `temporarily_unavailable` (FR-046 de `consent-and-grants`), se falla cerrado y se redirige con `temporarily_unavailable` (BR-027); si su pantalla falla, el usuario no vuelve y, si vuelve después de 10 minutos, se muestra la página de error sin código (FR-119) | FR-119, FR-121 |
| Límites | Una IP bloqueada por `audit-and-security` llama al endpoint de token | 429 con `Retry-After` igual a los segundos que faltan del bloqueo, sin procesar la petición | FR-142 |
| Permisos | Cliente de registro abierto pide `client_credentials` con un scope distinto de `ssf.manage` | 400 `invalid_scope`, sin token | FR-145 |
| Nulo / vacío | Revocación con causa «baja de la cuenta» originada por un cierre de sesión de `authentication` | El evento no lleva estado de la cuenta | FR-140 |
| Fallo externo | `audit-and-security` no responde «¿IP bloqueada?» en 2 segundos o devuelve un error | Se atiende la petición como si la IP no estuviera bloqueada y se registra el fallo en el log | FR-143 |
| Fallo externo | El proceso termina después de confirmar la transacción y antes de entregar el evento a `audit-and-security` | El evento queda en el outbox del esquema propio y se entrega después, al menos una vez | FR-138 |
| Nulo / vacío | Consulta de pertenencia de un `sub` sin tokens activos | Lista vacía de `client_id` | FR-141 |

## 14. Requisitos no funcionales

| ID | Categoría | Requisito | Medida / umbral | Verificación |
| --- | --- | --- | --- | --- |
| NFR-001 | rendimiento | El servidor de autorización deberá responder el endpoint de token, la introspección y userinfo dentro del umbral indicado. | p95 ≤ 200 ms con 100 solicitudes/s, medido en el servidor | prueba |
| NFR-002 | disponibilidad | El servidor de autorización deberá mantener disponibles el endpoint de autorización, el de token, la introspección y userinfo. | 99,9 % mensual | análisis |
| NFR-003 | seguridad | El servidor de autorización deberá guardar los refresh tokens solo como hash. | 0 refresh tokens en claro en el almacenamiento | inspección |
| NFR-004 | seguridad | El servidor de autorización no deberá escribir valores de códigos, access tokens, ID tokens, refresh tokens, `client_secret`, `client_assertion` ni `code_verifier` en la auditoría, los registros de operación ni las respuestas de administración. | 0 apariciones en una búsqueda sobre auditoría y registros de una ejecución de prueba completa | inspección |
| NFR-005 | seguridad | El servidor de autorización deberá exponer sus endpoints solo sobre TLS. | 100 % de los endpoints; las conexiones sin TLS se rechazan (RFC 6749, sección 3.1) | prueba |
| NFR-006 | cumplimiento | El servidor de autorización deberá pasar los planes «Basic OP», «Config OP» y «Dynamic OP» de la suite de conformidad de la OpenID Foundation. | 100 % de las pruebas aplicables | prueba |
| NFR-007 | seguridad | El servidor de autorización deberá generar códigos, refresh tokens, `jti` e identificadores de solicitud pendiente con un generador criptográfico. | ≥ 128 bits de entropía cada uno (RFC 6749, sección 10.10) | inspección |
| NFR-008 | auditoría | El servidor de autorización deberá conservar los eventos de auditoría y los registros de tokens indefinidamente. | 0 eventos borrados; sin política de expiración | inspección |

## 15. Interfaces y recursos externos

| Interfaz / recurso | Propósito | Enlace / contrato |
| --- | --- | --- |
| Endpoint de autorización | Solicitud de autorización (navegador) | RFC 6749, sección 4.1; OpenID Connect Core, sección 3.1 |
| Endpoint de token | Canje de código, refresh y `client_credentials` | RFC 6749, secciones 4.1.3, 4.4 y 6 |
| Userinfo | Claims del usuario | OpenID Connect Core, sección 5.3 |
| Endpoint de revocación | Revocación por el cliente | RFC 7009 |
| Endpoint de introspección | Estado de un token para los resource-servers | RFC 7662 |
| Endpoint de cierre de sesión | Cierre de sesión iniciado por el cliente | OpenID Connect RP-Initiated Logout 1.0 |
| API de administración | Revocar y consultar tokens | BR-019; FR-110 a FR-114, FR-130 |
| `client-registry` | Consulta síncrona del cliente y verificación del secreto | FR-085, FR-086 y FR-095 de `client-registry` |
| `key-management` | Firma y descifrado; campos del documento de descubrimiento | FR-021 a FR-025 y FR-029 de `key-management` |
| `authentication` | Inicio de sesión y cierre de sesión | [SPEC de authentication](../authentication/SPEC.md) (BR-019, FR-001 a FR-005, FR-052 a FR-057) |
| `consent-and-grants` | Decisión de consentimiento: `concedido` / `requerido` / `cliente_no_activo` / `temporarily_unavailable`; resultado por id de la solicitud pendiente: `aceptado` / `rechazado` / `sin_decisión` / `no_encontrado`; aviso de revocación de los tokens de un par (`sub`, `client_id`) con causa | [SPEC de consent-and-grants](../consent-and-grants/SPEC.md) v0.2.0 (BR-014, BR-015, FR-001, FR-021, FR-035, FR-036, FR-046, FR-053); FR-036, FR-038, FR-040, FR-042, FR-131 a FR-136 de este documento |
| `identity-and-accounts` | Claims, `sub`, estado de la cuenta, avisos de baja y comprobación del administrador | [SPEC de identity-and-accounts](../identity-and-accounts/SPEC.md): FR-045 a FR-050, FR-062, FR-095 |
| Suite de conformidad de la OpenID Foundation | Planes «Basic OP», «Config OP» y «Dynamic OP» | https://openid.net/certification/ |
| `EventBus` (salida, Transactional Outbox) | Eventos de revocación y de rechazo para `audit-and-security` | FR-138 a FR-140; [ADR-004](../../../adr/ADR-004-use-transactional-outbox-with-in-process-relay-for-guaranteed-integration.md) (Aceptado); BR-001 de [audit-and-security](../audit-and-security/SPEC.md) |
| Consulta de pertenencia (entrada síncrona) | `client_id` con tokens activos de un `sub` | FR-141; BR-015 de `audit-and-security` |
| «¿IP bloqueada?» de `audit-and-security` | Bloqueo global de IP en el endpoint de token | FR-142, FR-143; FR-025 y FR-029 de `audit-and-security` |
| Cabeceras de seguridad comunes | Cabeceras de toda respuesta HTTP | FR-144; FR-030 a FR-035 de `audit-and-security` |

## 16. Consideraciones de entrega

- **Migración:** no hay datos previos; es un contexto nuevo.
- **Despliegue:** el catálogo de scopes desplegado debe incluir `offline_access` como scope base (BR-010; BR-021 de `client-registry`) y la configuración debe tener el catálogo de resource-servers con un predeterminado (BR-011). `key-management` retira las claves a las 24 horas y 15 minutos (BR-006 de ese contexto; BR-008 de este documento).
- **Dependencia de arquitectura:** FR-138 a FR-140 dependen de [ADR-004](../../../adr/ADR-004-use-transactional-outbox-with-in-process-relay-for-guaranteed-integration.md) (Aceptado).
- **Reversión:** los tokens se conservan, así que revertir una versión no pierde datos. Los access tokens emitidos siguen verificándose con el JWKS hasta que expiran (15 minutos como máximo).

## 17. Preguntas abiertas

| ID | Pregunta | Responsable | Bloquea | Estado |
| --- | --- | --- | --- | --- |
| OQ-001 | ¿Cuál es el contrato con `authentication` y `consent-and-grants`? Cómo se entrega la solicitud pendiente, cómo se recibe el resultado (`sub`, `auth_time`, `acr`, sesión, scopes y claims consentidos), cómo se tratan `prompt`, `max_age`, `login_hint` y `select_account`, y cómo se confirma y cierra la sesión. | Usuario / `authentication` / `consent-and-grants` | FR-032 a FR-042, FR-100, FR-101 | respondida (2026-11-26) en la parte de `authentication`: contrato de [SPEC de authentication](../authentication/SPEC.md) v0.4.0 (BR-019, FR-001 a FR-005, FR-052, FR-054 a FR-057). Aplicado en FR-032, FR-101, FR-125, FR-126, BR-015 y BR-029. La parte de `consent-and-grants` pasa a OQ-014, respondida el 2026-12-06. |
| OQ-002 | ¿Qué scopes puede pedir un cliente con `client_credentials`? ¿Se rechazan `openid`, `profile`, `email` y `offline_access`? | Usuario | FR-072 | abierta |
| OQ-003 | ¿Con qué algoritmo se firman los access tokens (RS256, ES256 o EdDSA)? | Usuario | FR-073 | respondida (2026-11-24): RS256. Aplicado en FR-073 y BR-025. |
| OQ-004 | ¿Cómo se entera el servidor de autorización de que un cliente se suspendió o de que una cuenta se desactivó o borró (aviso del otro contexto, o consulta en cada operación con el instante del cambio)? | Usuario / `client-registry` / `identity-and-accounts` | FR-106 | abierta en la parte de clientes suspendidos. Respondida (2026-12-02) en la de cuentas: aviso con reintentos hasta confirmarse y consulta del estado en cada emisión. Aplicado en FR-107, FR-128, FR-129 y BR-014. |
| OQ-005 | ¿Cuál es el contrato con `identity-and-accounts`: identificador `sub`, claims disponibles y estado de la cuenta? | Usuario / `identity-and-accounts` | FR-079, FR-080, FR-085 | respondida (2026-12-02): `sub` UUID versión 4; claims y estado en la sección 12 y los FR-045 a FR-048 del SPEC de `identity-and-accounts`; sin teléfono. Aplicado en FR-079, FR-080 y FR-085. |
| OQ-006 | Si el cliente de una solicitud de autorización está suspendido o revocado, ¿se muestra la página de error o se redirige con `unauthorized_client`? | Usuario | FR-005 | respondida (2026-11-24): página de error. Aplicado en FR-005. |
| OQ-007 | ¿Un refresh con `openid` devuelve un ID token nuevo? | Usuario | FR-069 | respondida (2026-11-24): sí. Aplicado en FR-069. |
| OQ-008 | ¿Qué límites aplican al tamaño de `request` y a la longitud de `state`, `nonce` y demás parámetros? ¿La consulta de tokens del administrador se pagina? | Usuario | Casos límite de la sección 13; FR-112 | respondida (2026-11-24): `request` ≤ 64 KB; `state` y `nonce` ≤ 512 caracteres; páginas de 100. Aplicado en BR-028 y FR-122 a FR-124. |
| OQ-009 | ¿Cuánto tiempo vive una solicitud pendiente mientras el usuario inicia sesión y consiente? | Usuario | Caso límite de la sección 13 | respondida (2026-11-24): 10 minutos. Aplicado en BR-026 y FR-119. |
| OQ-010 | Si un cliente revoca un token emitido para otro cliente, ¿se responde 200 sin revelar nada o se rechaza con un error? | Usuario | FR-092 | respondida (2026-11-24): 400 `invalid_request`. Aplicado en FR-092. |
| OQ-011 | Si un cliente que no es resource-server consulta la introspección, ¿se responde 401 `invalid_client`, 403 o `{"active": false}`? | Usuario | FR-095 | respondida (2026-11-24): 403 `unauthorized_client`. Aplicado en FR-095. |
| OQ-012 | ¿Qué responde el servidor de autorización si `client-registry`, `key-management` o `identity-and-accounts` no responden? | Usuario | Casos límite de fallo externo de la sección 13 | respondida (2026-11-24): falla cerrado. Aplicado en BR-027, FR-120 y FR-121. `authentication` y `consent-and-grants` quedan en OQ-001; la parte de `consent-and-grants` quedó respondida con OQ-014 (2026-12-06): FR-121 también aplica a `consent-and-grants`. |
| OQ-013 | Si el `jwks_uri` de un cliente no responde al verificar un `client_assertion` o un request object, ¿se usa la última copia conocida de sus claves o se rechaza (`invalid_client` / `invalid_request_object`)? | Usuario | Caso límite de fallo externo de la sección 13 | abierta |
| OQ-014 | ¿Cuál es el contrato con `consent-and-grants`? Cómo se entrega la solicitud pendiente a `consent-and-grants` y cómo se reciben los scopes y claims consentidos. | Usuario / `consent-and-grants` | FR-036, FR-038, FR-042 y la parte de consentimiento de FR-040 | respondida (2026-12-06): contrato híbrido de BR-014 de `consent-and-grants` ([SPEC de consent-and-grants](../consent-and-grants/SPEC.md) v0.2.0). Aplicado en FR-036, FR-038, FR-040, FR-042 y en los requisitos nuevos FR-131 a FR-136; el caso `sin_decisión` (FR-134) pasa a OQ-017. |
| OQ-015 | Si el usuario rechaza la confirmación de cierre de sesión (`authentication` devuelve `cierre_rechazado`, FR-057 de `authentication`), ¿qué muestra el servidor de autorización (redirigir a `post_logout_redirect_uri` sin cerrar, página de sesión no cerrada, otro)? | Usuario | Ninguno todavía (comportamiento nuevo) | abierta |
| OQ-016 | ¿Cómo se especifica el flujo de dispositivo RFC 8628 en el servidor de autorización (`device_authorization_endpoint`, formato y vida del `user_code` y del `device_code`, intervalo de sondeo, grant `urn:ietf:params:oauth:grant-type:device_code`, paso por `consent-and-grants`)? `authentication` solo atiende la página de verificación (BR-018 y OQ-005 de `authentication`). Decidido (2026-12-06) el paso por `consent-and-grants`: usa el mismo contrato (FR-009 de `consent-and-grants`, bloqueado por su OQ-001). | Usuario / `authentication` | FR-077 a FR-084 de `authentication` | abierta |
| OQ-017 | Si al leer el resultado de consentimiento (FR-132) `consent-and-grants` responde `sin_decisión` (el navegador vuelve a `authorization` sin que el usuario haya aceptado ni rechazado en la pantalla), ¿qué hace el servidor de autorización: mostrar la página de error, redirigir con `access_denied`, volver a redirigir a la pantalla de consentimiento u otra cosa? | Usuario | FR-134 | respondida (2026-12-06): se muestra la página de error y no se emite el código, como en FR-119 y FR-133. Aplicado en FR-134. |
| OQ-018 | FR-116 registra la causa «baja de la cuenta» tanto al revocar por el aviso de `identity-and-accounts` (FR-107), que trae el estado alcanzado, como al revocar por el aviso de cierre de sesión de `authentication` con esa causa (FR-126), que solo trae `sid` y causa. `audit-and-security` necesita el estado alcanzado (`desactivada`, `en borrado` o `borrada`) en los eventos con esa causa (BR-023 de ese contexto). ¿Qué estado lleva el evento originado por FR-126: se consulta a `identity-and-accounts`, `authentication` lo añade a su aviso, o ese evento no lo lleva? | Usuario / `authentication` / `audit-and-security` | FR-140 (causa originada por FR-126) | respondida (2026-12-08): el evento originado por FR-126 no lleva estado y no origina señales RISC `account-*`; solo el originado por el aviso de `identity-and-accounts` (FR-107) lleva el estado y las origina. Aplicado en FR-140 y BR-031, y en FR-054, FR-055 y FR-080 de `audit-and-security`. |

## 18. Trazabilidad

### Requisitos → historias de usuario

| Requisitos | Historias | Estado |
| --- | --- | --- |
| FR-001 a FR-006 | [US-001](user-stories/US-001-client-and-redirect-uri-validation.md) | cubierto |
| FR-007 a FR-016, FR-123 | [US-002](user-stories/US-002-authorization-parameters-and-pkce.md) | cubierto |
| FR-017 a FR-023 | [US-003](user-stories/US-003-scopes-and-resource-indicators.md) | cubierto |
| FR-024 a FR-029, FR-122 | [US-004](user-stories/US-004-request-objects.md) | cubierto |
| FR-030, FR-031 | [US-005](user-stories/US-005-id-token-hint-and-acr-values.md) | cubierto |
| FR-032 a FR-042, FR-119, FR-125, FR-127, FR-131 a FR-135 | [US-006](user-stories/US-006-login-and-consent-orchestration.md) | cubierto |
| FR-043 a FR-045 | [US-007](user-stories/US-007-authorization-code-issuance.md) | cubierto |
| FR-046 a FR-054 | [US-008](user-stories/US-008-token-endpoint-client-authentication.md) | cubierto |
| FR-055 a FR-062 | [US-009](user-stories/US-009-authorization-code-exchange.md) | cubierto |
| FR-063 a FR-069 | [US-010](user-stories/US-010-refresh-token-rotation.md) | cubierto |
| FR-070 a FR-072 | [US-011](user-stories/US-011-client-credentials-grant.md) | cubierto (FR-072 bloqueado por OQ-002) |
| FR-073 a FR-080 | [US-012](user-stories/US-012-token-contents-and-signing.md) | cubierto |
| FR-081 a FR-087 | [US-013](user-stories/US-013-userinfo-endpoint.md) | cubierto |
| FR-088 a FR-093 | [US-014](user-stories/US-014-token-revocation.md) | cubierto |
| FR-094 a FR-097, FR-137 | [US-015](user-stories/US-015-token-introspection.md) | cubierto |
| FR-098 a FR-104, FR-126 | [US-016](user-stories/US-016-rp-initiated-logout.md) | cubierto |
| FR-105 a FR-107, FR-128, FR-129 | [US-017](user-stories/US-017-client-suspension-and-account-deactivation.md) | cubierto (FR-106 bloqueado por OQ-004) |
| FR-136 | [US-024](user-stories/US-024-grant-revocation-notice.md) | cubierto |
| FR-108 | [US-018](user-stories/US-018-discovery-fields.md) | cubierto |
| FR-109 | [US-019](user-stories/US-019-token-endpoint-rate-limit.md) | cubierto |
| FR-110 a FR-114, FR-124, FR-130 | [US-020](user-stories/US-020-admin-token-revocation-and-queries.md) | cubierto |
| FR-115 a FR-118 | [US-021](user-stories/US-021-audit-trail.md) | cubierto |
| FR-120, FR-121 | [US-022](user-stories/US-022-fail-closed-dependencies.md) | cubierto |
| BR-030 | [US-002](user-stories/US-002-authorization-parameters-and-pkce.md), [US-006](user-stories/US-006-login-and-consent-orchestration.md), [US-018](user-stories/US-018-discovery-fields.md) | cubierto |
| NFR-001 a NFR-008 | [US-023](user-stories/US-023-quality-and-conformance.md) | cubierto |
| FR-138 a FR-145, BR-031 a BR-034 | [US-025](user-stories/US-025-audit-and-security-integration.md) | cubierto |

### Índice de propuestas

| ID | Título | Estado |
| --- | --- | --- |
| [PROP-001](proposals/PROP-001-front-and-back-channel-logout.md) | Aviso de cierre de sesión a los demás clientes | propuesta |
| [PROP-002](proposals/PROP-002-request-objects-by-reference.md) | Request objects por referencia (`request_uri`) | propuesta |

## 19. Registro de cambios

| Versión | Fecha | Cambio | Autor |
| --- | --- | --- | --- |
| 0.1.0 | 2026-11-24 | Encabezado inicial | `briancastro-bc` |
| 0.2.0 | 2026-11-24 | Primer borrador completo tras 10 rondas de entrevista: 118 FR, 24 BR, 8 NFR y 12 preguntas abiertas | Usuario y Claude |
| 0.3.0 | 2026-11-24 | Respuestas a OQ-003, OQ-006 a OQ-012. Modificados FR-005, FR-069, FR-073, FR-092 y FR-095; añadidos FR-119 a FR-124, BR-025 a BR-028 y OQ-013 | Usuario y Claude |
| 0.4.0 | 2026-11-24 | División MVP / fuera de alcance aprobada. 23 historias y 2 propuestas; matriz de trazabilidad completa. Precisados FR-024 (frente a FR-121) y FR-097 (depende de OQ-004); corregidas la matriz CRUD y los casos límite de FR-109 y de la solicitud pendiente | Usuario y Claude |
| 0.4.1 | 2026-11-24 | Aplicados los ajustes en otros contextos: `client-registry` v0.7.0 (`offline_access` como scope base; OQ-029 respondida) y `key-management` v0.6.0 (OQ-001 respondida: 15 minutos) | Usuario y Claude |
| 0.5.0 | 2026-11-26 | Contrato con `authentication` acordado ([SPEC de authentication](../authentication/SPEC.md) v0.4.0): OQ-001 respondida en su parte de `authentication`; la parte de `consent-and-grants` pasa a la nueva OQ-014. Desbloqueados FR-032 a FR-035, FR-037, FR-039, FR-041, FR-100 y FR-101; FR-036, FR-038, FR-040 (consentimiento) y FR-042 pasan a bloqueados por OQ-014. Modificados FR-032 (redirección con el identificador de la solicitud pendiente), FR-044, FR-069 y FR-076 (`amr`), FR-101 (sesión indicada con `id_token_hint` y `logout_hint`), FR-116 (causas recuperación de contraseña y expiración de la sesión) y BR-015 (cualquier causa de cierre avisada por `authentication`). Añadidos FR-125 (`account_selection_required`), FR-126 (revocación al avisar `authentication` un cierre de sesión), BR-029 (`amr`), OQ-015 (rechazo de la confirmación de cierre) y OQ-016 (flujo de dispositivo). Actualizados las dependencias, el diagrama de secuencia, los datos del código, los casos límite, las interfaces y la trazabilidad | Usuario y Claude |
| 0.5.1 | 2026-11-26 | Aclarado que la confirmación de cierre de sesión (FR-100) la muestra `authentication`; FR-126 añadido al ciclo de vida del token. US-007, US-010, US-016 y US-021 re-aprobadas | Usuario y Claude |
| 0.6.0 | 2026-12-03 | Cambios exigidos por el SPEC de `identity-and-accounts`: OQ-005 respondida y OQ-004 respondida en la parte de cuentas (sigue abierta la de clientes suspendidos). Añadidos FR-127 a FR-130 y BR-030; modificados FR-015, FR-033, FR-039, FR-079, FR-080, FR-085, FR-097, FR-106 a FR-108, FR-114, FR-116, FR-126, BR-014, BR-015 y BR-019. US-002, US-006, US-012, US-013, US-016, US-017, US-018, US-020 y US-021 pendientes de re-aprobación | Usuario y Claude |
| 0.6.1 | 2026-12-06 | El usuario re-aprueba US-002, US-012, US-013, US-016, US-018, US-020 y US-021 (pasan a `ready`) y también US-006 y US-017, que siguen en `draft` por OQ-014 y OQ-004. US-012 usa un `sub` UUID versión 4 de ejemplo y comprueba su formato (FR-080); US-020 escribe `acr_values="mfa"` entre comillas como FR-130; US-006 y US-016 citan la versión vigente del SPEC de `authentication` (v0.8.0) | Usuario y Claude |
| 0.7.0 | 2026-12-06 | Cambios exigidos por el SPEC de `consent-and-grants` v0.2.0 (sección 16 de ese contexto; Usuario, 2026-12-06 (SPEC de consent-and-grants v0.2.0)). OQ-014 respondida con el contrato híbrido de su BR-014: desbloqueados y modificados FR-036 (decisión con `sub`, `client_id`, scopes, claims, `prompt=consent` e id de la solicitud pendiente), FR-038 (`requerido`), FR-040 (`rechazado`) y FR-042 (`concedido` o `aceptado`). Añadidos FR-131 (redirigir a la pantalla de consentimiento), FR-132 (leer el resultado por id), FR-133 (`no_encontrado`), FR-134 (`sin_decisión`, bloqueado por la nueva OQ-017), FR-135 (`cliente_no_activo`, como FR-005) y FR-136 (aviso de revocación de los tokens de un par). Modificados FR-116 (causa «revocación de concesión») y BR-022 (aplica a). OQ-016 anota que el consentimiento del flujo de dispositivo usa el mismo contrato (sigue abierta); OQ-001 y OQ-012 anotan la respuesta. Las filas de OQ-014 a OQ-016, que estaban por error en la tabla de la sección 13, pasan a la sección 17 sin cambiar su ID. Actualizados dependencias, visión general, diagramas, matriz CRUD, casos límite, interfaces y trazabilidad. US-006 actualizada (sigue en `draft` por OQ-017); US-021 y US-022 actualizadas y pendientes de re-aprobación; añadida US-024 | Usuario y Claude |
| 0.7.0 | 2026-12-06 | Respuestas del usuario (Usuario, 2026-12-06): OQ-017 respondida, FR-134 modificado y desbloqueado (`sin_decisión` → página de error sin código). BR-017 modificada: los contextos internos del Identity Provider (por ejemplo `consent-and-grants`, FR-026 de ese contexto) también consultan la introspección, sin la comprobación de `aud`; modificados FR-095 y FR-097 y añadido FR-137. US-006 sigue en `draft` solo por la re-aprobación pendiente; US-015 pasa a `draft` pendiente de re-aprobación | Usuario y Claude |
| 0.8.0 | 2026-12-07 | Cambios exigidos por el SPEC de `audit-and-security` v0.2.0 (sección 16 de ese contexto; Usuario, 2026-12-07 (SPEC de audit-and-security v0.2.0)): añadidos FR-138 (publicación de los eventos de revocación y de rechazo por el `EventBus` con Transactional Outbox, [ADR-004](../../../adr/ADR-004-use-transactional-outbox-with-in-process-relay-for-guaranteed-integration.md), Propuesto), FR-139 (`client_id` afectados con su `sub` en los eventos de revocación), FR-140 (estado alcanzado en la causa «baja de la cuenta»; en parte bloqueado por la nueva OQ-018), FR-141 (consulta de pertenencia), FR-142 y FR-143 (bloqueo global de IP en el endpoint de token, con falla abierta), FR-144 (cabeceras de seguridad comunes), BR-031 a BR-034 y OQ-018. Modificados FR-137 y BR-017: la introspección para contextos internos cubre a `audit-and-security`. `audit-and-security` añadido a los contextos internos. Actualizados glosario, dependencias, casos límite, interfaces, entrega y trazabilidad. US-015 sigue en `draft` pendiente de re-aprobación; añadida US-025 | Usuario y Claude |
| 0.8.1 | 2026-12-08 | Respuestas del usuario (Usuario, 2026-12-08): OQ-018 respondida, FR-140 desbloqueado y modificado (el evento originado por FR-126 no lleva estado) y BR-031 aclarada; añadido FR-145 (400 `invalid_scope` si un cliente de registro abierto pide `client_credentials` con un scope distinto de `ssf.manage`; respuesta a OQ-035 de `client-registry`). El usuario aprueba la inferencia de FR-141 (tokens activos incluyen familias de refresh tokens): fuente añadida, sin cambio de comportamiento. US-025 actualizada y pasa a `ready` | Usuario y Claude |
| 0.8.2 | 2026-12-09 | ADR-004 pasa de Propuesto a Aceptado en las citas (Usuario, 2026-12-09). Sin cambios de comportamiento. | Usuario |
| 0.8.3 | 2027-01-01 | El usuario aprueba US-006, US-015, US-021, US-022, US-024 y US-025, ya implementadas (pasan a `ready`; Usuario, 2027-01-01). Sin cambios de comportamiento. | Usuario |
| 0.8.4 | 2027-01-01 | El aviso de sesión cerrada (FR-104) lo muestra `identity-web`: el servidor redirige allí en vez de servir HTML, como pide ADR-006. **Pendiente de aprobación del usuario.** | Usuario y Claude |
