# SPEC: consent-and-grants (consentimiento del usuario y concesiones a clientes)

| Campo | Valor |
| --- | --- |
| Estado | en revisión |
| Versión | 0.5.1 |
| Responsable | `briancastro-bc` |
| Última actualización | 2027-01-01 |
| Relacionado | [README del Identity Provider](../README.md), [SPEC de authorization](../authorization/SPEC.md) v0.6.1, [SPEC de authentication](../authentication/SPEC.md), [SPEC de client-registry](../client-registry/SPEC.md), [SPEC de identity-and-accounts](../identity-and-accounts/SPEC.md), [RFC 6749](https://www.rfc-editor.org/rfc/rfc6749), [RFC 7591](https://www.rfc-editor.org/rfc/rfc7591), [RFC 7662](https://www.rfc-editor.org/rfc/rfc7662), [RFC 8628](https://www.rfc-editor.org/rfc/rfc8628), [RFC 8707](https://www.rfc-editor.org/rfc/rfc8707), [RFC 9396](https://www.rfc-editor.org/rfc/rfc9396), [RFC 9470](https://www.rfc-editor.org/rfc/rfc9470), [RFC 9700](https://www.rfc-editor.org/rfc/rfc9700), [OpenID Connect Core 1.0](https://openid.net/specs/openid-connect-core-1_0.html), [OpenID Connect Dynamic Client Registration 1.0](https://openid.net/specs/openid-connect-registration-1_0.html), [WCAG 2.2](https://www.w3.org/TR/WCAG22/), [SPEC de audit-and-security](../audit-and-security/SPEC.md) v0.2.0, [ADR-004](../../../adr/ADR-004-use-transactional-outbox-with-in-process-relay-for-guaranteed-integration.md) |

**Convenciones del documento.**

- Los requisitos usan la sintaxis EARS en español: "Cuando…", "Mientras…", "Si…, entonces…", "Donde…", siempre con "deberá".
- "El servicio de consentimiento" es el sistema que describe este documento: el bounded context `consent-and-grants` del Identity Provider.
- Un requisito marcado **(bloqueado por OQ-xxx)** no se puede implementar ni verificar hasta resolver esa pregunta abierta (sección 17).
- Los nombres de parámetros, campos y errores del protocolo (`client_id`, `prompt`, `consent_required`, `offline_access`, etc.) se escriben tal como los definen las RFC y OpenID Connect, sin traducir.
- "Página de error" es la página HTML mínima con un mensaje genérico y un identificador de correlación, sin redirigir (mismo criterio que BR-020 de `authorization`).
- "Errores de API" son los cuerpos JSON `{error, error_description}` y los códigos de BR-019 de `authorization`.
- Las pantallas las dibuja `identity-web` ([SPEC de identity-web](../../identity-web/SPEC.md), [ADR-006](../../../adr/ADR-006-serve-identity-ui-apart-from-the-oidc-engine-on-one-origin.md)). Cuando un requisito dice que este contexto muestra una pantalla, una página o un mensaje, entrega por su API el paso o el error y `identity-web` lo muestra.
- Las referencias a otros contextos se escriben como "FR-xxx de `<contexto>`".

## 1. Resumen

El servicio de consentimiento decide si un usuario final debe autorizar expresamente a un cliente antes de que `authorization` emita un código, muestra la pantalla donde el usuario acepta o rechaza los scopes y claims que el cliente pide, y guarda lo aceptado como una **concesión** por usuario y cliente para no volver a preguntar lo mismo. Los clientes propios de Yimall no piden consentimiento. El usuario final puede ver qué aplicaciones tienen acceso a su cuenta y retirarles ese acceso, y el administrador puede consultar y revocar concesiones. Al revocar una concesión se revocan los tokens que ese cliente tenga para ese usuario. Este documento responde la OQ-014 de `authorization` (contrato con `consent-and-grants`).

## 2. Planteamiento del problema

`authorization` valida y recorta la solicitud, y `authentication` identifica al usuario, pero ninguno de los dos decide qué datos acepta compartir el usuario con un cliente de terceros (BR-022 de `authorization`; sección 4 de `authentication`). Sin este contexto:

- `authorization` no puede terminar el flujo: FR-036, FR-038, FR-042 y la parte de consentimiento de FR-040 de `authorization` están bloqueados por su OQ-014, y con ellos su historia US-006;
- un cliente de terceros obtendría datos del usuario (`profile`, `email`) o acceso sin su presencia (`offline_access`) sin que el usuario lo haya aceptado, lo que contradice OpenID Connect Core (secciones 3.1.2.4 y 11) y el tratamiento de datos personales de la Ley 1581 de 2012 que aplica `identity-and-accounts`;
- el usuario no puede retirar el acceso que dio a una aplicación;
- `prompt=none` y `prompt=consent` no tienen quién los resuelva (`consent_required`).

Objetivos de este trabajo:

1. Resolver el contrato con `authorization` para cerrar el flujo de código de autorización.
2. Pedir consentimiento a los clientes de terceros una sola vez por scope y claim, y recordarlo.
3. Permitir al usuario final y al administrador ver y revocar concesiones, con efecto inmediato sobre los tokens.

## 3. Objetivos y métricas de éxito

| Objetivo | Métrica | Meta | Cómo se mide |
| --- | --- | --- | --- |
| Flujo completo con terceros | Flujos `authorization_code` de un cliente tercero que llegan al código tras aceptar el consentimiento | 100 % de los clientes de prueba | Pruebas de extremo a extremo con `authorization` |
| Ningún dato sin consentimiento | Tokens o claims emitidos a un cliente tercero con scopes o claims no aceptados por el usuario | 0 | Pruebas de aceptación de US-001, US-005 y US-003 |
| Consentimiento recordado | Pantallas mostradas a un cliente tercero cuya concesión ya cubre lo pedido, sin `prompt=consent` | 0 | Pruebas de aceptación de US-001 |
| Revocación efectiva | Tokens activos (introspección de `authorization`) de un par usuario–cliente tras confirmarse el aviso de revocación | 0 | Pruebas de aceptación de US-006 y US-007 |

## 4. No objetivos

- Validar la solicitud de autorización, recortar scopes o emitir códigos y tokens: es de `authorization`.
- Autenticar al usuario o mantener su sesión: es de `authentication`.
- Aceptar términos y política de datos del Identity Provider: es de `identity-and-accounts` (sección 10.8 de ese contexto). Su ausencia con `prompt=none` es `interaction_required`, no `consent_required`.
- Definir el catálogo de scopes o los niveles de confianza: es de `client-registry` (BR-021 de ese contexto).
- Traducir las pantallas a otros idiomas: solo español (como `authentication`).
- Consentimiento para `client_credentials`: ese grant no tiene usuario final (OQ-002 de `authorization`).

## 5. Alcance

### Dentro del alcance (MVP)

1. Decisión de consentimiento síncrona para `authorization`, incluidos `prompt=none` y `prompt=consent`.
2. Clientes propios: sin pantalla y sin concesión guardada; se concede todo lo pedido, incluido `offline_access`.
3. Pantalla de consentimiento todo o nada, con scopes y claims, solo lo nuevo, y metadatos del cliente; aceptar o rechazar; vuelta a `authorization` por redirección.
4. `offline_access` para clientes de terceros solo con `prompt=consent` (OpenID Connect Core, sección 11).
5. Concesión persistida por usuario y cliente, sin vencimiento; lo nuevo que se acepta se une a lo anterior.
6. Usuario final: listar y revocar sus concesiones; revocar revoca los tokens del par usuario–cliente.
7. Administrador: consultar concesiones (por `sub`, `client_id` o ambos; páginas de 100) y revocarlas, con `mfa`.
8. Ciclo de vida: cuenta `borrada` → se eliminan sus concesiones; cliente revocado → se revocan; cambio de nivel de confianza → se recortan; cliente suspendido o cuenta desactivada → se conservan.
9. Flujo de dispositivo (RFC 8628) con el mismo contrato (bloqueado por OQ-001).
10. Falla cerrado con 2 segundos de espera; los avisos se reintentan hasta confirmarse.
11. Auditoría inmutable y consulta de auditoría para el administrador; requisitos no funcionales en la línea de `authentication`.

### Fuera del alcance

| Elemento | Propuesta |
| --- | --- |
| Consentimiento parcial: elegir scopes o claims individuales | [PROP-001](proposals/PROP-001-partial-consent.md) |
| Consentimiento por resource-server (RFC 8707) | [PROP-002](proposals/PROP-002-resource-consent.md) |
| Consentimiento de `authorization_details` (RFC 9396, Rich Authorization Requests) | [PROP-003](proposals/PROP-003-rich-authorization-requests.md) |
| Aviso al usuario cuando concede acceso a una aplicación nueva | [PROP-004](proposals/PROP-004-new-grant-notification.md) |
| Vencimiento automático de concesiones | [PROP-005](proposals/PROP-005-grant-expiration.md) |

## 6. Usuarios y actores

| Actor | Descripción | Permisos / capacidades |
| --- | --- | --- |
| Usuario final | Persona con cuenta activa que autoriza a un cliente desde el navegador (glosario de `authorization`). | Aceptar o rechazar el consentimiento de una solicitud pendiente propia; listar y revocar sus propias concesiones. |
| Administrador | Cuenta con rol `admin` que presenta un access token obtenido con `acr` `mfa` (BR-021 de `identity-and-accounts`). | Consultar y revocar concesiones de cualquier usuario o cliente; consultar la auditoría. |
| `authorization` | Contexto que orquesta el flujo (sistema). | Consultar la decisión de consentimiento; leer el resultado de una solicitud pendiente; recibir avisos de revocación de tokens. |
| `authentication` | Contexto dueño de la sesión (sistema). | Responder si la sesión del navegador es válida y de qué `sub` es. |
| `client-registry` | Contexto dueño de los clientes (sistema). | Responder la consulta síncrona del cliente; avisar revocación y cambio de nivel de confianza. |
| `identity-and-accounts` | Contexto dueño de las cuentas (sistema). | Avisar cambios de estado de cuenta; responder si una cuenta está activa y si es administradora con `mfa`. |
| `audit-and-security` | Contexto que guarda la copia central de los eventos de seguridad y emite señales a los clientes (sistema). | Recibir por el `EventBus` los eventos de seguridad de este contexto (FR-054); preguntar qué `client_id` tienen una concesión de un `sub` (FR-055). |
| Páginas de cuenta | Cliente OpenID Connect propio de Yimall (BR-018 de `identity-and-accounts`). | Llamar a la API del usuario final en nombre del usuario. |

## 7. Glosario

| Término | Definición | Ejemplo |
| --- | --- | --- |
| Consentimiento | Decisión explícita del usuario final de permitir a un cliente los scopes y claims que pide. | El usuario acepta que «App Fletes» lea su correo. |
| Concesión | Registro persistido de los scopes y claims que un usuario final aceptó para un cliente de terceros. Hay como máximo una por par (`sub`, `client_id`). | `sub` 7f…, `client_id` app-fletes: `openid profile email`. |
| Decisión de consentimiento | Respuesta síncrona del servicio de consentimiento a `authorization`: `concedido` con scopes y claims, `requerido` o `cliente_no_activo`. | `concedido`: `openid profile`. |
| Resultado de consentimiento | Lo que el usuario decidió en la pantalla para una solicitud pendiente: `aceptado` con scopes y claims, o `rechazado`. | `rechazado`. |
| Pantalla de consentimiento | Página HTML del Identity Provider donde el usuario acepta o rechaza lo que pide un cliente. | — |
| Todo o nada | El usuario solo puede aceptar todo lo mostrado o rechazarlo; no puede elegir partes. | — |
| Consentimiento incremental | Pedir consentimiento solo para los scopes o claims que todavía no están en la concesión. | Concesión `openid profile`; pide `openid profile email` → se muestra solo `email`. |
| Lo pedido | Scopes de la solicitud pendiente ya recortados por `authorization` (BR-009 de `authorization`) más los claims pedidos con el parámetro `claims`, con la exclusión de BR-005. | — |
| Solicitud pendiente | Solicitud de autorización validada que espera el inicio de sesión y el consentimiento; vive 10 minutos (BR-026 de `authorization`). Se identifica con un id opaco. | — |
| Scope | Permiso que pide el cliente. Los scopes base son `openid`, `profile`, `email` y `offline_access` (BR-010 de `authorization`; BR-021 de `client-registry`). | `openid profile` |
| Claim | Dato sobre el usuario que el Identity Provider entrega a un cliente (glosario de `identity-and-accounts`). | `email`, `phone_number` |
| Parámetro `claims` | Parámetro de OpenID Connect para pedir claims concretos para el ID token o userinfo (OpenID Connect Core, sección 5.5). | `{"userinfo":{"phone_number":null}}` |
| `offline_access` | Scope de OpenID Connect que pide un refresh token para acceder sin que el usuario esté presente (OpenID Connect Core, sección 11). | — |
| `prompt` | Parámetro que fuerza (`consent`, `login`, `select_account`, `create`) o evita (`none`) interacción con el usuario (OpenID Connect Core, sección 3.1.2.1). | `prompt=consent` |
| Nivel de confianza | `propio` (cliente de Yimall) o `tercero`; lo define `client-registry` (BR-001 de ese contexto). | — |
| Cliente propio / tercero | Cliente con nivel de confianza `propio` / `tercero`. | Páginas de cuenta (propio). |
| Revocar una concesión | Eliminar la concesión de un par (`sub`, `client_id`), de modo que la siguiente autorización vuelve a pedir consentimiento, y avisar a `authorization` para que revoque los tokens de ese par. | — |
| Recorte por cambio de confianza | Quitar de una concesión los scopes que el cliente ya no tiene registrados tras cambiar su nivel de confianza (FR-082 de `client-registry`). | — |
| Aviso | Mensaje de un contexto a otro que se reintenta hasta que el receptor lo confirma (BR-019 de `identity-and-accounts`). | — |
| Introspección | Consulta a `authorization` sobre si un access token está activo y de quién es (RFC 7662). | — |
| Fallar cerrado | Ante una dependencia que no responde, no conceder, no guardar y no revocar nada. | — |
| `sub` | Identificador del usuario final (UUID v4, nunca se reutiliza; FR-035 de `identity-and-accounts`). | — |
| Transactional Outbox | Patrón en el que el servicio de consentimiento guarda el evento en su propio esquema, en la misma transacción que el cambio, y lo entrega después al menos una vez ([ADR-004](../../../adr/ADR-004-use-transactional-outbox-with-in-process-relay-for-guaranteed-integration.md), Aceptado). | — |
| Consulta de pertenencia | Consulta síncrona de `audit-and-security` de los `client_id` con una concesión para un `sub` (glosario de `audit-and-security`). | — |
| Cabeceras de seguridad comunes | Cabeceras HTTP que toda respuesta del Identity Provider incluye (BR-010 de `audit-and-security`). | `X-Content-Type-Options: nosniff` |

## 8. Supuestos, restricciones y dependencias

- **Supuestos:**
	- `authorization` solo consulta la decisión después de recortar los scopes y de obtener el resultado de `authentication` con un `sub` (sección 9 de `authorization`).
	- Un cliente tercero solo puede tener registrados scopes base (BR-021 de `client-registry`).
- **Restricciones:**
	- Stack del Identity Provider: Rust, Cargo, SeaORM y Postgres ([README](../README.md)).
	- Pantallas de `identity-web`, en español y WCAG 2.2 AA (como `authentication`).
	- Conservación indefinida e inmutable de la auditoría (como los demás contextos).
- **Dependencias** (cada una exige cambios en el otro contexto, listados en la sección 16):
	- `authorization`: consulta la decisión (FR-001), lee el resultado (FR-021), expone la solicitud pendiente para lectura (matriz CRUD de `authorization`) y la introspección (RFC 7662), y recibe avisos para revocar los tokens de un par (`sub`, `client_id`) (FR-035).
	- `authentication`: responde si la sesión del navegador es válida y su `sub` (FR-012).
	- `client-registry`: consulta síncrona del cliente (FR-085 de ese contexto) y avisos de revocación y de cambio de nivel de confianza (FR-040, FR-042).
	- `identity-and-accounts`: avisos de cambio de estado de cuenta (FR-049 de ese contexto), estado de la cuenta y comprobación de administrador con `mfa` (FR-062 y FR-095 de ese contexto).
	- `audit-and-security` ([SPEC de audit-and-security](../audit-and-security/SPEC.md) v0.2.0): recibe por el `EventBus` con Transactional Outbox ([ADR-004](../../../adr/ADR-004-use-transactional-outbox-with-in-process-relay-for-guaranteed-integration.md), Aceptado) los eventos de seguridad de este contexto (FR-054; BR-001 de ese contexto), consulta los `client_id` con concesión de un `sub` (FR-055; BR-015 de ese contexto) y define las cabeceras HTTP de seguridad comunes (FR-056). No exige cambios en `audit-and-security`.

## 9. Visión general de la solución

Flujo de código de autorización con un cliente de terceros:

1. `authorization` valida y recorta la solicitud y obtiene el `sub` de `authentication`.
2. `authorization` consulta la **decisión de consentimiento** con el `sub`, el `client_id`, los scopes recortados, los claims pedidos, si `prompt` incluye `consent` y el id de la solicitud pendiente (FR-001).
3. El servicio de consentimiento consulta el cliente a `client-registry` (FR-044):
	- cliente no activo → `cliente_no_activo` (FR-007);
	- cliente propio → `concedido` con todo lo pedido, sin pantalla (FR-002);
	- cliente tercero con una concesión que cubre lo pedido y sin `prompt=consent` → `concedido` (FR-003);
	- en otro caso → `requerido` (FR-004, FR-005).
4. Si es `requerido` y `prompt=none`, `authorization` redirige con `consent_required` (FR-038 de `authorization`). Si no, redirige el navegador a la pantalla de consentimiento con el id de la solicitud pendiente.
5. La pantalla lee la solicitud pendiente, comprueba la sesión del navegador con `authentication` y muestra el cliente y lo que falta por aceptar (o todo, con `prompt=consent`).
6. El usuario acepta o rechaza. Si acepta, la concesión se amplía. En ambos casos se guarda el resultado ligado al id y el navegador vuelve a `authorization`.
7. `authorization` lee el resultado por el id: `aceptado` → emite el código con los scopes y claims aceptados (FR-042 de `authorization`); `rechazado` → redirige con `access_denied` (FR-040 de `authorization`).

Gestión: las páginas de cuenta (cliente propio) muestran al usuario «Aplicaciones con acceso» con la API del usuario final y le permiten retirar el acceso. El administrador usa la API de administración.

Beneficios: el usuario final controla qué comparte y con quién y no ve la misma pregunta dos veces; los clientes propios no añaden fricción; `authorization` obtiene un contrato simple y síncrono.

### UX/UI

Pantallas de `identity-web`, en español, WCAG 2.2 AA y sin poder embeberse en marcos. Su comportamiento está en la [SPEC de identity-web](../../identity-web/SPEC.md); aquí se listan los datos que necesitan:

- **Pantalla de consentimiento.** Encabezado con `client_name` y `logo_uri` del cliente; enlaces a `client_uri`, `policy_uri` y `tos_uri` si están registrados (RFC 7591, sección 2). Lista de scopes y claims a aceptar, cada uno con su descripción en español. Si hay `offline_access`, se muestra como «acceso cuando no estás presente». Dos acciones: «Permitir» y «Cancelar».
- **Página de error** (convención del documento).
- La sección «Aplicaciones con acceso» la dibujan las páginas de cuenta (`identity-and-accounts`) con la API de FR-026 a FR-030; su diseño no es de este contexto.

## 10. Requisitos funcionales

### 10.1 Decisión de consentimiento

| ID | Requisito | Justificación | Verificación |
| --- | --- | --- | --- |
| FR-001 | Cuando `authorization` consulte la decisión de consentimiento con `sub`, `client_id`, scopes recortados, claims pedidos con el parámetro `claims`, la indicación de si `prompt` incluye `consent` y el id de la solicitud pendiente, el servicio de consentimiento deberá responder exactamente una de estas decisiones: `concedido` con scopes y claims, `requerido` o `cliente_no_activo`. | Contrato síncrono (BR-014); responde la OQ-014 de `authorization`. | prueba |
| FR-002 | Cuando el cliente consultado tenga nivel de confianza `propio`, el servicio de consentimiento deberá responder `concedido` con todos los scopes recortados (incluido `offline_access`) y todos los claims pedidos, aunque `prompt` incluya `consent`, sin guardar concesión. | BR-002. | prueba |
| FR-003 | Mientras el cliente tenga nivel de confianza `tercero`, cuando su concesión para el `sub` contenga todos los scopes y claims de lo pedido y `prompt` no incluya `consent`, el servicio de consentimiento deberá responder `concedido` con lo pedido. | BR-003; consentimiento recordado. | prueba |
| FR-004 | Mientras el cliente tenga nivel de confianza `tercero`, si no existe concesión para el `sub` o le falta algún scope o claim de lo pedido, entonces el servicio de consentimiento deberá responder `requerido`. | BR-004. | prueba |
| FR-005 | Mientras el cliente tenga nivel de confianza `tercero`, cuando `prompt` incluya `consent`, el servicio de consentimiento deberá responder `requerido` aunque la concesión contenga todo lo pedido. | OpenID Connect Core, sección 3.1.2.1 (`prompt=consent`). | prueba |
| FR-006 | Mientras el cliente tenga nivel de confianza `tercero`, si los scopes recortados incluyen `offline_access` y `prompt` no incluye `consent`, entonces el servicio de consentimiento deberá excluir `offline_access` de lo pedido. | BR-005; OpenID Connect Core, sección 11. | prueba |
| FR-007 | Si `client-registry` responde que el cliente no está en estado activo, entonces el servicio de consentimiento deberá responder `cliente_no_activo` sin conceder nada. | BR-008 (cliente suspendido o revocado entre la validación y la decisión). | prueba |
| FR-008 | El servicio de consentimiento no deberá mostrar pantallas ni modificar concesiones al responder la decisión de consentimiento. | La decisión es una consulta; `prompt=none` la usa sin interacción (FR-038 de `authorization`). | prueba |
| FR-009 | Cuando `authorization` consulte la decisión desde el flujo de dispositivo (RFC 8628), el servicio de consentimiento deberá aplicar FR-001 a FR-008 y la pantalla de la sección 10.2 de la misma forma que en el flujo de código. **(bloqueado por OQ-001)** | Usuario, 2026-12-06: mismo contrato. | prueba |

### 10.2 Pantalla de consentimiento

| ID | Requisito | Justificación | Verificación |
| --- | --- | --- | --- |
| FR-010 | Cuando el navegador llegue a la pantalla de consentimiento con un id de solicitud pendiente, el servicio de consentimiento deberá leer de `authorization` el `sub`, el `client_id`, los scopes recortados, los claims pedidos y `prompt` de esa solicitud. | BR-014; la solicitud pendiente es de `authorization` (lectura). | prueba |
| FR-011 | Si la solicitud pendiente no existe, expiró o no tiene todavía un `sub` autenticado, entonces el servicio de consentimiento deberá mostrar la página de error sin guardar nada. | BR-026 de `authorization`. | prueba |
| FR-012 | Si `authentication` responde que el navegador no tiene una sesión válida o que la sesión es de un `sub` distinto del de la solicitud pendiente, entonces el servicio de consentimiento deberá mostrar la página de error sin guardar nada. | Usuario, 2026-12-06: comprobar la sesión además del id. | prueba |
| FR-013 | Cuando el servicio de consentimiento muestre la pantalla, deberá incluir el `client_name` y el `logo_uri` del cliente y los enlaces `client_uri`, `policy_uri` y `tos_uri` que tenga registrados. | RFC 7591, sección 2; el usuario debe saber a quién concede. | prueba |
| FR-014 | Cuando el servicio de consentimiento muestre la pantalla, deberá incluir una descripción en español de cada scope y de cada claim que el usuario debe aceptar. | Consentimiento informado (OpenID Connect Core, sección 3.1.2.4). | inspección |
| FR-015 | Mientras `prompt` no incluya `consent`, el servicio de consentimiento deberá mostrar solo los scopes y claims de lo pedido que no estén en la concesión del usuario para ese cliente. | BR-004. | prueba |
| FR-016 | Mientras `prompt` incluya `consent`, el servicio de consentimiento deberá mostrar todos los scopes y claims de lo pedido, incluido `offline_access` si se pidió. | FR-005; BR-005. | prueba |
| FR-017 | El servicio de consentimiento deberá ofrecer en la pantalla solo dos decisiones: aceptar todo lo mostrado o rechazarlo. | BR-001. | inspección |
| FR-018 | Cuando el usuario acepte, el servicio de consentimiento deberá guardar como concesión del par (`sub`, `client_id`) la unión de la concesión vigente en ese momento y todo lo pedido, con la fecha de la primera concesión y la de la última ampliación. | BR-003, BR-004. | prueba |
| FR-019 | Cuando el usuario acepte, el servicio de consentimiento deberá guardar el resultado `aceptado` con todos los scopes y claims de lo pedido ligado al id de la solicitud pendiente y redirigir el navegador a `authorization` con ese id. | BR-014, BR-015. | prueba |
| FR-020 | Cuando el usuario rechace, el servicio de consentimiento deberá guardar el resultado `rechazado` ligado al id de la solicitud pendiente, sin modificar la concesión existente, y redirigir el navegador a `authorization` con ese id. | BR-004 (rechazar no borra lo anterior); FR-040 de `authorization`. | prueba |
| FR-021 | Cuando `authorization` lea el resultado por id de solicitud pendiente, el servicio de consentimiento deberá devolver `aceptado` con scopes y claims, `rechazado` o `sin_decisión`, tantas veces como se lea, mientras la solicitud pendiente no haya expirado. | BR-015. | prueba |
| FR-053 | Si `authorization` lee el resultado de una solicitud pendiente expirada o inexistente, entonces el servicio de consentimiento deberá responder `no_encontrado`. | BR-015; `authorization` muestra su página de error (FR-119 de `authorization`). | prueba |
| FR-022 | Si `client-registry` responde que el cliente no está activo al mostrar la pantalla o al recibir la decisión, entonces el servicio de consentimiento deberá mostrar la página de error sin guardar concesión ni resultado. | BR-008. | prueba |
| FR-023 | Si llega una decisión para una solicitud pendiente que ya tiene resultado, entonces el servicio de consentimiento deberá conservar el primer resultado, no modificar la concesión y redirigir el navegador a `authorization` con el mismo id. | BR-015 (Usuario, 2026-12-06: prevalece la primera). | prueba |

### 10.3 Concesiones

| ID | Requisito | Justificación | Verificación |
| --- | --- | --- | --- |
| FR-024 | El servicio de consentimiento deberá guardar como máximo una concesión por par (`sub`, `client_id`) y solo para clientes de nivel `tercero`. | BR-002, BR-003. | prueba |
| FR-025 | El servicio de consentimiento no deberá eliminar ni reducir una concesión por el paso del tiempo. | BR-003 (sin vencimiento). | prueba |

### 10.4 API del usuario final

| ID | Requisito | Justificación | Verificación |
| --- | --- | --- | --- |
| FR-026 | Cuando un usuario presente un access token que la introspección de `authorization` declare activo, de una cuenta activa en `identity-and-accounts`, y pida listar sus concesiones, el servicio de consentimiento deberá devolver las concesiones de ese `sub` en páginas de 100, ordenadas por fecha de la última ampliación de la más reciente a la más antigua, cada una con `client_id`, `client_name`, `logo_uri`, scopes, claims, fecha de la primera concesión y fecha de la última ampliación. | BR-012. | prueba |
| FR-027 | Si el access token falta, la introspección lo declara inactivo o su cuenta no está activa, entonces la API del usuario final deberá responder con código 401 y el error `unauthenticated` sin ejecutar la operación. | BR-012; errores de API. | prueba |
| FR-028 | Cuando un usuario con access token válido según FR-026 pida revocar su concesión para un `client_id`, el servicio de consentimiento deberá revocar esa concesión (FR-035) y responder con código 204. | BR-006. | prueba |
| FR-029 | Si el usuario pide revocar una concesión que no existe para su `sub` y ese `client_id`, entonces la API del usuario final deberá responder con código 404 y el error `not_found`. | Errores de API. | prueba |
| FR-030 | La API del usuario final deberá operar solo sobre las concesiones del `sub` del access token presentado. | BR-012. | prueba |
| FR-057 | Si el access token presentado a la API del usuario final se emitió para un cliente que no es `propio`, entonces el servicio de consentimiento deberá responder con código 403 y el error `forbidden` sin ejecutar la operación. | BR-012; Usuario, 2027-01-01. | prueba |

### 10.5 API de administración

| ID | Requisito | Justificación | Verificación |
| --- | --- | --- | --- |
| FR-031 | Cuando el administrador consulte concesiones con un filtro por `sub`, por `client_id` o por ambos, el servicio de consentimiento deberá devolver las concesiones que cumplan todos los filtros enviados, en páginas de 100, ordenadas por fecha de la última ampliación de la más reciente a la más antigua, con los campos de FR-026 más el `sub`. | Usuario, 2026-12-06. | prueba |
| FR-032 | Si el administrador consulta concesiones sin `sub` ni `client_id`, entonces la API de administración deberá responder con código 400 y el error `invalid_request`. | Usuario, 2026-12-06. | prueba |
| FR-033 | Cuando el administrador pida revocar la concesión de un par (`sub`, `client_id`), el servicio de consentimiento deberá revocarla (FR-035) y responder con código 204, o con código 404 y el error `not_found` si no existe. | BR-006. | prueba |
| FR-034 | Si el access token de una petición a la API de administración no es de una cuenta administradora activa con `acr` `mfa` según `identity-and-accounts`, entonces el servicio de consentimiento deberá responder con 401 `unauthenticated`, con 401 `insufficient_user_authentication` y `WWW-Authenticate` con `acr_values="mfa"` si solo falta `mfa`, o con 403 `forbidden` si la cuenta no es administradora, sin ejecutar la operación. | BR-013; FR-062 y FR-095 de `identity-and-accounts`; RFC 9470, sección 3. | prueba |

### 10.6 Revocación y tokens

| ID | Requisito | Justificación | Verificación |
| --- | --- | --- | --- |
| FR-035 | Cuando se revoque una concesión por el usuario, por el administrador o por la revocación del cliente, el servicio de consentimiento deberá eliminar la concesión y avisar a `authorization` con el `sub`, el `client_id` y la causa para que revoque todos los access tokens y familias de refresh tokens de ese par. | BR-006. | prueba |
| FR-036 | Si `authorization` no confirma un aviso de revocación, entonces el servicio de consentimiento deberá reintentarlo a 1 segundo y duplicar el intervalo hasta un máximo de 5 minutos, sin límite de intentos, hasta que lo confirme. | BR-011; mismo criterio que FR-050 de `identity-and-accounts`. | prueba |
| FR-037 | Cuando una concesión se haya revocado, el servicio de consentimiento deberá responder `requerido` en la siguiente decisión de ese par mientras el cliente siga siendo `tercero`. | Consecuencia de BR-006 (la concesión ya no existe). | prueba |

### 10.7 Ciclo de vida de cuentas y clientes

| ID | Requisito | Justificación | Verificación |
| --- | --- | --- | --- |
| FR-038 | Cuando `identity-and-accounts` avise que una cuenta pasó a `borrada`, el servicio de consentimiento deberá eliminar todas las concesiones de ese `sub` y confirmar el aviso. | BR-007. `authorization` ya revoca los tokens por la baja (FR-107 de `authorization`). | prueba |
| FR-039 | Cuando `identity-and-accounts` avise que una cuenta pasó a `desactivada` o `en borrado`, el servicio de consentimiento deberá confirmar el aviso sin modificar sus concesiones. | BR-007. | prueba |
| FR-040 | Cuando `client-registry` avise que un cliente pasó a revocado, el servicio de consentimiento deberá revocar todas las concesiones de ese cliente (FR-035) y confirmar el aviso. | BR-008. | prueba |
| FR-041 | Mientras un cliente esté suspendido, el servicio de consentimiento deberá conservar sus concesiones sin modificarlas. | BR-008. | prueba |
| FR-042 | Cuando `client-registry` avise que un cliente cambió de nivel de confianza, el servicio de consentimiento deberá quitar de cada concesión de ese cliente los scopes que el cliente ya no tenga registrados, sin modificar sus claims, y confirmar el aviso. | BR-008; FR-082 de `client-registry`. | prueba |
| FR-051 | Cuando `client-registry` avise que un cliente pasó a nivel `propio`, el servicio de consentimiento deberá conservar sus concesiones sin modificarlas y confirmar el aviso. | BR-008 (no se usan mientras sea propio, FR-002; vuelven a valer si baja a `tercero`). | prueba |
| FR-052 | Si el recorte de FR-042 deja una concesión sin scopes, entonces el servicio de consentimiento deberá eliminarla. | BR-008. | prueba |
| FR-043 | Cuando llegue un aviso repetido que ya se aplicó, el servicio de consentimiento deberá confirmarlo sin volver a aplicarlo. | Los avisos se reintentan hasta confirmarse (BR-011). | prueba |
| FR-044 | Cuando el servicio de consentimiento responda una decisión, muestre la pantalla o reciba una decisión del usuario, deberá consultar el cliente a `client-registry` en ese momento. | BR-008; FR-085 y BR-019 de `client-registry`. | prueba |

### 10.8 Dependencias que no responden

| ID | Requisito | Justificación | Verificación |
| --- | --- | --- | --- |
| FR-045 | Si `authorization`, `authentication` o `client-registry` no responden en 2 segundos al mostrar la pantalla o al recibir la decisión del usuario, entonces el servicio de consentimiento deberá mostrar la página de error sin guardar concesión ni resultado. | BR-011. | prueba |
| FR-046 | Si `client-registry` no responde en 2 segundos al atender una decisión de consentimiento, entonces el servicio de consentimiento deberá responder a `authorization` con el error `temporarily_unavailable` sin conceder nada. | BR-011; `authorization` falla cerrado (FR-121 de `authorization`). | prueba |
| FR-047 | Si la introspección de `authorization` o `identity-and-accounts` no responden en 2 segundos al validar el access token o la cuenta en la API del usuario final o en la de administración, entonces el servicio de consentimiento deberá responder con código 503 y el error `temporarily_unavailable` sin ejecutar la operación. | BR-011. | prueba |

### 10.9 Auditoría

| ID | Requisito | Justificación | Verificación |
| --- | --- | --- | --- |
| FR-048 | Cuando se otorgue una concesión nueva, se amplíe una concesión, el usuario rechace el consentimiento, se revoque una concesión, se recorte una concesión por cambio de confianza, se eliminen concesiones por cuenta borrada o el administrador consulte concesiones o la auditoría, el servicio de consentimiento deberá guardar un evento de auditoría. | BR-016. | prueba |
| FR-049 | El servicio de consentimiento deberá guardar en cada evento de auditoría el tipo, el `sub`, el `client_id`, los scopes y claims afectados, la causa (usuario, administrador, cliente revocado, cuenta borrada o recorte por cambio de confianza, cuando aplique), el actor, la IP, el user agent y el instante. | BR-016; formato de FR-085 de `authentication`. | prueba |
| FR-050 | Cuando el administrador consulte la auditoría con filtros por `sub`, por tipo de evento y por rango de fechas, el servicio de consentimiento deberá devolver los eventos que cumplan los filtros en páginas de 100. | BR-016; mismo criterio que FR-087 de `authentication`. | prueba |

### 10.10 Integración con `audit-and-security`

| ID | Requisito | Justificación | Verificación |
| --- | --- | --- | --- |
| FR-054 | Cuando el servicio de consentimiento guarde un evento de auditoría de revocación de una concesión, de recorte por cambio de confianza o de eliminación de concesiones por cuenta borrada, deberá publicarlo en el `EventBus` con Transactional Outbox, en la misma transacción que la auditoría local y con un identificador del evento de origen único. | BR-017; BR-001, BR-002 y FR-001 de `audit-and-security` (Usuario, 2026-12-07 (SPEC de audit-and-security v0.2.0)); [ADR-004](../../../adr/ADR-004-use-transactional-outbox-with-in-process-relay-for-guaranteed-integration.md) (Aceptado). | prueba |
| FR-055 | Cuando `audit-and-security` consulte los `client_id` con una concesión de un `sub`, el servicio de consentimiento deberá devolver en ese momento el `client_id` de cada concesión vigente de ese `sub`. | BR-018; consulta de pertenencia de BR-015 de `audit-and-security` (Usuario, 2026-12-07 (SPEC de audit-and-security v0.2.0)). | prueba |
| FR-056 | El servicio de consentimiento deberá incluir en todas sus respuestas HTTP, incluidas las pantallas, las cabeceras de seguridad comunes de FR-030 a FR-035 de `audit-and-security`. | BR-019; BR-010 de `audit-and-security` (Usuario, 2026-12-07 (SPEC de audit-and-security v0.2.0)); NFR-008 ya cumple FR-033 de ese contexto en las pantallas. | prueba |

### 10.11 API para `identity-web`

| ID | Requisito | Justificación | Verificación |
| --- | --- | --- | --- |
| FR-058 | Cuando `identity-web` pida una solicitud pendiente, el servicio de consentimiento deberá aplicar FR-010 a FR-016 y FR-022 y responder en JSON con los datos del cliente, las descripciones de lo que falta aceptar y el `sub` mostrado, o con la dirección de retorno si ya hay un resultado. | BR-014, BR-020; derivado de ADR-006, aprobado por el usuario el 2027-01-01. | prueba |
| FR-059 | Cuando `identity-web` envíe la decisión con el `sub` mostrado, el servicio de consentimiento deberá aplicar FR-018 a FR-020, FR-022 y FR-023 y responder con la dirección de retorno a `authorization`. | BR-014, BR-020; derivado de ADR-006, aprobado por el usuario el 2027-01-01. | prueba |
| FR-060 | Si la solicitud no se puede mostrar o decidir, entonces el servicio de consentimiento deberá responder el mismo error de API para toda causa, salvo una dependencia que no responde (503 `temporarily_unavailable`), y registrar la causa en su log. | No revelar sesiones ni clientes; FR-011, FR-012, FR-022, FR-045; derivado de ADR-006, aprobado por el usuario el 2027-01-01. | prueba |
| FR-061 | Cuando el responsable apruebe el retiro de las pantallas HTML (FR-065 de `identity-web`), el servicio de consentimiento deberá dejar de servirlas y conservar solo sus API. | derivado de ADR-006, aprobado por el usuario el 2027-01-01. | inspección |

## 11. Reglas de negocio y flujos

### Reglas de negocio

| ID | Regla | Aplica a | Fuente |
| --- | --- | --- | --- |
| BR-001 | El consentimiento es todo o nada: el usuario acepta todo lo mostrado o lo rechaza. | FR-017 | Usuario, 2026-12-06 |
| BR-002 | Los clientes de nivel `propio` no piden consentimiento ni guardan concesión: se concede todo lo pedido, incluido `offline_access` (ser cliente propio es la condición que permite el acceso offline de OpenID Connect Core, sección 11), aunque venga `prompt=consent`. | FR-002, FR-024 | Usuario, 2026-12-06 |
| BR-003 | Lo aceptado se guarda como una concesión por par (`sub`, `client_id`) que no vence; dura hasta que se revoque o se elimine por BR-007 o BR-008. | FR-003, FR-018, FR-024, FR-025 | Usuario, 2026-12-06 |
| BR-004 | Consentimiento incremental: sin `prompt=consent` solo se muestra lo que falta en la concesión; aceptar une lo mostrado con lo anterior; rechazar no borra lo anterior. | FR-004, FR-015, FR-018, FR-020 | Usuario, 2026-12-06 |
| BR-005 | Para clientes `tercero`, `offline_access` solo se puede conceder con `prompt=consent`; sin él se excluye de lo pedido (OpenID Connect Core, sección 11). | FR-006, FR-016 | Usuario, 2026-12-06 |
| BR-006 | Revocar una concesión revoca todos los access tokens y familias de refresh tokens del par (`sub`, `client_id`) mediante un aviso a `authorization`. | FR-028, FR-033, FR-035, FR-037 | Usuario, 2026-12-06 |
| BR-007 | Una cuenta `borrada` pierde todas sus concesiones; mientras está `desactivada` o `en borrado` se conservan (no se usan porque `authorization` rechaza la cuenta). | FR-038, FR-039 | Usuario, 2026-12-06 |
| BR-008 | Un cliente revocado pierde todas sus concesiones; uno suspendido las conserva; un cambio de nivel de confianza las recorta a los scopes registrados vigentes, sin tocar los claims, y elimina las que queden sin scopes; pasar a `propio` las conserva. Un cliente no activo no recibe consentimiento. | FR-007, FR-022, FR-040 a FR-042, FR-044, FR-051, FR-052 | Usuario, 2026-12-06 |
| BR-009 | El parámetro `resource` (RFC 8707) no forma parte del consentimiento ni de la concesión; lo valida `authorization`. | FR-001 | Usuario, 2026-12-06 |
| BR-010 | Los claims pedidos con el parámetro `claims` se muestran, se aceptan y se guardan igual que los scopes; un claim que no está en la concesión cuenta como nuevo. | FR-001, FR-003, FR-004, FR-015 | Usuario, 2026-12-06 |
| BR-011 | El servicio de consentimiento falla cerrado: espera 2 segundos a cada dependencia y, si no responde, no concede, no guarda y no revoca. Los avisos que envía se reintentan hasta confirmarse. | FR-036, FR-045 a FR-047 | Usuario, 2026-12-06 |
| BR-012 | El usuario final solo ve y revoca sus propias concesiones, con un access token activo según la introspección de `authorization` (RFC 7662) y una cuenta activa. El token debe haberse emitido para un cliente `propio`: una aplicación de terceros no ve ni retira los accesos del usuario. No se exige un scope concreto. | FR-026 a FR-030, FR-057 | Usuario, 2026-12-06; Usuario, 2027-01-01 |
| BR-013 | La API de administración exige una cuenta administradora activa con `acr` `mfa` (BR-021 de `identity-and-accounts`; RFC 9470) y usa los errores de BR-019 de `authorization`. | FR-031 a FR-034 | Usuario, 2026-12-06 |
| BR-014 | Contrato con `authorization`: (1) consulta síncrona de la decisión; (2) si es `requerido` y no hay `prompt=none`, `authorization` redirige el navegador a la pantalla con el id opaco de la solicitud pendiente (mismo patrón que BR-019 de `authentication`); (3) la pantalla redirige de vuelta a `authorization` con el id; (4) `authorization` lee el resultado por el id. | FR-001, FR-010, FR-019 a FR-021 | Usuario, 2026-12-06 (responde la OQ-014 de `authorization`) |
| BR-015 | El resultado de consentimiento está ligado al id de la solicitud pendiente, se puede leer varias veces hasta que la solicitud expire (10 minutos, BR-026 de `authorization`) y la primera decisión del usuario es definitiva. Una solicitud expirada o inexistente no tiene resultado (`no_encontrado`). | FR-019 a FR-021, FR-023, FR-053 | Usuario, 2026-12-06 |
| BR-016 | La auditoría registra otorgamientos, ampliaciones, rechazos, revocaciones (con causa), recortes, eliminaciones por cuenta borrada y consultas del administrador; se conserva indefinidamente y es inmutable. | FR-048 a FR-050, NFR-009 | Usuario, 2026-12-06 |
| BR-017 | Los eventos de auditoría de revocación de una concesión, de recorte por cambio de confianza y de eliminación de concesiones por cuenta borrada se publican además en el `EventBus` con Transactional Outbox ([ADR-004](../../../adr/ADR-004-use-transactional-outbox-with-in-process-relay-for-guaranteed-integration.md), Aceptado): se guardan en el esquema propio en la misma transacción que la auditoría local, con un identificador del evento de origen único, y se entregan al menos una vez. La auditoría local sigue siendo la fuente de verdad. Los avisos a `authorization` de BR-011 no cambian. | FR-054 | Usuario, 2026-12-07 (SPEC de audit-and-security v0.2.0); BR-001 y BR-002 de `audit-and-security` |
| BR-018 | Consulta de pertenencia: `audit-and-security` pregunta de forma síncrona qué `client_id` tienen una concesión vigente para un `sub`, para calcular los destinatarios de sus señales. | FR-055 | Usuario, 2026-12-07 (SPEC de audit-and-security v0.2.0); BR-015 de `audit-and-security` |
| BR-019 | Todas las respuestas HTTP del servicio de consentimiento, incluidas las pantallas, incluyen las cabeceras de seguridad comunes de BR-010 de `audit-and-security`; una pantalla puede endurecer su `Content-Security-Policy`, nunca relajarla. NFR-008 se conserva. | FR-056 | Usuario, 2026-12-07 (SPEC de audit-and-security v0.2.0); BR-010 de `audit-and-security` |
| BR-020 | La pantalla de consentimiento la sirve `identity-web` en el mismo origen y requiere JavaScript. Este contexto entrega los datos y recibe la decisión por una API JSON que usa la sesión del navegador, no un access token. | FR-058 a FR-061 | Usuario, 2027-01-01 (ADR-006) |

### Flujos

Decisión y pantalla de consentimiento (flujo de código):

```mermaid
sequenceDiagram
    participant B as Navegador
    participant AZ as authorization
    participant CG as consent-and-grants
    participant CR as client-registry
    participant AU as authentication
    AZ->>CG: Decisión (sub, client_id, scopes, claims, prompt=consent?, id) (FR-001)
    CG->>CR: Consulta del cliente (FR-044)
    CR-->>CG: Estado, nivel de confianza, metadatos
    alt Cliente no activo
        CG-->>AZ: cliente_no_activo (FR-007)
    else Propio, o tercero cubierto sin prompt=consent
        CG-->>AZ: concedido(scopes, claims) (FR-002, FR-003)
    else Tercero sin cubrir o con prompt=consent
        CG-->>AZ: requerido (FR-004, FR-005)
        alt prompt=none
            AZ-->>B: Redirigir con consent_required (FR-038 de authorization)
        else Interactivo
            AZ-->>B: Redirigir a la pantalla con id
            B->>CG: Pantalla de consentimiento (id)
            CG->>AZ: Leer solicitud pendiente (FR-010)
            CG->>AU: ¿Sesión válida y su sub? (FR-012)
            CG->>CR: Consulta del cliente (FR-044)
            CG-->>B: Cliente y lo que falta por aceptar (FR-013 a FR-016)
            B->>CG: Permitir / Cancelar
            CG->>CG: Unir concesión si acepta (FR-018); guardar resultado (FR-019, FR-020)
            CG-->>B: Redirigir a authorization con id
            B->>AZ: Continuar (id)
            AZ->>CG: Leer resultado (FR-021)
            CG-->>AZ: aceptado(scopes, claims) / rechazado
        end
    end
```

Decisión para un cliente tercero:

```mermaid
flowchart TD
    A[Decisión pedida] --> B{Cliente activo?}
    B -->|No| X[cliente_no_activo]
    B -->|Sí| C{Nivel propio?}
    C -->|Sí| D[concedido: todo lo pedido]
    C -->|No| E{offline_access sin prompt=consent?}
    E -->|Sí| F[Excluir offline_access]
    E -->|No| G{prompt=consent?}
    F --> G
    G -->|Sí| R[requerido]
    G -->|No| H{Concesión contiene todo lo pedido?}
    H -->|Sí| I[concedido: lo pedido]
    H -->|No| R
```

Ciclo de vida de una concesión:

```mermaid
stateDiagram-v2
    [*] --> Vigente: El usuario acepta por primera vez (FR-018)
    Vigente --> Vigente: Ampliación al aceptar lo nuevo (FR-018)
    Vigente --> Vigente: Recorte por cambio de confianza (FR-042)
    Vigente --> Vigente: Rechazo, cliente suspendido, cuenta desactivada o en borrado (sin cambios)
    Vigente --> [*]: Revocada por usuario, administrador o cliente revocado (FR-035, FR-040)
    Vigente --> [*]: Eliminada por cuenta borrada (FR-038)
```

Revocación de una concesión:

```mermaid
sequenceDiagram
    participant U as Usuario / Administrador / client-registry
    participant CG as consent-and-grants
    participant AZ as authorization
    U->>CG: Revocar (sub, client_id) o aviso de cliente revocado
    CG->>CG: Eliminar concesión; evento de auditoría (FR-035, FR-048)
    CG->>AZ: Aviso: revocar tokens de (sub, client_id) con causa
    alt Sin confirmación
        CG->>AZ: Reintento 1 s, 2 s, 4 s… máx. 5 min (FR-036)
    end
    AZ-->>CG: Confirmado
```

### Matriz CRUD

| Entidad | Usuario final | Administrador | `authorization` | `client-registry` | `identity-and-accounts` |
| --- | --- | --- | --- | --- | --- |
| Concesión | C U (al aceptar en la pantalla), R D (las suyas) | R D | — | U D (por aviso: recorte o revocación) | D (por aviso de cuenta borrada) |
| Resultado de consentimiento | C (al decidir en la pantalla) | — | R | — | — |
| Evento de auditoría | — | R | — | — | — |
| Solicitud pendiente (de `authorization`) | — | — | CRUD (dueño) | — | — |

El servicio de consentimiento solo lee la solicitud pendiente.

## 12. Datos

| Entidad | Campo | Tipo | Obligatorio | Validación | Notas |
| --- | --- | --- | --- | --- | --- |
| Concesión | `sub` | UUID v4 | sí | Cuenta existente | Con `client_id`, clave única (FR-024). |
| Concesión | `client_id` | texto | sí | Cliente de nivel `tercero` al crearla | — |
| Concesión | scopes | conjunto de textos | sí | Scopes recortados por `authorization` | Nunca vacío al crearla. |
| Concesión | claims | conjunto de textos | no | Nombres de claim pedidos con `claims` | BR-010. |
| Concesión | fecha de la primera concesión | instante UTC | sí | — | — |
| Concesión | fecha de la última ampliación | instante UTC | sí | ≥ fecha de la primera concesión | Igual a la primera hasta que se amplíe. |
| Resultado de consentimiento | id de la solicitud pendiente | texto opaco | sí | Generado por `authorization` (≥ 128 bits) | Caduca con la solicitud (10 min). |
| Resultado de consentimiento | decisión | `aceptado` \| `rechazado` | sí | — | Primera decisión definitiva (BR-015). |
| Resultado de consentimiento | scopes y claims aceptados | conjuntos de textos | sí si `aceptado` | Igual a lo pedido | — |
| Evento de auditoría | tipo, `sub`, `client_id`, scopes, claims, causa, actor, IP, user agent, instante | — | sí (causa solo si aplica) | — | FR-049. |

- **Retención y privacidad:** las concesiones se guardan sin vencimiento (BR-003) y se eliminan al revocarse o cuando la cuenta pasa a `borrada` (BR-007), en línea con la Ley 1581 de 2012 que aplica `identity-and-accounts`. Los resultados de consentimiento se descartan cuando expira su solicitud pendiente. Los eventos de auditoría se conservan indefinidamente y no se modifican (NFR-009); guardan el `sub` (seudónimo), no datos del perfil. Valores de access tokens, cookies de sesión e ids de solicitud pendiente no se registran (NFR-010).

## 13. Casos límite y manejo de errores

| Categoría | Caso | Comportamiento esperado | Requisito |
| --- | --- | --- | --- |
| Nulo / vacío | La solicitud no pide claims | Solo se evalúan scopes | FR-001 |
| Nulo / vacío | Tras excluir `offline_access` no queda nada nuevo por aceptar | Se responde `concedido` si la concesión cubre el resto | FR-003, FR-006 |
| Nulo / vacío | La pantalla llega sin id o con un id desconocido | Página de error | FR-011 |
| Nulo / vacío | El cliente no tiene `logo_uri`, `policy_uri` o `tos_uri` | Se omiten esos elementos | FR-013 |
| Duplicados / idempotencia | El usuario envía la decisión dos veces o desde dos pestañas | Prevalece la primera; mismo redirect | FR-023 |
| Duplicados / idempotencia | Aviso repetido de cuenta borrada o cliente revocado | Se confirma sin reaplicar | FR-043 |
| Duplicados / idempotencia | `authorization` lee el resultado varias veces | Mismo resultado hasta que expire la solicitud | FR-021 |
| Concurrencia | Dos solicitudes del mismo par aceptan a la vez cosas distintas | La concesión queda con la unión de ambas | FR-018 |
| Concurrencia | El usuario revoca mientras otra solicitud del mismo par está en la pantalla | Si después acepta, se crea una concesión nueva con todo lo pedido | FR-018, FR-035 |
| Concurrencia | El cliente se suspende entre la decisión y la pantalla | Página de error sin guardar | FR-022 |
| Permisos / visibilidad | El navegador no tiene sesión o es de otro `sub` | Página de error | FR-012 |
| Permisos / visibilidad | Un usuario intenta revocar la concesión de otro usuario | Solo opera sobre su `sub`: 404 `not_found` | FR-029, FR-030 |
| Permisos / visibilidad | Administrador sin `mfa` | 401 `insufficient_user_authentication` | FR-034 |
| Límites | El usuario vuelve a `authorization` después de 10 minutos | `authorization` muestra su página de error (FR-119 de `authorization`) | FR-021 |
| Límites | Consulta de administración sin filtros | 400 `invalid_request` | FR-032 |
| Límites | Cliente de nivel `propio` con `prompt=consent` | `concedido` sin pantalla | FR-002 |
| Límites | Cliente `tercero` pide `offline_access` sin `prompt=consent` | Se excluye `offline_access`; sin refresh token (BR-007 de `authorization`) | FR-006 |
| Fallo externo | `client-registry` no responde en la decisión | `temporarily_unavailable` a `authorization`, que falla cerrado | FR-046 |
| Fallo externo | `authorization`, `authentication` o `client-registry` no responden en la pantalla | Página de error sin guardar | FR-045 |
| Fallo externo | `authorization` no confirma un aviso de revocación | Reintentos hasta 5 min de intervalo, sin límite | FR-036 |
| Fallo externo | Introspección o `identity-and-accounts` no responden en las API | 503 `temporarily_unavailable` | FR-047 |
| Fallo externo | El servicio de consentimiento no responde a `authorization` | `authorization` falla cerrado (BR-027 y FR-121 de `authorization`) | — |
| Nulo / vacío | Consulta de pertenencia de un `sub` sin concesiones | Lista vacía de `client_id` | FR-055 |
| Fallo externo | El proceso termina después de confirmar la transacción y antes de entregar el evento a `audit-and-security` | El evento queda en el outbox del esquema propio y se entrega después, al menos una vez | FR-054 |

## 14. Requisitos no funcionales

| ID | Categoría | Requisito | Medida / umbral | Verificación |
| --- | --- | --- | --- | --- |
| NFR-001 | rendimiento | El servicio de consentimiento deberá responder la decisión de consentimiento a tiempo. | p95 ≤ 50 ms a 50 solicitudes/s, medido en el servidor | prueba |
| NFR-002 | rendimiento | El servicio de consentimiento deberá responder la pantalla de consentimiento y la recepción de la decisión a tiempo. | p95 ≤ 200 ms a 50 solicitudes/s, medido en el servidor | prueba |
| NFR-003 | disponibilidad | El servicio de consentimiento deberá estar disponible. | 99,9 % mensual | análisis |
| NFR-004 | seguridad | El servicio de consentimiento deberá atender solo por TLS. | 0 respuestas por HTTP sin TLS | prueba |
| NFR-005 | accesibilidad | removido (trasladado a NFR-001 de `identity-web`, v0.5.0) | — | — |
| NFR-006 | internacionalización | Las descripciones de scopes y claims y los textos que entregue la API deberán estar en español. | 100 % de textos en español | inspección |
| NFR-007 | seguridad | La API de la decisión deberá exigir el `Origin` del emisor y un token CSRF válido. La CSP de la pantalla es la NFR-003 de `identity-web`. | 100 % de las decisiones sin ellos rechazadas | prueba |
| NFR-008 | seguridad | removido (trasladado a NFR-003 de `identity-web`, v0.5.0; las respuestas de este contexto conservan `frame-ancestors 'none'` por FR-056) | — | — |
| NFR-009 | observabilidad | Los eventos de auditoría deberán conservarse indefinidamente y ser inmutables. | 0 eventos borrados o modificados; sin política de expiración | inspección |
| NFR-010 | privacidad | Los valores de access tokens, cookies de sesión e ids de solicitud pendiente no deberán aparecer en logs ni en la auditoría. | 0 apariciones en una búsqueda sobre logs y auditoría de las pruebas | inspección |

## 15. Interfaces y recursos externos

| Interfaz / recurso | Propósito | Enlace / contrato |
| --- | --- | --- |
| Decisión de consentimiento (entrada desde `authorization`) | Consulta síncrona: `concedido` / `requerido` / `cliente_no_activo` / `temporarily_unavailable` | FR-001 a FR-009, FR-046; BR-014 |
| Pantalla de consentimiento (navegador) | Aceptar o rechazar; vuelta a `authorization` con el id | FR-010 a FR-023; OpenID Connect Core, sección 3.1.2.4 |
| Resultado de consentimiento (lectura desde `authorization`) | `aceptado` / `rechazado` / `sin_decisión` / `no_encontrado` por id | FR-021, FR-053; BR-015 |
| API del usuario final | Listar y revocar concesiones propias | FR-026 a FR-030; RFC 6750 (Bearer) |
| API para `identity-web` (navegador) | Leer una solicitud pendiente y decidir | FR-058 a FR-061; [SPEC de identity-web](../../identity-web/SPEC.md) |
| API de administración | Consultar y revocar concesiones; consultar auditoría | FR-031 a FR-034, FR-050; BR-019 de `authorization`; RFC 9470 |
| `authorization` (salida) | Leer la solicitud pendiente; introspección; aviso de revocación de tokens de un par (`sub`, `client_id`) con causa | FR-010, FR-026, FR-035, FR-036; RFC 7662; cambios en la sección 16 |
| `authentication` (salida) | ¿Sesión válida del navegador y su `sub`? | FR-012; cambio en la sección 16 |
| `client-registry` | Consulta síncrona del cliente (estado, nivel, metadatos, scopes registrados); avisos de revocación y cambio de confianza | FR-085 de `client-registry`; FR-040 a FR-042, FR-044 |
| `identity-and-accounts` | Avisos de estado de cuenta; cuenta activa; administrador con `mfa` | FR-049, FR-050, FR-062 y FR-095 de `identity-and-accounts` |
| `EventBus` (salida, Transactional Outbox) | Eventos de seguridad para `audit-and-security` | FR-054; [ADR-004](../../../adr/ADR-004-use-transactional-outbox-with-in-process-relay-for-guaranteed-integration.md) (Aceptado); BR-001 de [audit-and-security](../audit-and-security/SPEC.md) |
| Consulta de pertenencia (entrada síncrona) | `client_id` con concesión de un `sub` | FR-055; BR-015 de `audit-and-security` |
| Cabeceras de seguridad comunes | Cabeceras de toda respuesta HTTP | FR-056; FR-030 a FR-035 de `audit-and-security` |

Normas de referencia para este contexto:

| Norma | Sección | Uso en este documento |
| --- | --- | --- |
| [RFC 6749](https://www.rfc-editor.org/rfc/rfc6749) | 3.3 (scope); 4.1.1 y 4.1.2.1 (el servidor obtiene la autorización del propietario; `access_denied`); 10.12 (CSRF); 10.13 (clickjacking) | FR-001, FR-020, NFR-007, NFR-008 |
| [OpenID Connect Core 1.0](https://openid.net/specs/openid-connect-core-1_0.html) | 3.1.2.1 (`prompt=none`, `prompt=consent`); 3.1.2.4 (el servidor obtiene el consentimiento); 3.1.2.6 (`consent_required`, `interaction_required`); 5.4 (claims por scope); 5.5 (parámetro `claims`); 11 (`offline_access`) | FR-001 a FR-006, FR-014 a FR-016, BR-005, BR-010 |
| [RFC 7591](https://www.rfc-editor.org/rfc/rfc7591) y [OpenID Connect Dynamic Client Registration 1.0](https://openid.net/specs/openid-connect-registration-1_0.html) | 2 (`client_name`, `logo_uri`, `client_uri`, `policy_uri`, `tos_uri`) | FR-013 |
| [RFC 7662](https://www.rfc-editor.org/rfc/rfc7662) | 2 (introspección) | FR-026, FR-027 |
| [RFC 6750](https://www.rfc-editor.org/rfc/rfc6750) | 2.1 (Bearer en la cabecera `Authorization`) | FR-026 a FR-034 |
| [RFC 9470](https://www.rfc-editor.org/rfc/rfc9470) | 3 (`insufficient_user_authentication`) | FR-034 |
| [RFC 8628](https://www.rfc-editor.org/rfc/rfc8628) | 3.3 (interacción del usuario en el flujo de dispositivo) | FR-009 (bloqueado por OQ-001) |
| [RFC 8707](https://www.rfc-editor.org/rfc/rfc8707) | 2 (`resource`) | BR-009; PROP-002 |
| [RFC 9396](https://www.rfc-editor.org/rfc/rfc9396) | 2 y 7 (`authorization_details` y su consentimiento) | PROP-003 |
| [RFC 9700](https://www.rfc-editor.org/rfc/rfc9700) | Buenas prácticas de seguridad de OAuth 2.0 | NFR-007, NFR-008 |
| [WCAG 2.2](https://www.w3.org/TR/WCAG22/) | Nivel AA | NFR-005 |

## 16. Consideraciones de entrega

- **Migración:** no hay datos previos; es un contexto nuevo.
- **Cambios exigidos en otros contextos** (aplicados el 2026-12-06 en `authorization` v0.7.0, FR-131 a FR-137 y OQ-014 y OQ-017 respondidas; `authentication` v0.9.0, FR-105; `client-registry` v0.9.0, FR-097 a FR-099; `identity-and-accounts` v0.8.0, FR-049 y BR-019):
	- `authorization`: OQ-014 respondida por BR-014; se desbloquean FR-036, FR-038, FR-040 y FR-042 y su US-006. El ejemplo de consentimiento parcial de US-006 («concede openid profile» de «openid profile email») contradice BR-001 y debe cambiarse. Debe tratar la decisión `cliente_no_activo` y el error `temporarily_unavailable` de la decisión (FR-121 de `authorization`). Debe exponer la lectura del resultado por id, recibir el aviso de revocación de tokens por par (`sub`, `client_id`) con reintentos (hoy FR-110 y FR-111 de `authorization` solo revocan por cliente o por usuario) y añadir la causa «revocación de concesión» a FR-116 de `authorization`. El caso «`consent-and-grants` no responde» de su sección 13 queda definido por su BR-027 y su FR-121. FR-009 depende de su OQ-016.
	- `authentication`: exponer la consulta «¿sesión válida del navegador y su `sub`?» (FR-012).
	- `client-registry`: avisar a `consent-and-grants` la revocación y el cambio de nivel de confianza de un cliente, con reintentos hasta confirmarse (FR-040 a FR-042).
	- `identity-and-accounts`: incluir a `consent-and-grants` en los avisos de FR-049 y BR-019 de ese contexto.
- **Despliegue:** la configuración debe incluir la descripción en español de cada scope del catálogo y de cada claim estándar de OpenID Connect Core (sección 5.1) que pueda pedirse (FR-014).
- **Dependencia de arquitectura:** FR-054 depende de [ADR-004](../../../adr/ADR-004-use-transactional-outbox-with-in-process-relay-for-guaranteed-integration.md) (Aceptado).
- **Rollback:** sin este contexto `authorization` no puede emitir códigos (falla cerrado); revertir una versión conserva las concesiones guardadas. Los avisos de revocación pendientes se reintentan al volver.

## 17. Preguntas abiertas

| ID | Pregunta | Responsable | Bloquea | Estado |
| --- | --- | --- | --- | --- |
| OQ-001 | ¿Cómo especifica `authorization` el flujo de dispositivo (RFC 8628) y su paso por la pantalla de consentimiento (cómo llega el id de la solicitud de dispositivo, qué se muestra en la página de verificación)? Decidido (2026-12-06): usa el mismo contrato. Depende de la OQ-016 de `authorization` y la OQ-005 de `authentication`. | Usuario / `authorization` | FR-009 | abierta |
| OQ-002 | Contrato con `authorization`, cómo integrarse. | Usuario | — | respondida (2026-12-06): contrato híbrido. Aplicado en BR-014, FR-001, FR-010, FR-019 a FR-021. |
| OQ-003 | ¿Se recuerda el consentimiento, vence, y es todo o nada? | Usuario | — | respondida (2026-12-06): se persiste, no vence, todo o nada, incremental por unión. Aplicado en BR-001, BR-003, BR-004. |
| OQ-004 | ¿Qué pasa con las concesiones ante cambios de cuenta y de cliente? | Usuario | — | respondida (2026-12-06): BR-007 y BR-008; aviso de `client-registry` más consulta síncrona. |

## 18. Trazabilidad

### Requisitos → historias de usuario

| Requisito | Historias de usuario | Estado |
| --- | --- | --- |
| FR-001, FR-003, FR-004, FR-007, FR-008, FR-044, FR-046, BR-008, BR-009, BR-010, BR-014 | [US-001](user-stories/US-001-consent-decision-for-authorization.md) | cubierto |
| FR-002, FR-024, BR-002 | [US-002](user-stories/US-002-first-party-clients-skip-consent.md) | cubierto |
| FR-005, FR-006, FR-016, BR-005 | [US-003](user-stories/US-003-prompt-consent-and-offline-access.md) | cubierto |
| FR-010 a FR-015, FR-022, FR-045, BR-004 | [US-004](user-stories/US-004-consent-screen.md) | cubierto |
| FR-017 a FR-021, FR-023, FR-025, FR-053, BR-001, BR-003, BR-015 | [US-005](user-stories/US-005-accept-or-reject-consent.md) | cubierto |
| FR-026 a FR-030, FR-035 a FR-037, FR-047, FR-057, BR-006, BR-012 | [US-006](user-stories/US-006-end-user-grant-management.md) | cubierto |
| FR-031 a FR-034, BR-013 | [US-007](user-stories/US-007-admin-grant-query-and-revocation.md) | cubierto |
| FR-038, FR-039, FR-043, BR-007 | [US-008](user-stories/US-008-account-lifecycle-notices.md) | cubierto |
| FR-040 a FR-042, FR-051, FR-052 | [US-009](user-stories/US-009-client-lifecycle-notices.md) | cubierto |
| FR-048 a FR-050, BR-016 | [US-010](user-stories/US-010-audit-trail-and-admin-query.md) | cubierto |
| BR-011 | [US-004](user-stories/US-004-consent-screen.md), [US-006](user-stories/US-006-end-user-grant-management.md), [US-001](user-stories/US-001-consent-decision-for-authorization.md) | cubierto |
| NFR-001 a NFR-010 | [US-011](user-stories/US-011-quality-and-non-functional.md) | cubierto (NFR-005 y NFR-008 removidos, v0.5.0) |
| FR-009 | [US-012](user-stories/US-012-device-flow-consent.md) | cubierto (bloqueado por OQ-001) |
| FR-054 a FR-056, BR-017 a BR-019 | [US-013](user-stories/US-013-audit-and-security-integration.md) | cubierto |
| FR-058 a FR-061, BR-020 | [US-014](user-stories/US-014-consent-api-for-identity-web.md) | cubierto |

### Índice de propuestas

| ID | Título | Estado |
| --- | --- | --- |
| [PROP-001](proposals/PROP-001-partial-consent.md) | Consentimiento parcial por scope y claim | propuesta |
| [PROP-002](proposals/PROP-002-resource-consent.md) | Consentimiento por resource-server (RFC 8707) | propuesta |
| [PROP-003](proposals/PROP-003-rich-authorization-requests.md) | Consentimiento de `authorization_details` (RFC 9396) | propuesta |
| [PROP-004](proposals/PROP-004-new-grant-notification.md) | Aviso al usuario de una concesión nueva | propuesta |
| [PROP-005](proposals/PROP-005-grant-expiration.md) | Vencimiento automático de concesiones | propuesta |

## 19. Registro de cambios

| Versión | Fecha | Cambio | Autor |
| --- | --- | --- | --- |
| 0.1.0 | 2026-12-06 | Borrador inicial tras la sesión interactiva de preguntas (Usuario, 2026-12-06). Responde la OQ-014 de `authorization` y lista los cambios exigidos en otros contextos (sección 16). | Usuario y Claude |
| 0.2.0 | 2026-12-06 | Revisión al redactar las historias (Usuario, 2026-12-06): FR-018 une la concesión vigente con todo lo pedido; FR-026 paginado (100, más reciente primero); FR-042 no recorta claims; FR-047 acotado a la validación del token y la cuenta; añadidos FR-051 (cliente pasa a propio: se conservan), FR-052 (concesión sin scopes tras el recorte: se elimina) y FR-053 (`no_encontrado` para solicitud expirada o inexistente). | Usuario y Claude |
| 0.2.1 | 2026-12-06 | Sección 16: registrados los cambios aplicados en `authorization` v0.7.0, `authentication` v0.9.0, `client-registry` v0.9.0 e `identity-and-accounts` v0.8.0. Sin cambios de comportamiento. | Usuario y Claude |
| 0.3.0 | 2026-12-07 | Cambios exigidos por el SPEC de `audit-and-security` v0.2.0 (sección 16 de ese contexto; Usuario, 2026-12-07 (SPEC de audit-and-security v0.2.0)): añadidos FR-054 (publicación de los eventos de revocación, recorte por cambio de confianza y eliminación por cuenta borrada por el `EventBus` con Transactional Outbox, [ADR-004](../../../adr/ADR-004-use-transactional-outbox-with-in-process-relay-for-guaranteed-integration.md), Propuesto), FR-055 (consulta de pertenencia), FR-056 (cabeceras de seguridad comunes, compatibles con NFR-008) y BR-017 a BR-019. `audit-and-security` añadido como actor y dependencia. Actualizados glosario, casos límite, interfaces, entrega y trazabilidad; añadida US-013 | Usuario y Claude |
| 0.3.1 | 2026-12-09 | ADR-004 pasa de Propuesto a Aceptado en las citas (Usuario, 2026-12-09). Sin cambios de comportamiento. | Usuario |
| 0.3.2 | 2027-01-01 | El usuario aprueba US-013, ya implementada (pasa a `ready`; Usuario, 2027-01-01). Sin cambios de comportamiento. | Usuario |
| 0.4.0 | 2027-01-01 | Añadido FR-057 y modificada BR-012: la API del usuario final solo acepta access tokens de clientes `propio`. Hasta ahora, cualquier cliente de terceros con `openid` podía listar y revocar todas las concesiones del usuario (Usuario, 2027-01-01). | Usuario y Claude |
| 0.5.0 | 2027-01-01 | La pantalla pasa a `identity-web` ([ADR-006](../../../adr/ADR-006-serve-identity-ui-apart-from-the-oidc-engine-on-one-origin.md), Propuesto): añadidos FR-058 a FR-061, BR-020 y US-014; modificadas NFR-006 y NFR-007; NFR-005 y NFR-008 se trasladan. US-011 vuelve a `draft` hasta su re-aprobación. Pendiente de aprobación. | Usuario y Claude |
| 0.5.1 | 2027-01-01 | El usuario aprueba los cambios de v0.5.0; US-014 y US-011 pasan a `ready` (Usuario, 2027-01-01). Sin cambios de comportamiento. | Usuario |
