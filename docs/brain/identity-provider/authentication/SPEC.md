# SPEC: authentication (autenticación del usuario para OAuth2.0 / OpenID Connect)

| Campo | Valor |
| --- | --- |
| Estado | en revisión |
| Versión | 0.15.1 |
| Responsable | `briancastro-bc` |
| Última actualización | 2027-01-01 |
| Relacionado | [README del Identity Provider](../README.md), [SPEC de authorization](../authorization/SPEC.md), [SPEC de client-registry](../client-registry/SPEC.md), [SPEC de key-management](../key-management/SPEC.md), [RFC 6749](https://www.rfc-editor.org/rfc/rfc6749), [RFC 6750](https://www.rfc-editor.org/rfc/rfc6750), [RFC 7636](https://www.rfc-editor.org/rfc/rfc7636), [RFC 8628](https://www.rfc-editor.org/rfc/rfc8628), [RFC 9700](https://www.rfc-editor.org/rfc/rfc9700), [RFC 8252](https://www.rfc-editor.org/rfc/rfc8252), [RFC 10017](https://www.rfc-editor.org/rfc/rfc10017), [RFC 10027](https://www.rfc-editor.org/rfc/rfc10027), [RFC 6238](https://www.rfc-editor.org/rfc/rfc6238), [RFC 8176](https://www.rfc-editor.org/rfc/rfc8176), [OpenID Connect Core 1.0](https://openid.net/specs/openid-connect-core-1_0.html), [OpenID Connect RP-Initiated Logout 1.0](https://openid.net/specs/openid-connect-rpinitiated-1_0.html), [WCAG 2.2](https://www.w3.org/TR/WCAG22/), [RFC 9470](https://www.rfc-editor.org/rfc/rfc9470), [SPEC de identity-and-accounts](../identity-and-accounts/SPEC.md), [SPEC de consent-and-grants](../consent-and-grants/SPEC.md) v0.2.0, [SPEC de audit-and-security](../audit-and-security/SPEC.md) v0.2.0, [ADR-004](../../../adr/ADR-004-use-transactional-outbox-with-in-process-relay-for-guaranteed-integration.md) |

**Convenciones del documento.**

- Los requisitos usan la sintaxis EARS en español: "Cuando…", "Mientras…", "Si…, entonces…", "Donde…", siempre con "deberá".
- "El servicio de autenticación" es el sistema que describe este documento: el bounded context `authentication` del Identity Provider.
- Un requisito marcado **(bloqueado por OQ-xxx)** no se puede implementar ni verificar hasta resolver esa pregunta abierta (sección 17).
- Los nombres de parámetros, campos, claims y errores del protocolo (`prompt`, `max_age`, `acr`, `amr`, `login_required`, etc.) se escriben tal como los definen las RFC y OpenID Connect, sin traducir.
- "Devolver a `authorization`" significa registrar el resultado en la solicitud pendiente y redirigir el navegador al punto de retorno de `authorization` (BR-019).
- "Página de error" es la página HTML mínima con mensaje genérico e identificador de correlación definida en la BR-020 de `authorization`.
- "Cuenta" y "`sub`" son los de `identity-and-accounts`; este contexto no los crea ni los guarda como fuente de verdad (BR-001).
- Las pantallas las dibuja `identity-web` ([SPEC de identity-web](../../identity-web/SPEC.md), [ADR-006](../../../adr/ADR-006-serve-identity-ui-apart-from-the-oidc-engine-on-one-origin.md)). Cuando un requisito dice que este contexto muestra una pantalla, una página o un mensaje, entrega por su API el paso o el error y `identity-web` lo muestra.

## 1. Resumen

El servicio de autenticación es el contexto del Identity Provider que comprueba quién es el usuario final y mantiene su sesión en el Identity Provider. Recibe de `authorization` una solicitud pendiente, decide si basta la sesión existente (SSO) o hay que mostrar pantallas, pide la contraseña y, si el usuario tiene un factor inscrito, el segundo factor (TOTP, código por correo o código de respaldo). Si la solicitud exige `mfa` y el usuario no tiene factor, lo inscribe en el momento. Devuelve a `authorization` el `sub`, `auth_time`, `acr`, `amr` y el identificador de sesión `sid`. También ofrece la selección de cuenta (hasta 5 cuentas por navegador), la recuperación de contraseña, la página de verificación de dispositivos del flujo RFC 8628, la confirmación y el cierre de sesión, el bloqueo ante intentos fallidos, los avisos de seguridad por correo y un registro de auditoría que el administrador consulta. Las credenciales (contraseñas, factores y códigos de respaldo) las guarda `identity-and-accounts`.

## 2. Planteamiento del problema

`authorization` ya valida solicitudes y emite tokens, pero delega el inicio de sesión y la sesión a este contexto (BR-022 de `authorization`) y tiene bloqueados FR-032 a FR-042, FR-100 y FR-101 por su OQ-001 (contrato con `authentication`). Sin este contexto:

- ningún usuario puede iniciar sesión ni obtener un código de autorización, así que las aplicaciones de Yimall no funcionan;
- cada aplicación pediría credenciales por separado: no hay SSO;
- no se puede cumplir `acr_values=mfa`, de modo que las cuentas sensibles solo tienen contraseña;
- no hay defensa ante fuerza bruta, credential stuffing ni contraseñas filtradas;
- no hay forma de cerrar la sesión del Identity Provider ni de cortarla ante la baja de una cuenta o un restablecimiento de contraseña.

## 3. Objetivos y métricas de éxito

| Objetivo | Métrica | Meta | Cómo se mide |
| --- | --- | --- | --- |
| Desbloquear `authorization` | Historias US-006 y US-016 de `authorization` sin bloqueo por la parte de `authentication` de su OQ-001 | 2 de 2 | Estado de esas historias tras aprobar este SPEC |
| Inicio de sesión que funciona para el usuario | Inicios de sesión completados / iniciados, excluyendo los intentos bloqueados por BR-011 | ≥ 90 % mensual | Eventos de auditoría (FR-084) |
| Cuentas protegidas | Incidentes confirmados de toma de cuenta por fuerza bruta o credenciales filtradas | 0 en los primeros 6 meses tras el lanzamiento | Registro de incidentes y auditoría |
| Cierre de sesión efectivo | Sesiones válidas y tokens activos (introspección de `authorization`) tras un cierre de sesión, una baja de cuenta o un restablecimiento de contraseña | 0 | Pruebas de aceptación de las historias de cierre |

## 4. No objetivos

- Guardar contraseñas, factores o códigos de respaldo: los guarda `identity-and-accounts` (BR-001).
- Crear, editar, desactivar o borrar cuentas, ni definir roles o perfiles (contexto `identity-and-accounts`).
- Autenticar al administrador del Identity Provider (contexto `identity-and-accounts`, como en los demás contextos).
- Validar solicitudes de autorización, emitir o revocar tokens (contexto `authorization`).
- Decidir, mostrar o guardar el consentimiento (contexto `consent-and-grants`).
- Emitir `device_code` y `user_code` o atender el `device_authorization_endpoint` del flujo RFC 8628 (contexto `authorization`; ver sección 8).
- Tratar distinto a distintos tipos de usuario final: hay un único tipo (BR-002).
- Traducir las pantallas a otros idiomas: solo español (BR-021).

## 5. Alcance

### Dentro del alcance (MVP)

- Contrato con `authorization`: entrada por redirección con el identificador de la solicitud pendiente y salida con el resultado de la autenticación.
- SSO, `prompt` (`none`, `login`, `select_account`), `max_age`, `login_hint`, `id_token_hint` y selección de cuenta (hasta 5 cuentas por navegador).
- Inicio de sesión con identificador (correo) y contraseña (`acr` `pwd`).
- Segundo factor (`acr` `mfa`): TOTP, código de un solo uso por correo y códigos de respaldo; se pide siempre que el usuario tenga un factor inscrito.
- Inscripción del factor durante el inicio de sesión cuando se pide `mfa` y el usuario no tiene ninguno.
- Sesión del Identity Provider con «recordarme», cookie de sesión y `sid`.
- Recuperación de contraseña con código por correo, política de contraseñas y comprobación de contraseñas filtradas.
- Bloqueo temporal ante intentos fallidos.
- Avisos de seguridad por correo (navegador nuevo, bloqueo, cambio de contraseña, inscripción de factor).
- Página de verificación de dispositivo (RFC 8628) con las mitigaciones de RFC 10027 elegidas.
- Confirmación y cierre de sesión pedidos por `authorization`; cierre de todas las sesiones ante la baja de una cuenta.
- Paso al autorregistro de `identity-and-accounts` (enlace «crear cuenta» y `prompt=create`) y vuelta desde él.
- Comprobación de los términos aceptados antes de autenticar y paso a su re-aceptación.
- Cierre de todas las sesiones de una cuenta al cambiar su contraseña.
- Registro de auditoría y su consulta por el administrador.

### Fuera del alcance

| Ítem | Propuesta |
| --- | --- |
| Código de un solo uso por SMS como segundo factor | [PROP-001](proposals/PROP-001-sms-otp.md) |
| Passkeys / WebAuthn | [PROP-002](proposals/PROP-002-passkeys-webauthn.md) |
| Inicio de sesión social o federado (proveedores OIDC externos) | [PROP-003](proposals/PROP-003-federated-login.md) |
| CIBA e inicio de sesión entre dispositivos por QR | [PROP-004](proposals/PROP-004-ciba-and-qr-cross-device-login.md) |
| Autenticación adaptativa por riesgo | [PROP-005](proposals/PROP-005-risk-based-authentication.md) |
| Gestión de factores fuera del inicio de sesión (inscripción voluntaria, quitar factores, regenerar códigos de respaldo) | [PROP-006](proposals/PROP-006-factor-self-management.md) |
| Administrador: consultar sesiones de un usuario | [PROP-001 de `identity-and-accounts`](../identity-and-accounts/proposals/PROP-001-admin-query-user-sessions.md) (sin planificar, BR-022) |
| Administrador: cerrar sesiones de un usuario | [PROP-002 de `identity-and-accounts`](../identity-and-accounts/proposals/PROP-002-admin-close-user-sessions.md) (sin planificar, BR-022) |
| Administrador: desbloquear un usuario bloqueado | [PROP-003 de `identity-and-accounts`](../identity-and-accounts/proposals/PROP-003-admin-unlock-user.md) (sin planificar, BR-022) |

## 6. Usuarios y actores

| Actor | Descripción | Permisos / capacidades |
| --- | --- | --- |
| Usuario final | Persona con cuenta en `identity-and-accounts` que usa un navegador. Hay un único tipo (BR-002). | Iniciar sesión, elegir cuenta, introducir o inscribir un segundo factor, recuperar su contraseña, confirmar un dispositivo, confirmar o rechazar el cierre de sesión, cancelar. |
| `authorization` (interno) | Contexto que orquesta el flujo OAuth 2.0 / OpenID Connect. | Redirigir al usuario con una solicitud pendiente; leer el resultado; pedir confirmación y cierre de una sesión; resolver un `user_code` y recibir la decisión del dispositivo. Recibe el aviso de sesiones cerradas para revocar sus tokens. |
| `consent-and-grants` (interno) | Contexto que muestra la pantalla de consentimiento. | Preguntar si el navegador tiene una sesión válida de un `sub` dado (FR-105). |
| `identity-and-accounts` (interno) | Dueño de las cuentas, del `sub` y de las credenciales. | Buscar cuentas, verificar contraseñas, guardar contraseñas y factores, informar el estado de la cuenta y avisar de bajas. Autentica al administrador. |
| `audit-and-security` (interno) | Contexto que guarda la copia central de los eventos de seguridad, detecta ataques y bloquea IP atacantes. | Responder «¿IP bloqueada?» (FR-107); recibir por el `EventBus` los eventos de seguridad de este contexto (FR-106). |
| Administrador | Operador del Identity Provider, autenticado por `identity-and-accounts`. | Solo consultar la auditoría de este contexto (BR-022). |
| Proveedor de correo (externo, SMTP) | Servidor SMTP configurable. | Entregar códigos de un solo uso y avisos de seguridad. |
| API de contraseñas filtradas (externo) | Have I Been Pwned, modo k-anonymity. | Responder si el prefijo de un hash SHA-1 coincide con contraseñas filtradas. |

## 7. Glosario

| Término | Definición | Ejemplo |
| --- | --- | --- |
| Sesión | Sesión del usuario en el Identity Provider, mantenida por este contexto. Une un navegador a una cuenta, con su `auth_time`, `acr` y `amr`. | Sesión `s-1` del usuario `u-42` |
| `sid` | Identificador estable y opaco de una sesión. Se entrega a `authorization` para ligar los tokens a la sesión. No es el valor de la cookie. | `sid=8f3a…` |
| Cookie de sesión | Cookie del navegador que permite encontrar las sesiones de ese navegador. Su valor es aleatorio y distinto del `sid`. | `__Host-idp_session` |
| Sesión válida | Sesión que no está cerrada, no superó su límite de inactividad ni su vida absoluta (BR-006) y cuya cuenta está activa. | — |
| Uso de la sesión | Cada vez que la sesión se usa para autenticar una solicitud (SSO o reautenticación). Reinicia el límite de inactividad. | — |
| Recordarme | Opción del inicio de sesión que alarga la sesión (BR-006). | — |
| SSO | Single sign-on: devolver el resultado de una sesión válida sin mostrar pantallas. | — |
| Solicitud pendiente | Solicitud de autorización ya validada por `authorization`, que espera el resultado del inicio de sesión y del consentimiento. Vive 10 minutos (BR-026 de `authorization`). | — |
| Resultado de autenticación | Lo que este contexto devuelve a `authorization`: `sub`, `auth_time`, `acr`, `amr` y `sid`; o un resultado sin usuario (`cancelado`, `login_required`, `account_selection_required`, `interaction_required`). | — |
| Identificador | Lo que el usuario escribe para encontrar su cuenta: su correo (BR-003). | `ana@yimall.co` |
| `prompt` | Parámetro que pide forzar (`login`, `consent`, `select_account`, `create`) o evitar (`none`) la interacción con el usuario. `consent` lo trata `consent-and-grants`; `create` lleva al autorregistro. | `prompt=none` |
| `max_age` | Segundos máximos desde la última autenticación del usuario. | `max_age=300` |
| `auth_time` | Instante en que el usuario se autenticó por última vez con credenciales. | — |
| ACR | Authentication Context Class Reference: nivel de autenticación. Valores: `pwd` (contraseña) y `mfa` (doble factor) (BR-016 de `authorization`). | `acr=mfa` |
| `amr` | Authentication Methods References (RFC 8176): lista de métodos usados. Valores: `pwd`, `otp`, `mfa` (BR-005). | `["pwd","otp","mfa"]` |
| `login_hint` | Parámetro con el identificador de la cuenta con la que se espera iniciar sesión. | `login_hint=ana@yimall.co` |
| `id_token_hint` | ID token emitido antes, que `authorization` ya validó; se usa su `sub`. | — |
| Factor | Segundo factor de autenticación inscrito por el usuario: TOTP o código por correo. | — |
| TOTP | Código temporal de una app autenticadora (RFC 6238). | `492039` |
| Código por correo | Código de 6 dígitos de un solo uso enviado al correo de la cuenta (BR-008). Se usa como segundo factor, en la inscripción y en la recuperación. | `118204` |
| Código de respaldo | Código de un solo uso que reemplaza al factor si el usuario lo pierde. Se entregan 10 al inscribir el primer factor (BR-009). | — |
| Inscripción | Alta de un factor para una cuenta, confirmada con un código válido. | — |
| Reautenticación | Pedir otra vez las credenciales aunque haya sesión válida. | `prompt=login` |
| Selección de cuenta | Pantalla que lista las sesiones válidas del navegador y ofrece usar otra cuenta. | — |
| Bloqueo temporal | Rechazo durante 300 segundos de los intentos de un par (identificador, IP) tras 10 fallos (BR-011). | — |
| Contraseña filtrada | Contraseña que aparece en la API de contraseñas filtradas o en la lista local (BR-010). | — |
| Navegador conocido | Navegador desde el que una cuenta se autenticó con credenciales en los últimos 90 días (BR-016). | — |
| Aviso de seguridad | Correo informativo al usuario ante un evento de seguridad de su cuenta (BR-016). | — |
| Verificación de dispositivo | Página `verification_uri` del flujo RFC 8628 donde el usuario introduce el `user_code` que muestra un dispositivo (TV, CLI) y lo confirma. | — |
| `user_code` | Código corto que el dispositivo muestra al usuario (RFC 8628). Lo emite `authorization`. | `WDJB-MJHT` |
| Página de error | Página HTML mínima con un mensaje genérico y un identificador de correlación (BR-020 de `authorization`). | — |
| Transactional Outbox | Patrón en el que el servicio de autenticación guarda el evento en su propio esquema, en la misma transacción que el cambio, y lo entrega después al menos una vez ([ADR-004](../../../adr/ADR-004-use-transactional-outbox-with-in-process-relay-for-guaranteed-integration.md), Aceptado). | — |
| Bloqueo global de IP | Prohibición temporal (1 hora) que decide `audit-and-security` para una IP que ataca muchas cuentas; se consulta con «¿IP bloqueada?» (BR-009 de `audit-and-security`). Es distinto del bloqueo por par (identificador, IP) de BR-011. | IP 203.0.113.7 bloqueada 1 hora |
| Cabeceras de seguridad comunes | Cabeceras HTTP que toda respuesta del Identity Provider incluye (BR-010 de `audit-and-security`). | `X-Content-Type-Options: nosniff` |

## 8. Supuestos, restricciones y dependencias

- **Supuestos:**
	- El usuario final usa un navegador para todas las pantallas de este contexto.
	- Toda cuenta tiene un correo (BR-003).
	- `authorization` ya validó la solicitud (cliente, `redirect_uri`, PKCE, `prompt`, `max_age`, `acr_values`, `id_token_hint`) antes de redirigir aquí.
- **Restricciones:**
	- Lenguaje Rust y base de datos Postgres (README del Identity Provider y del proyecto).
	- Pantallas servidas por `identity-web` en el mismo origen, que requieren JavaScript (BR-021).
	- `authentication` y `authorization` viven en el mismo binario `identity-provider`, pero se comunican por redirección del navegador con el identificador de la solicitud pendiente (BR-019).
	- Correo por SMTP genérico configurable.
- **Dependencias:**
	- `authorization`: entrega la solicitud pendiente, lee el resultado y revoca los tokens de las sesiones cerradas (BR-015 de `authorization`). Este documento responde la parte de `authentication` de su OQ-001 y exige cambios allí: `amr` en el resultado y en el ID token, el error `account_selection_required`, la revocación por cierre de sesión con causa (baja de cuenta, recuperación de contraseña, cambio de contraseña) y el flujo de dispositivo RFC 8628 (`device_authorization_endpoint`, grant `urn:ietf:params:oauth:grant-type:device_code`), que hoy no especifica (OQ-005).
	- `consent-and-grants`: antes de mostrar la pantalla de consentimiento, pregunta si el navegador tiene una sesión válida del `sub` de la solicitud pendiente (FR-105; FR-012 de [SPEC de consent-and-grants](../consent-and-grants/SPEC.md) v0.2.0). El consentimiento del flujo de dispositivo usa el mismo contrato (FR-009 de ese contexto; OQ-005).
	- `identity-and-accounts`: capacidades de la sección 15, especificadas en su [SPEC](../identity-and-accounts/SPEC.md) (respuesta a OQ-001).
	- Proveedor de correo (SMTP) y API de contraseñas filtradas (sección 15).
	- `audit-and-security` ([SPEC de audit-and-security](../audit-and-security/SPEC.md) v0.2.0): recibe por el `EventBus` con Transactional Outbox ([ADR-004](../../../adr/ADR-004-use-transactional-outbox-with-in-process-relay-for-guaranteed-integration.md), Aceptado) los eventos de seguridad de este contexto (FR-106; BR-001 de ese contexto), que usa para detectar ataques (FR-009 y FR-010 de ese contexto); responde «¿IP bloqueada?» para los endpoints de inicio de sesión (FR-107, FR-108); define las cabeceras HTTP de seguridad comunes (FR-109).

## 9. Visión general de la solución

1. Un cliente pide autorización. `authorization` valida la solicitud, la guarda como pendiente y redirige el navegador a la pantalla de inicio de sesión con su identificador.
2. El servicio de autenticación lee la solicitud y decide qué cuenta usar (hints o sesiones del navegador) y si hace falta interacción (`prompt`, `max_age`, ACR pedido).
3. Si hay una sesión válida suficiente, devuelve el resultado a `authorization` sin mostrar nada (SSO).
4. Si no, muestra la selección de cuenta o el inicio de sesión. El usuario escribe su identificador y contraseña. Si tiene un factor inscrito, se le pide el segundo factor; si se pide `mfa` y no tiene factor, lo inscribe en el momento y recibe 10 códigos de respaldo.
5. Con la autenticación completa, crea o actualiza la sesión, fija la cookie, marca el navegador como conocido (o envía un aviso de navegador nuevo) y devuelve el resultado a `authorization`.
6. En un dispositivo sin navegador cómodo, el usuario abre la `verification_uri`, escribe el `user_code`, inicia sesión y confirma o rechaza el dispositivo.
7. Para cerrar sesión, `authorization` pide confirmación y el cierre; el servicio cierra solo la sesión indicada y avisa a `authorization` para que revoque los tokens de esa sesión.

**Beneficios por actor.** El usuario inicia sesión una vez para todas las aplicaciones y puede protegerse con un segundo factor. `authorization` recibe un contrato estable (`sub`, `auth_time`, `acr`, `amr`, `sid`). El administrador puede auditar inicios de sesión, fallos y bloqueos.

### UX/UI

Pantallas de `identity-web`, en español y WCAG 2.2 AA (BR-021). Su comportamiento está en la [SPEC de identity-web](../../identity-web/SPEC.md); aquí se listan los datos que necesita cada una:

| Pantalla | Contenido |
| --- | --- |
| Inicio de sesión | Identificador (prellenado si hay hint), contraseña, «recordarme», enlace «¿olvidaste tu contraseña?», enlace «crear cuenta», cancelar. |
| Selección de cuenta | Sesiones válidas del navegador (hasta 5) y «usar otra cuenta». |
| Segundo factor | Factores inscritos: código de la app, enviar código por correo, usar un código de respaldo. |
| Inscripción de factor | Elegir TOTP (QR y clave en texto) o correo; confirmar con un código; mostrar los 10 códigos de respaldo una sola vez. |
| Recuperación de contraseña | Identificador → código por correo → segundo factor (si tiene) → nueva contraseña con las reglas visibles. |
| Verificación de dispositivo | Campo `user_code` → inicio de sesión → confirmación con nombre del cliente y scopes, con «rechazar» destacado → «puedes volver a tu dispositivo». |
| Confirmación de cierre de sesión | «¿Cerrar sesión?»; con varias cuentas y sin hint, elegir cuál. |
| Límite de cuentas | Con 5 sesiones en el navegador, pedir cerrar una para iniciar otra. |
| Bloqueo | Mensaje de bloqueo temporal con el tiempo restante. |

## 10. Requisitos funcionales

### 10.1 Contrato con `authorization`

| ID | Requisito | Justificación | Verificación |
| --- | --- | --- | --- |
| FR-001 | Cuando `authorization` redirige el navegador a la pantalla de inicio de sesión con el identificador de una solicitud pendiente, el servicio de autenticación deberá leer de esa solicitud `prompt`, `max_age`, los `acr_values` admitidos, `login_hint` y el `sub` de `id_token_hint`. | OQ-001 y FR-032 de `authorization`; BR-019. | prueba |
| FR-002 | Si el identificador de la solicitud pendiente no existe o la solicitud expiró, entonces el servicio de autenticación deberá mostrar la página de error sin autenticar al usuario. | BR-026 de `authorization`. | prueba |
| FR-003 | Cuando el usuario queda autenticado para una solicitud pendiente, el servicio de autenticación deberá devolver a `authorization` el resultado con `sub`, `auth_time`, `acr`, `amr` y `sid`. | OQ-001 de `authorization`; BR-005. | prueba |
| FR-004 | Cuando el usuario cancela en cualquier pantalla del flujo, el servicio de autenticación deberá devolver a `authorization` el resultado `cancelado`. | FR-040 de `authorization` (`access_denied`). | prueba |
| FR-005 | Cuando la solicitud trae `prompt=none` y no se puede completar sin interacción, el servicio de autenticación deberá devolver a `authorization` el error correspondiente (FR-018 a FR-021) sin mostrar pantallas. | OpenID Connect Core, sección 3.1.2.1. | prueba |

### 10.2 Cuenta de la solicitud, SSO y `prompt`

| ID | Requisito | Justificación | Verificación |
| --- | --- | --- | --- |
| FR-006 | El servicio de autenticación deberá determinar la cuenta de la solicitud en este orden: el `sub` de `id_token_hint`, la cuenta de `login_hint`, la única sesión válida del navegador. | BR-023; OpenID Connect Core, sección 3.1.2.1. | prueba |
| FR-007 | Mientras exista una sesión válida de la cuenta determinada, si `prompt` no contiene `login`, `select_account` ni `create`, `max_age` no está superado y la solicitud no pide `acr` o el `acr` de la sesión está entre los pedidos, el servicio de autenticación deberá devolver el resultado de esa sesión sin mostrar pantallas, salvo la re-aceptación de términos (FR-097). | SSO; FR-033 de `authorization`. | prueba |
| FR-008 | Si `prompt` contiene `login`, entonces el servicio de autenticación deberá reautenticar al usuario aunque tenga una sesión válida. | FR-034 de `authorization`. | prueba |
| FR-009 | Si `max_age` está presente y el tiempo transcurrido desde el `auth_time` de la sesión es mayor que `max_age`, entonces el servicio de autenticación deberá reautenticar al usuario. Con `max_age=0` siempre reautentica. | FR-034 de `authorization`; OpenID Connect Core, sección 3.1.2.1. | prueba |
| FR-010 | Si `prompt` contiene `select_account`, entonces el servicio de autenticación deberá mostrar la selección de cuenta con las sesiones válidas del navegador y la opción de usar otra cuenta. | FR-035 de `authorization`. | prueba |
| FR-011 | Si el navegador tiene más de una sesión válida, ningún hint determina la cuenta y `prompt` no es `none`, entonces el servicio de autenticación deberá mostrar la selección de cuenta. | Usuario, 2026-11-26. | prueba |
| FR-012 | Cuando el usuario elige en la selección una cuenta con sesión válida, el servicio de autenticación deberá aplicar FR-007 a FR-009 a esa sesión. | Coherencia con SSO. | prueba |
| FR-013 | Cuando el usuario elige usar otra cuenta, el servicio de autenticación deberá mostrar la pantalla de inicio de sesión sin identificador prellenado. | Usuario, 2026-11-26. | prueba |
| FR-014 | Si `login_hint` corresponde a una cuenta sin sesión válida en el navegador, entonces el servicio de autenticación deberá mostrar la pantalla de inicio de sesión con ese identificador prellenado. | BR-018 (hints). | prueba |
| FR-015 | Si `login_hint` no tiene formato de correo, entonces el servicio de autenticación deberá ignorarlo. | BR-003, BR-018. | prueba |
| FR-016 | Si `prompt` no es `none` y el `sub` de `id_token_hint` corresponde a una cuenta sin sesión válida en el navegador, entonces el servicio de autenticación deberá mostrar la pantalla de inicio de sesión con el identificador de esa cuenta prellenado. | Usuario, 2026-11-26. | prueba |
| FR-017 | Mientras exista una sesión válida con `acr` `pwd` de un usuario sin factor, si la solicitud pide `mfa`, el servicio de autenticación deberá pedir de nuevo la contraseña y después llevar al usuario a la inscripción de un factor (sección 10.5). | BR-004, BR-024. | prueba |
| FR-092 | Mientras exista una sesión válida con `acr` `pwd` de un usuario que tiene al menos un factor, si la solicitud pide `mfa` y `prompt` no es `none`, el servicio de autenticación deberá pedir solo el segundo factor y, al verificarlo, actualizar el `acr` a `mfa` y el `amr` a `["pwd","otp","mfa"]` sin cambiar `auth_time`. | BR-004, BR-029. | prueba |
| FR-018 | Si `prompt=none` y no hay sesión válida de la cuenta determinada o `max_age` está superado, entonces el servicio de autenticación deberá devolver a `authorization` el error `login_required`. | FR-037 de `authorization`. | prueba |
| FR-019 | Si `prompt=none` y el `sub` de `id_token_hint` no tiene sesión válida en el navegador, entonces el servicio de autenticación deberá devolver a `authorization` el error `login_required`. | FR-039 de `authorization`. | prueba |
| FR-020 | Si `prompt=none`, el navegador tiene más de una sesión válida y ningún hint determina la cuenta, entonces el servicio de autenticación deberá devolver a `authorization` el error `account_selection_required`. | OpenID Connect Core, sección 3.1.2.6; Usuario, 2026-11-26. | prueba |
| FR-021 | Si `prompt=none` y completar la autenticación exige mostrar una pantalla (segundo factor, inscripción o re-aceptación de términos), entonces el servicio de autenticación deberá devolver a `authorization` el error `interaction_required`. | FR-039 de `authorization`. | prueba |

### 10.3 Inicio de sesión con contraseña

| ID | Requisito | Justificación | Verificación |
| --- | --- | --- | --- |
| FR-022 | La pantalla de inicio de sesión deberá pedir el identificador y la contraseña, y ofrecer «recordarme», el enlace a la recuperación de contraseña, el enlace «crear cuenta» y la opción de cancelar. | BR-003, BR-006, BR-013, BR-032. | inspección |
| FR-023 | Cuando el usuario envía identificador y contraseña, el servicio de autenticación deberá pedir a `identity-and-accounts` que busque la cuenta por el identificador y verifique la contraseña. | BR-001. | prueba |
| FR-024 | Si la cuenta no existe, está pendiente de verificar su correo o la contraseña es incorrecta, entonces el servicio de autenticación deberá mostrar el mismo mensaje «credenciales incorrectas» en todos los casos. | BR-012; FR-037 de `identity-and-accounts`; anti-enumeración. | prueba |
| FR-025 | Si la cuenta está desactivada o en borrado y la contraseña es correcta, entonces el servicio de autenticación deberá mostrar un mensaje de cuenta desactivada sin autenticar al usuario. | BR-012. | prueba |
| FR-026 | Cuando la contraseña es correcta, la cuenta está activa, el usuario no tiene factor y la solicitud no pide `mfa`, el servicio de autenticación deberá autenticar al usuario con `acr` `pwd` y `amr` `["pwd"]`. | BR-004, BR-005. | prueba |
| FR-027 | Cuando la contraseña es correcta, la cuenta está activa y el usuario tiene al menos un factor, el servicio de autenticación deberá pedir el segundo factor. | BR-004. | prueba |
| FR-028 | Cuando la contraseña es correcta, la cuenta está activa, el usuario no tiene factor y la solicitud pide `mfa`, el servicio de autenticación deberá llevarlo a la inscripción de un factor. | BR-004. | prueba |

### 10.4 Segundo factor

| ID | Requisito | Justificación | Verificación |
| --- | --- | --- | --- |
| FR-029 | La pantalla de segundo factor deberá ofrecer solo los factores inscritos del usuario y, si los tiene, el uso de un código de respaldo. | BR-009. | prueba |
| FR-030 | Cuando el usuario pide un código por correo, el servicio de autenticación deberá generar un código de 6 dígitos válido durante 10 minutos y enviarlo al correo de la cuenta. | BR-008. | prueba |
| FR-031 | Cuando se genera un código por correo, el servicio de autenticación deberá invalidar el código anterior sin usar de la misma cuenta. | BR-008. | prueba |
| FR-032 | Si la cuenta ya recibió 3 códigos por correo en los últimos 15 minutos, sumando todos los propósitos (segundo factor, inscripción y recuperación), entonces el servicio de autenticación deberá rechazar un nuevo envío e indicar cuándo puede pedir otro, salvo en la recuperación de contraseña, donde deberá mostrar el mismo mensaje genérico de FR-059 sin revelar el límite. | BR-008, BR-012. | prueba |
| FR-033 | Si un código por correo ya se usó o expiró, entonces el servicio de autenticación deberá rechazarlo. | BR-008. | prueba |
| FR-034 | Si un código por correo recibe 5 intentos fallidos, entonces el servicio de autenticación deberá invalidarlo. | BR-008. | prueba |
| FR-035 | Cuando el usuario envía un código TOTP en el segundo factor, el servicio de autenticación deberá pedir a `identity-and-accounts` que lo compruebe y aceptarlo solo si responde que es válido. | BR-009; FR-088 de `identity-and-accounts`. | prueba |
| FR-036 | Si `identity-and-accounts` responde que el código TOTP no es válido, incluido el ya aceptado para esa cuenta, entonces el servicio de autenticación deberá rechazarlo. | BR-009; FR-089 de `identity-and-accounts`; RFC 6238, sección 5.2. | prueba |
| FR-037 | Cuando el usuario envía un código de respaldo válido y sin usar, el servicio de autenticación deberá aceptarlo y pedir a `identity-and-accounts` que lo marque como usado. | BR-009. | prueba |
| FR-038 | Cuando el segundo factor es correcto, el servicio de autenticación deberá autenticar al usuario con `acr` `mfa` y `amr` `["pwd","otp","mfa"]`. | BR-005. | prueba |
| FR-039 | Si el proveedor de correo no acepta el envío de un código, entonces el servicio de autenticación deberá informar el fallo al usuario y ofrecer sus otros factores inscritos, sin autenticarlo. | BR-017. | prueba |

### 10.5 Inscripción de factor durante el inicio de sesión

| ID | Requisito | Justificación | Verificación |
| --- | --- | --- | --- |
| FR-040 | La pantalla de inscripción deberá ofrecer TOTP y código por correo. | BR-004. | inspección |
| FR-041 | Cuando el usuario elige TOTP, el servicio de autenticación deberá pedir a `identity-and-accounts` que genere y guarde como pendiente un secreto, y mostrar lo que reciba como código QR y como clave en texto. | RFC 6238; WCAG 2.2 AA (alternativa al QR). | prueba |
| FR-042 | Cuando el usuario confirma TOTP con un código que cumple la BR-009 para el secreto recién generado, el servicio de autenticación deberá pedir a `identity-and-accounts` que confirme el factor pendiente con ese código y lo registre como usado. | BR-001, BR-009. | prueba |
| FR-043 | Cuando el usuario elige código por correo, el servicio de autenticación deberá enviar un código (FR-030) y, al recibirlo válido, pedir a `identity-and-accounts` que guarde el factor. | BR-001. | prueba |
| FR-044 | Cuando se guarda el primer factor de una cuenta, el servicio de autenticación deberá generar 10 códigos de respaldo, mostrarlos una sola vez y pedir a `identity-and-accounts` que los guarde. | BR-009. | prueba |
| FR-045 | Cuando la inscripción se confirma, el servicio de autenticación deberá autenticar al usuario con `acr` `mfa` y `amr` `["pwd","otp","mfa"]`. | BR-005. | prueba |

### 10.6 Sesión

| ID | Requisito | Justificación | Verificación |
| --- | --- | --- | --- |
| FR-046 | Cuando un usuario sin sesión de esa cuenta en el navegador queda autenticado, el servicio de autenticación deberá crear una sesión con un `sid` nuevo y fijar la cookie de sesión. | BR-006, NFR-005. | prueba |
| FR-047 | Cuando un usuario se reautentica en un navegador con sesión de esa cuenta, el servicio de autenticación deberá conservar el `sid`, actualizar `auth_time`, `acr` y `amr` de la sesión y rotar el valor de la cookie. | BR-025; fijación de sesión. | prueba |
| FR-048 | Mientras una sesión no tiene «recordarme», el servicio de autenticación deberá considerarla expirada tras 30 minutos sin uso o 12 horas desde su creación. | BR-006. | prueba |
| FR-049 | Mientras una sesión tiene «recordarme», el servicio de autenticación deberá considerarla expirada tras 7 días sin uso o 30 días desde su creación. | BR-006. | prueba |
| FR-050 | Si el navegador ya tiene 5 sesiones válidas y el usuario inicia sesión con otra cuenta, entonces el servicio de autenticación deberá pedirle cerrar una de ellas antes de crear la nueva. | BR-007. | prueba |
| FR-051 | Cuando una sesión se cierra o expira, el servicio de autenticación deberá dejar de aceptarla de inmediato y borrar sus datos en cuanto `authorization` confirme el aviso de cierre (FR-052), reintentando el aviso mientras no lo confirme. | BR-020. | prueba |
| FR-110 | Cuando el servicio de autenticación asigna un identificador de navegador y el navegador presenta cookies de sesión válidas asociadas a otro identificador, deberá asociar esas sesiones al nuevo identificador. | BR-007. | prueba |
| FR-052 | Cuando el servicio de autenticación cierra una sesión, deberá avisar a `authorization` el `sid` y la causa (cierre de sesión, baja de cuenta, recuperación de contraseña, cambio de contraseña) para que revoque sus tokens. | BR-015 de `authorization`; BR-013, BR-014, BR-026, BR-030. | prueba |
| FR-053 | Cuando una sesión expira, el servicio de autenticación deberá avisar a `authorization` su `sid` con la causa `expiración` para que revoque sus tokens, incluidos los de `offline_access`. | BR-026; RFC 10017 (vida del refresh token ligada a la sesión). | prueba |
| FR-105 | Cuando `consent-and-grants` pregunte si el navegador tiene una sesión válida de un `sub` dado, el servicio de autenticación deberá responder sí o no. | FR-012 de `consent-and-grants` (Usuario, 2026-12-06 (SPEC de consent-and-grants v0.2.0)); un navegador puede tener varias sesiones válidas (BR-007), por eso se pregunta por un `sub` concreto. | prueba |

### 10.7 Cierre de sesión

| ID | Requisito | Justificación | Verificación |
| --- | --- | --- | --- |
| FR-054 | Cuando `authorization` pide confirmar un cierre de sesión, el servicio de autenticación deberá mostrar la confirmación. | FR-100 de `authorization`. | prueba |
| FR-055 | Si el navegador tiene más de una sesión válida y `authorization` no indica cuál cerrar (`sid`, `sub` de `id_token_hint` o `logout_hint`), entonces la confirmación deberá pedir al usuario que elija la sesión. | BR-015. | prueba |
| FR-056 | Cuando `authorization` pide cerrar una sesión o el usuario la confirma, el servicio de autenticación deberá cerrar solo esa sesión. | FR-101 de `authorization`; BR-015. | prueba |
| FR-057 | Cuando el usuario rechaza la confirmación de cierre, el servicio de autenticación deberá devolver a `authorization` el resultado `cierre_rechazado` sin cerrar ninguna sesión. | BR-015; Usuario, 2026-11-26 (revisión del SPEC). | prueba |

### 10.8 Baja de cuenta y cambio de contraseña

| ID | Requisito | Justificación | Verificación |
| --- | --- | --- | --- |
| FR-058 | Cuando `identity-and-accounts` avisa que una cuenta se desactivó, quedó en borrado o se borró, el servicio de autenticación deberá cerrar todas las sesiones de esa cuenta con la causa `baja de cuenta`. | BR-014. | prueba |
| FR-101 | Cuando `identity-and-accounts` pide cerrar las sesiones de una cuenta por un cambio de contraseña, el servicio de autenticación deberá cerrarlas todas con la causa `cambio de contraseña` y anular los inicios de sesión y las recuperaciones de esa cuenta que no hayan terminado. | BR-030; FR-028 de `identity-and-accounts`. | prueba |
| FR-103 | Cuando `identity-and-accounts` repite un aviso de baja (FR-058) o una petición de cierre por cambio de contraseña (FR-101) que ya se procesó, el servicio de autenticación deberá confirmarlo de nuevo sin cambiar nada más. | BR-014, BR-030; FR-050 de `identity-and-accounts`; igual que FR-107 de `authorization`. | prueba |

### 10.9 Recuperación de contraseña

| ID | Requisito | Justificación | Verificación |
| --- | --- | --- | --- |
| FR-059 | Cuando el usuario envía un identificador en la recuperación, el servicio de autenticación deberá mostrar el mismo mensaje exista o no la cuenta y, solo si existe y está activa, enviar un código por correo (FR-030 a FR-034). | BR-012, BR-013. | prueba |
| FR-060 | Cuando el código de recuperación es correcto y el usuario tiene un factor, el servicio de autenticación deberá pedir el segundo factor (FR-029). | BR-013, BR-027. | prueba |
| FR-091 | Si el usuario elige el código por correo como segundo factor en la recuperación, entonces el servicio de autenticación deberá enviarle un código nuevo, distinto del código de recuperación, y exigir ambos. | BR-027. | prueba |
| FR-061 | Cuando el usuario queda verificado en la recuperación, el servicio de autenticación deberá pedir la nueva contraseña mostrando sus reglas. | BR-010. | inspección |
| FR-062 | Si la nueva contraseña no cumple la política, entonces el servicio de autenticación deberá rechazarla indicando qué reglas no cumple. | BR-010. | prueba |
| FR-063 | Si la nueva contraseña es una contraseña filtrada, entonces el servicio de autenticación deberá rechazarla. | BR-010. | prueba |
| FR-064 | Cuando el servicio de autenticación consulta si una contraseña está filtrada, deberá enviar a la API de contraseñas filtradas solo los 5 primeros caracteres hexadecimales de su SHA-1. | BR-010; privacidad. | prueba |
| FR-065 | Si la API de contraseñas filtradas no responde, entonces el servicio de autenticación deberá comprobar la contraseña contra la lista local. Se considera que no responde tras 2 segundos sin respuesta. | BR-010, BR-028. | prueba |
| FR-066 | Cuando la nueva contraseña es válida, el servicio de autenticación deberá pedir a `identity-and-accounts` que la guarde. | BR-001. | prueba |
| FR-067 | Cuando `identity-and-accounts` confirma la nueva contraseña, el servicio de autenticación deberá cerrar todas las sesiones de esa cuenta con la causa `recuperación de contraseña` y anular sus inicios de sesión que no hayan terminado. | BR-013. | prueba |
| FR-068 | Cuando se cerraron las sesiones tras la recuperación, el servicio de autenticación deberá crear una sesión nueva con `acr` `pwd` y `amr` `["pwd"]` si el usuario no tiene factor, o con `acr` `mfa` y `amr` `["pwd","otp","mfa"]` si verificó el segundo factor y, si la solicitud pendiente sigue vigente, devolver el resultado a `authorization`. | BR-013, BR-029. | prueba |
| FR-069 | Si la solicitud pendiente expiró al terminar la recuperación, entonces el servicio de autenticación deberá mantener la sesión nueva y mostrar una página que confirme el cambio de contraseña e invite a volver a la aplicación, sin continuar el flujo. | BR-013; BR-026 de `authorization`. | prueba |

### 10.10 Bloqueo por intentos fallidos

| ID | Requisito | Justificación | Verificación |
| --- | --- | --- | --- |
| FR-070 | Si un par (identificador, IP) acumula 10 fallos de contraseña, código por correo, TOTP o código de respaldo en los últimos 5 minutos (ventana deslizante), entonces el servicio de autenticación deberá bloquear ese par durante 300 segundos. | BR-011. | prueba |
| FR-071 | Mientras un par (identificador, IP) está bloqueado, el servicio de autenticación deberá rechazar sus intentos con código 429, `Retry-After: 300` y la pantalla de bloqueo, sin verificar credenciales. | BR-011. | prueba |
| FR-072 | Cuando se bloquea un par cuyo identificador corresponde a una cuenta, el servicio de autenticación deberá enviar un aviso de seguridad a esa cuenta. | BR-016. | prueba |

### 10.11 Avisos de seguridad

| ID | Requisito | Justificación | Verificación |
| --- | --- | --- | --- |
| FR-073 | Cuando un usuario se autentica con credenciales desde un navegador que no es conocido para esa cuenta, el servicio de autenticación deberá enviarle un aviso de seguridad de navegador nuevo. | BR-016. | prueba |
| FR-074 | Cuando un usuario se autentica con credenciales, el servicio de autenticación deberá marcar el navegador como conocido para esa cuenta durante 90 días desde esa autenticación. El SSO no renueva el plazo. | BR-016, BR-029. | prueba |
| FR-075 | Cuando se cambia la contraseña (FR-066 o FR-101) o se inscribe un factor (FR-042, FR-043), el servicio de autenticación deberá enviar un aviso de seguridad a la cuenta. | BR-016. | prueba |
| FR-076 | Si el envío de un aviso de seguridad falla, entonces el servicio de autenticación deberá continuar el flujo sin reintentar y registrar el fallo en la auditoría. | BR-017. | prueba |

### 10.12 Verificación de dispositivo (RFC 8628)

Todos los requisitos de esta sección están **(bloqueados por OQ-005)** hasta que `authorization` especifique su parte del flujo.

| ID | Requisito | Justificación | Verificación |
| --- | --- | --- | --- |
| FR-077 | Cuando el usuario abre la `verification_uri`, el servicio de autenticación deberá mostrar un campo para el `user_code`, prellenado si llega en `verification_uri_complete`. | RFC 8628, secciones 3.3 y 3.3.1. | prueba |
| FR-078 | Cuando el usuario envía un `user_code`, el servicio de autenticación deberá pedir a `authorization` la solicitud de dispositivo de ese código. | BR-018. | prueba |
| FR-079 | Si el `user_code` no existe o expiró, entonces el servicio de autenticación deberá mostrar un mensaje de código inválido. | RFC 8628, sección 3.3. | prueba |
| FR-080 | Si una IP envía 5 `user_code` inválidos en 5 minutos, entonces el servicio de autenticación deberá bloquear esa IP en la verificación de dispositivo durante 300 segundos. | BR-018; RFC 8628, sección 5.1; RFC 10027. | prueba |
| FR-081 | Cuando el `user_code` es válido, el servicio de autenticación deberá autenticar al usuario con las reglas de las secciones 10.2 a 10.6. | BR-018. | prueba |
| FR-082 | Cuando el usuario queda autenticado para un dispositivo, el servicio de autenticación deberá mostrar el nombre del cliente y los scopes pedidos con la opción de rechazar destacada. | BR-018; RFC 10027. | inspección |
| FR-083 | Cuando el usuario confirma el dispositivo, el servicio de autenticación deberá registrar en la solicitud de dispositivo `sub`, `auth_time`, `acr`, `amr` y `sid` e indicar al usuario que vuelva a su dispositivo. | RFC 8628, sección 3.3. | prueba |
| FR-084 | Cuando el usuario rechaza el dispositivo, el servicio de autenticación deberá registrar el rechazo en la solicitud de dispositivo. | RFC 8628, sección 3.5 (`access_denied`). | prueba |

### 10.13 Auditoría

| ID | Requisito | Justificación | Verificación |
| --- | --- | --- | --- |
| FR-085 | Cuando ocurre un inicio de sesión exitoso, un fallo de credenciales o de factor, un bloqueo, una inscripción de factor, una generación de códigos de respaldo, un cambio de contraseña, un rechazo de términos, un cierre de sesión (con su causa), una decisión de dispositivo o un fallo de aviso de seguridad, el servicio de autenticación deberá registrar un evento de auditoría. La decisión de dispositivo queda **(bloqueada por OQ-005)**. | Objetivos de la sección 3; BR-020. | prueba |
| FR-086 | El evento de auditoría deberá contener tipo, `sub` si se conoce, `client_id` si hay solicitud, `sid` si hay sesión, causa, IP, navegador (user agent) e instante, sin contraseñas, códigos, secretos TOTP ni valores de cookie. | NFR-007; formato de `authorization`. | inspección |
| FR-087 | Cuando el administrador consulta la auditoría, el servicio de autenticación deberá devolver los eventos filtrados por `sub`, tipo y rango de fechas, ordenados por instante descendente y en páginas de 100. | BR-022, BR-028. | prueba |
| FR-088 | Si la consulta de auditoría no trae credenciales de administrador válidas, trae credenciales sin permiso o trae filtros mal formados, entonces el servicio de autenticación deberá responder con el formato de errores de la BR-019 de `authorization`: 401 `unauthenticated`, 403 `forbidden` o 400 `invalid_request`, respectivamente. El administrador sin `mfa` se rige por FR-102. | BR-022. | prueba |
| FR-102 | Si el access token es válido y su cuenta es administradora activa, pero su `acr` no es `mfa`, entonces el servicio de autenticación deberá responder con código 401 y el error `insufficient_user_authentication`, también en `WWW-Authenticate` con `acr_values="mfa"`, sin ejecutar la operación. | BR-033; RFC 9470, sección 3; FR-095 de `identity-and-accounts`. | prueba |

### 10.14 Fallos de dependencias

| ID | Requisito | Justificación | Verificación |
| --- | --- | --- | --- |
| FR-089 | Si `identity-and-accounts` no responde en 2 segundos, entonces el servicio de autenticación deberá mostrar la página de error sin autenticar al usuario. | BR-017, BR-029. | prueba |
| FR-090 | Si `authorization` no responde en 2 segundos al leer la solicitud pendiente o la solicitud de dispositivo, entonces el servicio de autenticación deberá mostrar la página de error. La parte de la solicitud de dispositivo queda **(bloqueada por OQ-005)**. | BR-017, BR-029. | prueba |

### 10.15 Paso al autorregistro

| ID | Requisito | Justificación | Verificación |
| --- | --- | --- | --- |
| FR-093 | Cuando el usuario elige «crear cuenta», el servicio de autenticación deberá ceder el control al autorregistro de `identity-and-accounts` con el identificador de la solicitud pendiente. | BR-032; FR-083 de `identity-and-accounts`. | prueba |
| FR-094 | Cuando `prompt` contiene `create`, el servicio de autenticación deberá ceder el control al autorregistro sin mostrar el inicio de sesión, aunque haya una sesión válida. | BR-032; Initiating User Registration via OpenID Connect 1.0. | prueba |
| FR-095 | Cuando el navegador vuelve de un autorregistro verificado con una solicitud pendiente vigente, el servicio de autenticación deberá mostrar el inicio de sesión, aunque `prompt` contenga `create`. | BR-032; evita un bucle; FR-084 de `identity-and-accounts`. | prueba |
| FR-104 | Cuando el navegador vuelve del autorregistro porque el visitante eligió «ya tengo cuenta / iniciar sesión», el servicio de autenticación deberá mostrar el inicio de sesión de la misma solicitud pendiente, aunque `prompt` contenga `create`. | BR-032; FR-100 de `identity-and-accounts`. | prueba |

### 10.16 Re-aceptación de términos

| ID | Requisito | Justificación | Verificación |
| --- | --- | --- | --- |
| FR-096 | Cuando el usuario completa las credenciales o una sesión existente sirve para la solicitud, el servicio de autenticación deberá consultar a `identity-and-accounts` si la cuenta aceptó las versiones vigentes de los términos y de la política de datos, antes de crear la sesión o devolver el resultado. | BR-031; FR-058 de `identity-and-accounts`. | prueba |
| FR-097 | Si falta una aceptación y `prompt` no es `none`, entonces el servicio de autenticación deberá ceder el control a la re-aceptación de `identity-and-accounts`. | BR-031; FR-059 de `identity-and-accounts`. | prueba |
| FR-098 | Cuando el usuario acepta los términos, el servicio de autenticación deberá continuar la solicitud sin volver a pedir credenciales. | BR-031; FR-060 de `identity-and-accounts`. | prueba |
| FR-099 | Cuando el usuario rechaza los términos, el servicio de autenticación deberá devolver a `authorization` el resultado `cancelado` sin crear una sesión ni cerrar la existente. | BR-031; FR-061 de `identity-and-accounts`. | prueba |
| FR-100 | Si falta una aceptación y `prompt=none`, entonces el servicio de autenticación deberá devolver a `authorization` el error `interaction_required`. | BR-031; FR-039 de `authorization`. | prueba |

### 10.17 Integración con `audit-and-security`

| ID | Requisito | Justificación | Verificación |
| --- | --- | --- | --- |
| FR-106 | Cuando el servicio de autenticación registre un evento de auditoría de inicio de sesión exitoso, fallo de credenciales o de factor, bloqueo, inscripción de factor, generación de códigos de respaldo, cambio de contraseña o cierre de sesión con su causa, deberá publicarlo en el `EventBus` con Transactional Outbox, en la misma transacción que la auditoría local y con un identificador del evento de origen único. | BR-034; BR-001, BR-002 y FR-001 de `audit-and-security` (Usuario, 2026-12-07 (SPEC de audit-and-security v0.2.0)); [ADR-004](../../../adr/ADR-004-use-transactional-outbox-with-in-process-relay-for-guaranteed-integration.md) (Aceptado). | prueba |
| FR-107 | Mientras `audit-and-security` responda que una IP está bloqueada, el servicio de autenticación deberá responder a las peticiones de esa IP a los endpoints de inicio de sesión del usuario final (envío de identificador y contraseña, segundo factor, inscripción de factor, recuperación de contraseña y verificación de dispositivo) con código 429, la cabecera `Retry-After` igual a los segundos que faltan para que expire el bloqueo y la pantalla de bloqueo de FR-071, sin procesar la petición. La parte de verificación de dispositivo queda **(bloqueada por OQ-005)**. | BR-035; FR-025 y FR-028 de `audit-and-security` (Usuario, 2026-12-07 (SPEC de audit-and-security v0.2.0)); Usuario, 2026-12-08 (respuesta a OQ-016). | prueba |
| FR-108 | Si la consulta «¿IP bloqueada?» a `audit-and-security` no responde en 2 segundos o devuelve un error, entonces el servicio de autenticación deberá atender la petición como si la IP no estuviera bloqueada y registrar el fallo de la consulta en su log. | BR-035; FR-029 de `audit-and-security` (falla abierta). | prueba |
| FR-109 | El servicio de autenticación deberá incluir en todas sus respuestas HTTP, incluidas las pantallas, las cabeceras de seguridad comunes de FR-030 a FR-035 de `audit-and-security`. | BR-036; BR-010 de `audit-and-security` (Usuario, 2026-12-07 (SPEC de audit-and-security v0.2.0)). | prueba |

### 10.18 API para `identity-web`

| ID | Requisito | Justificación | Verificación |
| --- | --- | --- | --- |
| FR-111 | Cuando `identity-web` consulte o envíe un paso de una solicitud pendiente, de una recuperación o de un cierre de sesión, el servicio de autenticación deberá responder en JSON con el paso siguiente y solo los datos que su pantalla necesita, o con la dirección de retorno a `authorization`. | BR-021; derivado de ADR-006, aprobado por el usuario el 2027-01-01. | prueba |
| FR-112 | Si no puede atender un paso, entonces el servicio de autenticación deberá responder con un error de API (BR-019 de `authorization`) que distinga solicitud no disponible, datos rechazados, bloqueo y servicio no disponible, sin revelar si una cuenta existe. | BR-012, BR-021; derivado de ADR-006, aprobado por el usuario el 2027-01-01. | prueba |
| FR-113 | Cuando el responsable apruebe el retiro de las pantallas HTML (FR-065 de `identity-web`), el servicio de autenticación deberá dejar de servirlas y conservar solo su API. | derivado de ADR-006, aprobado por el usuario el 2027-01-01. | inspección |

## 11. Reglas de negocio y flujos

### Reglas de negocio

| ID | Regla | Aplica a | Fuente |
| --- | --- | --- | --- |
| BR-001 | `identity-and-accounts` guarda contraseñas, factores y códigos de respaldo, y verifica la contraseña y el código TOTP. El servicio de autenticación no guarda credenciales. | FR-023, FR-037, FR-042 a FR-044, FR-066 | Usuario, 2026-11-26 |
| BR-002 | Hay un único tipo de usuario final; el servicio de autenticación no distingue roles. | Todos | Usuario, 2026-11-26 |
| BR-003 | El identificador es solo el correo de la cuenta. Toda cuenta tiene correo. El teléfono es un dato de contacto y no sirve para iniciar sesión. | FR-014, FR-015, FR-022, FR-023 | Usuario, 2026-11-26; modificada por Usuario, 2026-12-02 (BR-016 de `identity-and-accounts`) |
| BR-004 | El segundo factor se pide siempre que el usuario tenga al menos uno inscrito. Si la solicitud pide `mfa` y el usuario no tiene factor, se inscribe en el momento. | FR-017, FR-026 a FR-028, FR-040 | Usuario, 2026-11-26 |
| BR-005 | Solo contraseña → `acr` `pwd`, `amr` `["pwd"]`. Contraseña y segundo factor (TOTP, código por correo o código de respaldo) → `acr` `mfa`, `amr` `["pwd","otp","mfa"]`. `amr` se entrega a `authorization` y se incluye en el ID token. | FR-003, FR-026, FR-038, FR-045 | Usuario, 2026-11-26 |
| BR-006 | Sesión sin «recordarme»: 30 minutos de inactividad o 12 horas de vida absoluta. Con «recordarme»: 7 días de inactividad o 30 días de vida absoluta. | FR-048, FR-049 | Usuario, 2026-11-26 |
| BR-007 | Un navegador tiene como máximo 5 sesiones válidas. No hay límite de sesiones por usuario entre navegadores o dispositivos. | FR-050 | Usuario, 2026-11-26 |
| BR-008 | Código por correo: 6 dígitos, válido 10 minutos, de un solo uso, invalidado tras 5 intentos fallidos o al generar uno nuevo; máximo 3 envíos cada 15 minutos por cuenta, sumando todos los propósitos. | FR-030 a FR-034 | Usuario, 2026-11-26 |
| BR-009 | TOTP según RFC 6238: SHA-1, 6 dígitos, paso de 30 segundos, tolerancia de ±1 paso y sin reutilizar un código. `identity-and-accounts` genera y guarda el secreto, primero como pendiente; este contexto lo muestra y pide confirmar la inscripción; después, `identity-and-accounts` comprueba cada código y evita su reutilización. Al inscribir el primer factor se entregan 10 códigos de respaldo de un solo uso. | FR-029, FR-035 a FR-037, FR-042, FR-044 | Usuario, 2026-11-26 |
| BR-010 | Política de contraseñas: de 8 a 64 caracteres, con al menos una mayúscula, una minúscula, un número y un símbolo, y que no sea una contraseña filtrada. Se consulta la API de contraseñas filtradas (k-anonymity) y, si no responde, la lista local. | FR-061 a FR-065 | Usuario, 2026-11-26 |
| BR-011 | 10 fallos de contraseña o de factor en 5 minutos por par (identificador, IP) bloquean ese par 300 segundos, con código 429 y `Retry-After: 300` (mismos valores que la BR-018 de `authorization`). | FR-070, FR-071 | Usuario, 2026-11-26 |
| BR-012 | Cuenta inexistente, cuenta pendiente o contraseña incorrecta: mismo mensaje y tiempo de respuesta equivalente. Cuenta desactivada o en borrado con contraseña correcta: mensaje específico. | FR-024, FR-025, FR-059, NFR-006 | Usuario, 2026-11-26 |
| BR-013 | Recuperación de contraseña: código por correo más el segundo factor si el usuario lo tiene. Al restablecer se cierran todas las sesiones de la cuenta y el usuario queda con una sesión nueva iniciada automáticamente. | FR-059 a FR-069 | Usuario, 2026-11-26 |
| BR-014 | Cuando `identity-and-accounts` avisa la baja (desactivación, inicio del borrado o borrado) de una cuenta, se cierran todas sus sesiones. | FR-058, FR-103 | Usuario, 2026-11-26; Usuario, 2026-12-06 (confirmación idempotente) |
| BR-015 | El cierre de sesión cierra solo la sesión indicada; sin indicación, el usuario elige cuál en la confirmación. | FR-054 a FR-057 | Usuario, 2026-11-26 |
| BR-016 | Avisos de seguridad por correo: navegador nuevo (un navegador es conocido durante 90 días desde la última autenticación con credenciales de esa cuenta en él), bloqueo por intentos, cambio de contraseña e inscripción de factor. | FR-072 a FR-075 | Usuario, 2026-11-26 |
| BR-017 | Si `identity-and-accounts` o `authorization` no responden, se falla cerrado (página de error). Si falla el correo de un código, se ofrecen los otros factores inscritos; nunca se omite el segundo factor. Si falla un aviso de seguridad, el flujo continúa sin reintento y se audita. | FR-039, FR-089, FR-090 | Usuario, 2026-11-26 |
| BR-018 | `login_hint` prellena el identificador y elige la sesión de esa cuenta si existe; uno mal formado se ignora. En la verificación de dispositivo hay confirmación con el nombre del cliente y los scopes, con rechazar destacado, y 5 `user_code` inválidos en 5 minutos por IP bloquean esa IP 300 segundos. El servicio de autenticación solo atiende la página de verificación; `authorization` atiende el resto del flujo RFC 8628. | FR-014, FR-015, FR-077 a FR-084 | Usuario, 2026-11-26 |
| BR-019 | `authorization` y el servicio de autenticación se pasan el control por redirección del navegador con el identificador opaco de la solicitud pendiente. | FR-001 a FR-005 | Usuario, 2026-11-26 |
| BR-020 | Una sesión cerrada o expirada deja de ser válida de inmediato y se borra cuando `authorization` confirma el aviso de cierre. Los eventos de auditoría (con IP y navegador) se conservan indefinidamente, como en los demás contextos. | FR-051, FR-085, NFR-010 | Usuario, 2026-11-26 |
| BR-021 | Las pantallas las sirve `identity-web` en el mismo origen, solo en español, y requieren JavaScript. Este contexto entrega los pasos por una API JSON y sigue decidiendo cada paso. | FR-111 a FR-113, NFR-009, NFR-011 | Usuario, 2026-11-26; modificada por el usuario, 2027-01-01 |
| BR-022 | El administrador solo consulta la auditoría de este contexto. Consultar sesiones, cerrar sesiones de un usuario y desbloquear un usuario son propuestas sin planificar de `identity-and-accounts`. El administrador se autentica por `identity-and-accounts`. | FR-087, FR-088, FR-102 | Usuario, 2026-11-26 |
| BR-023 | La cuenta de la solicitud se determina por el `sub` de `id_token_hint`; si no hay, por `login_hint`; si no hay, por la única sesión válida del navegador. | FR-006 | Usuario, 2026-11-26 (OQ-006) |
| BR-024 | Inscribir un factor sobre una sesión `pwd` existente exige volver a introducir la contraseña. | FR-017 | Usuario, 2026-11-26 (OQ-007) |
| BR-025 | Reautenticar la misma cuenta en el mismo navegador conserva el `sid`; los tokens siguen ligados a esa sesión. | FR-047 | Usuario, 2026-11-26 (OQ-008) |
| BR-026 | Toda sesión que termina (cierre, baja de cuenta, recuperación de contraseña, cambio de contraseña o expiración) se avisa a `authorization`, que revoca sus tokens, incluidos los de `offline_access`. | FR-052, FR-053 | Usuario, 2026-11-26 (OQ-009) |
| BR-027 | En la recuperación, si el usuario usa el código por correo como segundo factor, se envía un código nuevo distinto del de recuperación. | FR-060, FR-091 | Usuario, 2026-11-26 (OQ-010) |
| BR-028 | Límites: la API de contraseñas filtradas se espera 2 segundos como máximo; la consulta de auditoría filtra por `sub`, tipo y rango de fechas, ordena por instante descendente y pagina de 100 en 100; el tiempo equivalente de BR-012 es una diferencia de p95 ≤ 50 ms. | FR-065, FR-087, NFR-006 | Usuario, 2026-11-26 (OQ-003, OQ-013, OQ-014) |
| BR-029 | Aclaraciones de la revisión: sin `acr_values` cualquier `acr` de la sesión sirve para SSO; una sesión `pwd` de un usuario con factor sube a `mfa` pidiendo solo el segundo factor, sin cambiar `auth_time`; tras la recuperación el `acr` refleja los factores verificados; el plazo de navegador conocido solo lo renueva la autenticación con credenciales; el límite de 3 códigos por correo es uno solo por cuenta para todos los propósitos; la ventana de 10 fallos es deslizante; una dependencia interna que no responde en 2 segundos se considera caída. | FR-007, FR-032, FR-068, FR-070, FR-074, FR-089, FR-090, FR-092 | Usuario, 2026-11-26 (revisión de historias) |
| BR-030 | Cambiar la contraseña desde las páginas de cuenta cierra todas las sesiones de la cuenta, incluida la actual, con la causa `cambio de contraseña`. | FR-052, FR-075, FR-101, FR-103 | Usuario, 2026-12-02 (BR-013 de `identity-and-accounts`); Usuario, 2026-12-06 (FR-103) |
| BR-031 | Cada versión nueva de los términos o de la política de datos se acepta antes de devolver un resultado, también con SSO. Rechazarla cancela solo esa solicitud: no se crea una sesión y la existente se conserva, con sus tokens; con `prompt=none` se devuelve `interaction_required`. | FR-096 a FR-100 | Usuario, 2026-12-02 (BR-015 de `identity-and-accounts`) y 2026-12-03 (OQ-015) |
| BR-032 | Se llega al autorregistro por el enlace «crear cuenta» o con `prompt=create`. El alta no crea una sesión: después, el usuario inicia sesión. Desde el autorregistro, el enlace «ya tengo cuenta / iniciar sesión» vuelve al inicio de sesión de la misma solicitud pendiente. | FR-022, FR-093 a FR-095, FR-104 | Usuario, 2026-12-02 (BR-027 de `identity-and-accounts`); Usuario, 2026-12-06 (vuelta con «ya tengo cuenta / iniciar sesión») |
| BR-033 | La consulta de auditoría exige un administrador con `acr` `mfa`; si le falta `mfa`, se responde según RFC 9470. | FR-102 | Usuario, 2026-12-02 (BR-021 de `identity-and-accounts`) |
| BR-034 | Los eventos de auditoría de inicio de sesión exitoso, fallo de credenciales o de factor, bloqueo, inscripción de factor, generación de códigos de respaldo, cambio de contraseña y cierre de sesión con causa se publican además en el `EventBus` con Transactional Outbox ([ADR-004](../../../adr/ADR-004-use-transactional-outbox-with-in-process-relay-for-guaranteed-integration.md), Aceptado): se guardan en el esquema propio en la misma transacción que la auditoría local, con un identificador del evento de origen único, y se entregan al menos una vez. La auditoría local sigue siendo la fuente de verdad. | FR-106 | Usuario, 2026-12-07 (SPEC de audit-and-security v0.2.0); BR-001 y BR-002 de `audit-and-security` |
| BR-035 | Bloqueo global de IP: antes de procesar una petición a los endpoints de inicio de sesión del usuario final (envío de identificador y contraseña, segundo factor, inscripción de factor, recuperación de contraseña y verificación de dispositivo), el servicio de autenticación pregunta a `audit-and-security` «¿IP bloqueada?» con 2 segundos de espera; si está bloqueada responde 429 con `Retry-After` igual a los segundos restantes y la pantalla de bloqueo de FR-071; ante error o tiempo agotado falla abierto (atiende la petición y lo registra en su log). El bloqueo por par (identificador, IP) de BR-011 se conserva. | FR-107, FR-108 | Usuario, 2026-12-07 (SPEC de audit-and-security v0.2.0); BR-009 y BR-011 de `audit-and-security`; Usuario, 2026-12-08 (OQ-016) |
| BR-036 | Todas las respuestas HTTP del servicio de autenticación, incluidas las pantallas, incluyen las cabeceras de seguridad comunes de BR-010 de `audit-and-security`; una pantalla puede endurecer su `Content-Security-Policy`, nunca relajarla. | FR-109 | Usuario, 2026-12-07 (SPEC de audit-and-security v0.2.0); BR-010 de `audit-and-security` |

### Flujos

**Decisión al recibir una solicitud pendiente**

```mermaid
flowchart TD
    A[Solicitud pendiente] --> B{¿Existe y está vigente?}
    B -->|No| E1[Página de error]
    B -->|Sí| CR{¿prompt=create y no vuelve de un alta?}
    CR -->|Sí| AL[Autorregistro en identity-and-accounts]
    CR -->|No| C[Determinar cuenta: id_token_hint → login_hint → única sesión]
    C --> D{¿prompt=select_account o varias sesiones sin hint?}
    D -->|Sí y prompt=none| R1[account_selection_required]
    D -->|Sí| S[Selección de cuenta]
    D -->|No| F{¿Sesión válida de la cuenta?}
    S --> F
    F -->|No y prompt=none| R2[login_required]
    F -->|No| L[Inicio de sesión]
    F -->|Sí| G{¿prompt=login o max_age superado?}
    G -->|Sí y prompt=none| R2
    G -->|Sí| L
    G -->|No| H{¿acr de la sesión entre los pedidos?}
    H -->|Sí| T{¿Términos vigentes aceptados?}
    T -->|Sí| OK[Devolver resultado]
    T -->|No y prompt=none| R3
    T -->|No| RA[Re-aceptación en identity-and-accounts]
    RA -->|Acepta| OK
    RA -->|Rechaza| CA[cancelado]
    H -->|No y prompt=none| R3[interaction_required]
    H -->|No, con factor| SU[Solo segundo factor: step-up] --> OK2
    H -->|No, sin factor| PW[Contraseña de nuevo] --> M[Inscripción de factor]
    L --> P{¿Contraseña correcta y cuenta activa?}
    P -->|No| L
    P -->|Sí| Q{¿Tiene factor?}
    Q -->|Sí| SF[Segundo factor] --> OK2[Credenciales completas]
    Q -->|No, pide mfa| M --> OK2
    Q -->|No, no pide mfa| OK2
    OK2 --> T
```

Tras unas credenciales completas, «Devolver resultado» incluye crear o actualizar la sesión.

**Secuencia con `authorization`**

```mermaid
sequenceDiagram
    participant N as Navegador
    participant AZ as authorization
    participant AU as authentication
    participant IA as identity-and-accounts
    N->>AZ: GET /authorize
    AZ->>AZ: Validar y guardar solicitud pendiente
    AZ-->>N: Redirigir a login con id de solicitud
    N->>AU: GET login?request=<id>
    AU->>AZ: Leer solicitud (prompt, max_age, acr_values, login_hint, sub)
    AU-->>N: Pantalla de inicio de sesión
    N->>AU: Identificador + contraseña
    AU->>IA: Buscar cuenta y verificar contraseña
    IA-->>AU: sub, estado, factores
    AU-->>N: Segundo factor
    N->>AU: Código
    AU->>IA: Comprobar TOTP o código de respaldo y términos aceptados
    IA-->>AU: válido; términos vigentes aceptados
    AU->>AU: Crear sesión (sid) y cookie
    AU->>AZ: Registrar resultado (sub, auth_time, acr, amr, sid)
    AU-->>N: Redirigir a authorization
    N->>AZ: Continuar (consentimiento y código)
```

**Ciclo de vida de una sesión**

```mermaid
stateDiagram-v2
    [*] --> Válida: autenticación completa
    Válida --> Válida: uso (SSO) o reautenticación
    Válida --> Expirada: inactividad o vida absoluta (BR-006)
    Válida --> Cerrada: cierre de sesión / baja de cuenta / recuperación o cambio de contraseña
    Expirada --> [*]: borrada (BR-020)
    Cerrada --> [*]: borrada y aviso a authorization
```

### Matriz CRUD

| Entidad | Usuario final | `authorization` | `identity-and-accounts` | Administrador | Servicio de autenticación |
| --- | --- | --- | --- | --- | --- |
| Solicitud pendiente | — | CRUD (dueño) | — | — | RU (lee parámetros, registra resultado) |
| Sesión | — (indirecto vía pantallas) | R (`sid` en el resultado) | — | — | CRUD |
| Navegador conocido | — | — | — | — | CRUD |
| Código por correo | — | — | — | — | CRUD |
| Contador de intentos y bloqueo | — | — | — | — | CRUD |
| Credenciales y factores | — | — | CRUD (dueño) | — | — (pide crear y actualizar) |
| Evento de auditoría | — | — | — | R | C |

## 12. Datos

| Entidad | Campo | Tipo | Obligatorio | Validación | Notas |
| --- | --- | --- | --- | --- | --- |
| Sesión | `sid` | texto opaco | sí | ≥ 128 bits aleatorios | Se entrega a `authorization`. |
| Sesión | valor de cookie | texto opaco | sí | ≥ 128 bits aleatorios; se guarda solo su hash | Rota en cada autenticación (FR-047). |
| Sesión | `sub` | texto | sí | De `identity-and-accounts` | — |
| Sesión | `auth_time` | fecha y hora UTC | sí | — | — |
| Sesión | `acr` | enumerado | sí | `pwd`, `mfa` | — |
| Sesión | `amr` | lista | sí | Valores de BR-005 | — |
| Sesión | recordarme | booleano | sí | — | BR-006 |
| Sesión | creada, último uso | fecha y hora UTC | sí | — | Inactividad y vida absoluta |
| Sesión | IP, navegador (user agent) | texto | sí | — | Dato personal; se borra con la sesión |
| Navegador conocido | identificador de navegador | texto opaco | sí | ≥ 128 bits aleatorios | Cookie persistente propia, 90 días |
| Navegador conocido | `sub`, último uso | texto, fecha y hora UTC | sí | — | Expira a los 90 días del último uso |
| Código por correo | cuenta, propósito | texto, enumerado | sí | Propósito: segundo factor, inscripción, recuperación | — |
| Código por correo | hash del código, expira, intentos, usado | — | sí | 6 dígitos; 10 min; ≤ 5 intentos | Nunca se guarda en claro |
| Código por correo | envíos recientes | contador por cuenta | sí | ≤ 3 en 15 min | BR-008 |
| Intentos fallidos | identificador, IP, fallos, ventana, bloqueado hasta | — | sí | 10 en 5 min → 300 s | BR-011 |
| Intentos de `user_code` | IP, fallos, ventana, bloqueado hasta | — | sí | 5 en 5 min → 300 s | BR-018 |
| Evento de auditoría | tipo, `sub`, `client_id`, `sid`, causa, IP, navegador, instante | — | tipo e instante sí | Sin secretos | Inmutable, indefinido |

- **Retención y privacidad:** la sesión (con IP y navegador) se borra cuando, tras cerrarse o expirar, `authorization` confirma el aviso (BR-020). Los registros de navegador conocido se borran a los 90 días de su último uso. Los códigos por correo se borran tras usarse, invalidarse o expirar. Los eventos de auditoría contienen IP y navegador, que son datos personales, y se conservan indefinidamente como en los demás contextos. A la API de contraseñas filtradas solo se envía el prefijo de 5 caracteres del SHA-1 (FR-064). Contraseñas, códigos, secretos TOTP, códigos de respaldo y valores de cookie nunca aparecen en logs ni en la auditoría (NFR-007).

## 13. Casos límite y manejo de errores

| Categoría | Caso | Comportamiento esperado | Requisito |
| --- | --- | --- | --- |
| Nulo / vacío | Identificador o contraseña vacíos | Mensaje «credenciales incorrectas» sin consultar a `identity-and-accounts`; cuenta como fallo | FR-024, FR-070 |
| Nulo / vacío | Solicitud pendiente inexistente o expirada | Página de error | FR-002 |
| Nulo / vacío | `login_hint` mal formado | Se ignora | FR-015 |
| Duplicados / idempotencia | Se pide un código nuevo por correo | El anterior queda invalidado | FR-031 |
| Duplicados / idempotencia | Mismo TOTP enviado dos veces en el mismo paso | El segundo se rechaza | FR-036 |
| Duplicados / idempotencia | Código de respaldo reutilizado | Se rechaza | FR-037 |
| Duplicados / idempotencia | `identity-and-accounts` repite un aviso de baja o una petición de cierre por cambio de contraseña ya procesados | Se confirma de nuevo; no hay sesiones que cerrar | FR-103 |
| Duplicados / idempotencia | El usuario vuelve atrás tras completar el flujo y reenvía el formulario | La solicitud pendiente ya tiene resultado; `authorization` decide (su FR-119) | FR-002 |
| Concurrencia | Dos pestañas inician sesión con la misma cuenta | Una sola sesión por cuenta y navegador; la segunda reautenticación actualiza la existente | FR-047 |
| Concurrencia | La cuenta se da de baja mientras el usuario está en el segundo factor | `identity-and-accounts` informa la cuenta como no activa; no se autentica | FR-025, FR-058 |
| Concurrencia | Cierre de sesión mientras otra pestaña usa la sesión para SSO | La sesión deja de ser válida; la otra pestaña pasa por el inicio de sesión | FR-056, FR-007 |
| Permisos / visibilidad | Cuenta desactivada con contraseña incorrecta | «Credenciales incorrectas» (no revela el estado) | FR-024 |
| Permisos / visibilidad | Cuenta pendiente con contraseña correcta | «Credenciales incorrectas» | FR-024 |
| Permisos / visibilidad | Administrador con un token sin `mfa` | 401 `insufficient_user_authentication` | FR-102 |
| Permisos / visibilidad | Sesión válida y términos nuevos sin aceptar | Re-aceptación; con `prompt=none`, `interaction_required` | FR-097, FR-100 |
| Permisos / visibilidad | Recuperación con identificador inexistente | Mismo mensaje que si existiera; no se envía correo | FR-059 |
| Permisos / visibilidad | Consulta de auditoría sin credenciales de administrador | 401 `unauthenticated` | FR-088 |
| Límites | Sexta cuenta en un navegador | Se pide cerrar una de las 5 | FR-050 |
| Límites | 4.º código por correo en 15 minutos | Rechazo con el tiempo de espera; en la recuperación, el mismo mensaje genérico sin envío | FR-032, FR-059 |
| Límites | 10.º fallo en 5 minutos | Bloqueo 300 s, 429, aviso de seguridad | FR-070 a FR-072 |
| Límites | `max_age=0` | Siempre reautentica | FR-009 |
| Límites | Contraseña de 7 o de 65 caracteres | Rechazada por la política | FR-062 |
| Límites | Sesión con «recordarme» usada por última vez hace 7 días y 1 minuto | Expirada | FR-049 |
| Fallo externo | `identity-and-accounts` no responde | Página de error | FR-089 |
| Fallo externo | `authorization` no responde | Página de error | FR-090 |
| Fallo externo | SMTP rechaza un código | Ofrecer otros factores inscritos; no autenticar | FR-039 |
| Fallo externo | SMTP rechaza un aviso de seguridad | El flujo continúa sin reintento; fallo auditado | FR-076 |
| Fallo externo | API de contraseñas filtradas no responde en 2 s | Lista local | FR-065 |
| Fallo externo | Solicitud pendiente expirada al terminar la recuperación | Sesión nueva creada; página de confirmación del cambio | FR-069 |
| Límites | La solicitud pendiente caduca (10 minutos, BR-026 de `authorization`) mientras el visitante hace el autorregistro | `identity-and-accounts` muestra la página que confirma el alta (su FR-085) y la persona vuelve a entrar desde la aplicación; no se vuelve a este contexto | FR-095; FR-085 de `identity-and-accounts` |
| Alternativa | El visitante abandona el autorregistro con «ya tengo cuenta / iniciar sesión» | Inicio de sesión de la misma solicitud pendiente, sin ceder otra vez el control al autorregistro | FR-104 |
| Límites | Una IP bloqueada por `audit-and-security` envía credenciales al inicio de sesión | 429 con `Retry-After` igual a los segundos que faltan del bloqueo y la pantalla de bloqueo de FR-071, sin verificar credenciales; igual en segundo factor, inscripción de factor, recuperación de contraseña y verificación de dispositivo | FR-107 |
| Fallo externo | `audit-and-security` no responde «¿IP bloqueada?» en 2 segundos o devuelve un error | Se atiende la petición como si la IP no estuviera bloqueada y se registra el fallo en el log | FR-108 |
| Fallo externo | El proceso termina después de confirmar la transacción y antes de entregar el evento a `audit-and-security` | El evento queda en el outbox del esquema propio y se entrega después, al menos una vez | FR-106 |

## 14. Requisitos no funcionales

| ID | Categoría | Requisito | Medida / umbral | Verificación |
| --- | --- | --- | --- | --- |
| NFR-001 | rendimiento | El servicio de autenticación deberá responder al envío de credenciales (incluida la verificación en `identity-and-accounts`) a tiempo. | p95 ≤ 500 ms a 50 solicitudes/s | prueba |
| NFR-002 | rendimiento | El servicio de autenticación deberá responder a las pantallas y decisiones que no verifican credenciales (SSO, selección de cuenta, formularios) a tiempo. | p95 ≤ 200 ms a 50 solicitudes/s | prueba |
| NFR-003 | disponibilidad | El servicio de autenticación deberá estar disponible. | 99,9 % mensual | análisis |
| NFR-004 | seguridad | El servicio de autenticación deberá atender solo por TLS. | 0 respuestas por HTTP sin TLS | prueba |
| NFR-005 | seguridad | La cookie de sesión deberá usar el prefijo `__Host-`, `HttpOnly`, `Secure` y `SameSite=Lax`, y `sid`, valores de cookie, códigos y secretos deberán generarse con un generador criptográfico. | ≥ 128 bits de entropía para `sid` y cookies; 100 % de cookies con esos atributos | inspección |
| NFR-006 | seguridad | El servicio de autenticación deberá responder en un tiempo equivalente para cuenta inexistente y contraseña incorrecta. | Diferencia de p95 ≤ 50 ms entre ambos casos en 1.000 intentos de cada uno (BR-028) | prueba |
| NFR-007 | privacidad | Las contraseñas, códigos, secretos TOTP, códigos de respaldo y valores de cookie no deberán aparecer en logs ni en la auditoría. | 0 apariciones en una búsqueda sobre logs y auditoría de las pruebas | inspección |
| NFR-008 | accesibilidad | removido (trasladado a NFR-001 de `identity-web`, v0.14.0) | — | — |
| NFR-009 | internacionalización | Los textos que entregue la API deberán estar en español. | 100 % de textos en español | inspección |
| NFR-010 | observabilidad | Los eventos de auditoría deberán conservarse indefinidamente y ser inmutables. | 0 eventos borrados o modificados; sin política de expiración | inspección |
| NFR-011 | seguridad | La API deberá exigir en toda petición que cambie estado el `Origin` del emisor y un token CSRF válido. La CSP de las pantallas es la NFR-003 de `identity-web`. | 100 % de las peticiones sin ellos rechazadas | prueba |

## 15. Interfaces y recursos externos

| Interfaz / recurso | Propósito | Enlace / contrato |
| --- | --- | --- |
| `authorization` (entrada) | Redirección con el identificador de la solicitud pendiente; lectura de `prompt`, `max_age`, `acr_values`, `login_hint`, `sub` de `id_token_hint`. | BR-019; OQ-001 de `authorization` |
| `authorization` (salida) | Resultado: `sub`, `auth_time`, `acr`, `amr`, `sid`, o `cancelado`, `login_required`, `account_selection_required`, `interaction_required`; confirmación y cierre de sesión; aviso de sesión cerrada con causa; decisión de dispositivo. | FR-003 a FR-005, FR-052, FR-057, FR-083, FR-084; OQ-005 |
| `consent-and-grants` (entrada) | ¿El navegador tiene una sesión válida de un `sub` dado? Respuesta sí o no. | FR-105; FR-012 de [SPEC de consent-and-grants](../consent-and-grants/SPEC.md) v0.2.0 |
| `identity-and-accounts` | Buscar cuenta por correo o `sub`; verificar contraseña; estado de la cuenta; listar factores; iniciar y confirmar la inscripción TOTP; guardar factor de correo; comprobar TOTP; guardar y marcar códigos de respaldo; guardar nueva contraseña; avisos de baja; petición de cierre por cambio de contraseña; autorregistro y vuelta desde él; términos; comprobar al administrador. | [SPEC de identity-and-accounts](../identity-and-accounts/SPEC.md): FR-028, FR-036 a FR-044, FR-049, FR-058 a FR-062, FR-083, FR-084, FR-100, FR-088, FR-089, FR-095, FR-096 |
| Servidor SMTP | Envío de códigos y avisos de seguridad. | Configuración del despliegue |
| API Have I Been Pwned (k-anonymity) | Comprobar contraseñas filtradas. | <https://haveibeenpwned.com/API/v3#PwnedPasswords> |
| Lista local de contraseñas filtradas | Respaldo de la API. | OQ-002 |
| RFC 6238 (TOTP), RFC 8176 (`amr`), RFC 8628 (dispositivo), RFC 10017 y RFC 10027 (BCP) | Normas de referencia. | Cabecera |
| `EventBus` (salida, Transactional Outbox) | Eventos de seguridad para `audit-and-security` | FR-106; [ADR-004](../../../adr/ADR-004-use-transactional-outbox-with-in-process-relay-for-guaranteed-integration.md) (Aceptado); BR-001 de [audit-and-security](../audit-and-security/SPEC.md) |
| «¿IP bloqueada?» de `audit-and-security` | Bloqueo global de IP en los endpoints de inicio de sesión | FR-107, FR-108; FR-025 y FR-029 de `audit-and-security` |
| Cabeceras de seguridad comunes | Cabeceras de toda respuesta HTTP | FR-109; FR-030 a FR-035 de `audit-and-security` |
| `identity-web` (navegador) | Pasos de acceso, recuperación y cierre de sesión | FR-111 a FR-113; [SPEC de identity-web](../../identity-web/SPEC.md) |

## 16. Consideraciones de entrega

- **Migración:** no hay datos previos; es un contexto nuevo.
- **Despliegue:** requiere que `authorization` aplique los cambios de la sección 8 (`amr`, `account_selection_required`, causas de cierre de sesión y flujo de dispositivo) y que `identity-and-accounts` ofrezca las capacidades de la sección 15. Configuración: servidor SMTP, URL de la API de contraseñas filtradas y lista local.
- **Dependencia de arquitectura:** FR-106 depende de [ADR-004](../../../adr/ADR-004-use-transactional-outbox-with-in-process-relay-for-guaranteed-integration.md) (Aceptado).
- **Reversión:** revertir una versión invalida, como mucho, las sesiones activas: los usuarios vuelven a iniciar sesión. Las credenciales no se pierden porque viven en `identity-and-accounts`. La auditoría se conserva.

## 17. Preguntas abiertas

| ID | Pregunta | Responsable | Bloquea | Estado |
| --- | --- | --- | --- | --- |
| OQ-001 | ¿Cuál es la forma exacta del contrato con `identity-and-accounts` (puertos, eventos, errores, formato del `sub`) para las capacidades de la sección 15? | Usuario / `identity-and-accounts` | Ninguno de comportamiento; la implementación de la sección 15 | respondida (2026-12-02): capacidades, errores y `sub` (UUID versión 4) en el SPEC de `identity-and-accounts`, secciones 10.1, 10.5, 10.6, 10.8 y 10.9. Los nombres de puertos y eventos se definen en el diseño. |
| OQ-002 | ¿Qué contiene la lista local de contraseñas filtradas, de dónde sale y cómo se actualiza? | Usuario | FR-065 | respondida (2027-01-01): las contraseñas más comunes de una lista pública, solo las que cumplen la política de BR-010 (las demás ya se rechazan). Va dentro del binario y se actualiza con cada versión. |
| OQ-003 | ¿Cuánto se espera a la API de contraseñas filtradas antes de usar la lista local? | Usuario | FR-065 | respondida (2026-11-26): 2 segundos. Aplicado en FR-065 y BR-028. |
| OQ-004 | ¿Qué formato tiene un teléfono válido como identificador (por ejemplo E.164)? | Usuario / `identity-and-accounts` | FR-015 | respondida (2026-12-02): el teléfono no es un identificador. Aplicado en FR-015 y BR-003. |
| OQ-005 | ¿Cómo especifica `authorization` el flujo de dispositivo RFC 8628 (`device_authorization_endpoint`, formato y vida del `user_code`, intervalo de sondeo, grant `device_code`, si pasa por `consent-and-grants`)? ¿Se exige también la re-aceptación de términos (FR-096 a FR-100) en la verificación del dispositivo? Decidido (2026-12-06): el consentimiento del flujo de dispositivo usa el mismo contrato de `consent-and-grants` (FR-009 de ese contexto, bloqueado por su OQ-001). | Usuario / `authorization` | FR-077 a FR-084 | abierta |
| OQ-006 | ¿Qué orden de prioridad tienen `id_token_hint`, `login_hint` y la única sesión del navegador para determinar la cuenta? | Usuario | FR-006 | respondida (2026-11-26): `id_token_hint` → `login_hint` → única sesión. Aplicado en FR-006 y BR-023. |
| OQ-007 | Con una sesión `pwd` válida de un usuario sin factor y una solicitud que pide `mfa`, ¿se inscribe el factor sin pedir de nuevo la contraseña? | Usuario | FR-017 | respondida (2026-11-26): se pide de nuevo la contraseña. Aplicado en FR-017 y BR-024. |
| OQ-008 | Al reautenticar la misma cuenta en el mismo navegador, ¿se conserva el `sid` (los tokens siguen ligados a la sesión) o se crea uno nuevo? | Usuario | FR-047 | respondida (2026-11-26): se conserva el `sid`. Aplicado en FR-047 y BR-025. |
| OQ-009 | Cuando una sesión expira por inactividad o vida absoluta, ¿se avisa a `authorization` para revocar sus tokens (RFC 10017 recomienda ligar los refresh tokens a la sesión)? | Usuario | FR-053 | respondida (2026-11-26): sí, también al expirar, incluidos los de `offline_access`. Aplicado en FR-053 y BR-026. |
| OQ-010 | En la recuperación, si el único factor del usuario es el código por correo, ¿qué segundo factor se pide (se acepta el mismo canal, se exige TOTP o código de respaldo)? | Usuario | FR-060 | respondida (2026-11-26): otro código por correo distinto del de recuperación. Aplicado en FR-060, FR-091 y BR-027. |
| OQ-011 | Si la solicitud pendiente expiró al terminar la recuperación, ¿se muestra una página de confirmación o la página de error? | Usuario | FR-069 | respondida (2026-11-26): página de confirmación con la sesión nueva creada. Aplicado en FR-069. |
| OQ-012 | Si falla el envío de un aviso de seguridad, ¿el flujo continúa (y se audita) o se reintenta? | Usuario | FR-076 | respondida (2026-11-26): continuar sin reintento y auditar. Aplicado en FR-076 y BR-017. |
| OQ-013 | ¿Qué filtros y paginación tiene la consulta de auditoría del administrador (por ejemplo `sub`, tipo, rango de fechas; páginas de 100)? | Usuario | FR-087 | respondida (2026-11-26): `sub`, tipo, rango de fechas; orden descendente; páginas de 100. Aplicado en FR-087 y BR-028. |
| OQ-014 | ¿Cómo se mide el «tiempo de respuesta equivalente» entre cuenta inexistente y contraseña incorrecta? | Usuario | NFR-006 | respondida (2026-11-26): diferencia de p95 ≤ 50 ms en 1.000 intentos. Aplicado en NFR-006 y BR-028. |
| OQ-015 | Si el usuario rechaza los términos nuevos mientras tiene una sesión existente (SSO), ¿esa sesión sigue válida o se cierra? | Usuario | FR-099 | respondida (2026-12-03): se conserva y se vuelve a preguntar en la siguiente solicitud. Aplicado en FR-099 y BR-031. |
| OQ-016 | El bloqueo global de IP de `audit-and-security` aplica a «los endpoints de inicio de sesión del usuario final» (BR-009 de ese contexto). ¿Qué endpoints exactos incluye (envío de identificador y contraseña, segundo factor, inscripción de factor, recuperación de contraseña, verificación de dispositivo) y qué ve el usuario en el navegador con la respuesta 429: la pantalla de bloqueo de FR-071, otra pantalla o ninguna? | Usuario / `audit-and-security` | FR-107 | respondida (2026-12-08): aplica a todos los endpoints de la pregunta (envío de identificador y contraseña, segundo factor, inscripción de factor, recuperación de contraseña y verificación de dispositivo); el usuario ve la pantalla de bloqueo de FR-071 con el código 429 y `Retry-After`. Aplicado en FR-107 y BR-035 (la parte de dispositivo sigue sujeta a OQ-005). |

## 18. Trazabilidad

### Requisitos → historias de usuario

| Requisitos | Historias | Estado |
| --- | --- | --- |
| FR-001 a FR-005 | [US-001](user-stories/US-001-authorization-contract.md) | cubierto |
| FR-006 a FR-016, FR-018 a FR-021, FR-092 | [US-002](user-stories/US-002-account-resolution-sso-and-prompt.md) | cubierto |
| FR-022 a FR-028 | [US-003](user-stories/US-003-password-login.md) | cubierto |
| FR-029 a FR-039 | [US-004](user-stories/US-004-second-factor.md) | cubierto |
| FR-017, FR-040 a FR-045 | [US-005](user-stories/US-005-factor-enrollment-during-login.md) | cubierto |
| FR-046 a FR-051, FR-053, FR-110 | [US-006](user-stories/US-006-session-lifecycle.md) | cubierto |
| FR-052, FR-054 a FR-057 | [US-007](user-stories/US-007-logout.md) | cubierto |
| FR-058 | [US-008](user-stories/US-008-account-deactivation-closes-sessions.md) | cubierto |
| FR-103 | [US-008](user-stories/US-008-account-deactivation-closes-sessions.md), [US-018](user-stories/US-018-password-change-closes-sessions.md) | cubierto |
| FR-032 (recuperación), FR-059 a FR-069, FR-091 | [US-009](user-stories/US-009-password-recovery.md) | cubierto |
| FR-070 a FR-072 | [US-010](user-stories/US-010-failed-attempts-lockout.md) | cubierto |
| FR-073 a FR-076 | [US-011](user-stories/US-011-security-notifications.md) | cubierto |
| FR-077 a FR-084 | [US-012](user-stories/US-012-device-verification-page.md) | cubierto (bloqueado por OQ-005) |
| FR-085 a FR-088 | [US-013](user-stories/US-013-audit-trail-and-admin-query.md) | cubierto (decisión de dispositivo de FR-085 bloqueada por OQ-005) |
| FR-089, FR-090 | [US-014](user-stories/US-014-fail-closed-dependencies.md) | cubierto (parte de dispositivo de FR-090 bloqueada por OQ-005) |
| FR-093 a FR-095, FR-104 | [US-016](user-stories/US-016-self-registration-handoff.md) | cubierto |
| FR-096 a FR-100 | [US-017](user-stories/US-017-terms-re-acceptance.md) | cubierto |
| FR-101 | [US-018](user-stories/US-018-password-change-closes-sessions.md) | cubierto |
| FR-102 | [US-013](user-stories/US-013-audit-trail-and-admin-query.md) | cubierto |
| FR-105 | [US-019](user-stories/US-019-session-check-for-consent.md) | cubierto |
| BR-002 | [US-003](user-stories/US-003-password-login.md) | cubierto |
| BR-030 | [US-007](user-stories/US-007-logout.md), [US-011](user-stories/US-011-security-notifications.md), [US-018](user-stories/US-018-password-change-closes-sessions.md) | cubierto |
| BR-031 | [US-017](user-stories/US-017-terms-re-acceptance.md) | cubierto |
| BR-032 | [US-016](user-stories/US-016-self-registration-handoff.md) | cubierto |
| BR-033 | [US-013](user-stories/US-013-audit-trail-and-admin-query.md) | cubierto |
| NFR-001 a NFR-011 | [US-015](user-stories/US-015-quality-and-non-functional.md) | cubierto (NFR-008 removido, v0.14.0) |
| FR-106 a FR-109, BR-034 a BR-036 | [US-020](user-stories/US-020-audit-and-security-integration.md) | cubierto (parte de verificación de dispositivo de FR-107 bloqueada por OQ-005) |
| FR-111 a FR-113, BR-021 | [US-021](user-stories/US-021-step-api-for-identity-web.md) | cubierto |

### Índice de propuestas

| ID | Título | Estado |
| --- | --- | --- |
| [PROP-001](proposals/PROP-001-sms-otp.md) | Código de un solo uso por SMS | propuesta |
| [PROP-002](proposals/PROP-002-passkeys-webauthn.md) | Passkeys / WebAuthn | propuesta |
| [PROP-003](proposals/PROP-003-federated-login.md) | Inicio de sesión social o federado | propuesta |
| [PROP-004](proposals/PROP-004-ciba-and-qr-cross-device-login.md) | CIBA e inicio de sesión entre dispositivos por QR | propuesta |
| [PROP-005](proposals/PROP-005-risk-based-authentication.md) | Autenticación adaptativa por riesgo | propuesta |
| [PROP-006](proposals/PROP-006-factor-self-management.md) | Gestión de factores fuera del inicio de sesión | propuesta |

Propuestas sin planificar en `identity-and-accounts` (BR-022): [PROP-001](../identity-and-accounts/proposals/PROP-001-admin-query-user-sessions.md), [PROP-002](../identity-and-accounts/proposals/PROP-002-admin-close-user-sessions.md), [PROP-003](../identity-and-accounts/proposals/PROP-003-admin-unlock-user.md).

## 19. Registro de cambios

| Versión | Fecha | Cambio | Autor |
| --- | --- | --- | --- |
| 0.1.0 | 2026-11-26 | Encabezado inicial | `briancastro-bc` |
| 0.2.0 | 2026-11-26 | Primer borrador completo tras 10 rondas de entrevista: 90 FR, 22 BR, 11 NFR y 14 preguntas abiertas | Usuario y Claude |
| 0.3.0 | 2026-11-26 | Respuestas a OQ-003 y OQ-006 a OQ-014. Modificados FR-006, FR-017, FR-047, FR-052, FR-053, FR-057, FR-060, FR-065, FR-069, FR-076, FR-087 y NFR-006; añadidos FR-091 y BR-023 a BR-028 | Usuario y Claude |
| 0.4.0 | 2026-11-26 | División MVP / fuera del alcance aprobada: 15 historias y 6 propuestas (más 3 sin planificar en `identity-and-accounts`); trazabilidad completa. Aclaraciones de la revisión de historias: añadidos FR-092 y BR-029; modificados FR-007, FR-032, FR-068, FR-070, FR-074, FR-085, FR-088 a FR-090, BR-008 y BR-016; corregida la respuesta de OQ-011 | Usuario y Claude |
| 0.5.0 | 2026-11-26 | FR-032: en la recuperación, el límite de envíos no se revela (mismo mensaje genérico de FR-059; BR-012). US-004, US-010 y US-011 re-aprobadas | Usuario y Claude |
| 0.6.0 | 2026-12-03 | Cambios exigidos por el SPEC de `identity-and-accounts`: OQ-001 y OQ-004 respondidas; el identificador es solo el correo; TOTP comprobado por `identity-and-accounts`. Añadidos FR-093 a FR-102 y BR-030 a BR-033; modificados FR-007, FR-015, FR-021, FR-022, FR-024, FR-025, FR-035, FR-036, FR-042, FR-052, FR-058, FR-075, FR-085, FR-088, BR-001, BR-003, BR-009, BR-012, BR-014, BR-022 y BR-026. Añadidas US-016 a US-018; Abierta OQ-015. US-002 a US-005, US-007, US-008, US-011 y US-013 pendientes de re-aprobación | Usuario y Claude |
| 0.7.0 | 2026-12-03 | Respondida OQ-015: modificados FR-099 y BR-031, y ampliada US-017. Confirmados por el usuario FR-085, FR-094 y FR-095 | Usuario y Claude |
| 0.8.0 | 2026-12-06 | Revisión interactiva de historias (Usuario, 2026-12-06). Añadidos FR-103 (confirmar de nuevo un aviso de baja o una petición de cierre repetidos, como FR-107 de `authorization`) y FR-104 (volver del autorregistro con «ya tengo cuenta / iniciar sesión», FR-100 de `identity-and-accounts`); modificados BR-014, BR-030 y BR-032 (aplica a). Decisión sin cambio de comportamiento: si la solicitud pendiente caduca durante el autorregistro, `identity-and-accounts` muestra su página de confirmación (FR-085) y la persona vuelve a entrar desde la aplicación; añadido el caso límite. OQ-005 amplía su pregunta: re-aceptación de términos en la verificación del dispositivo. US-002, US-003, US-004, US-005, US-007, US-008, US-011, US-016, US-017 y US-018 aprobadas (pasan a `ready`); US-013 aprobada, sigue en `draft` por OQ-005. En US-013, `acr_values="mfa"` va entre comillas como en FR-102 | Usuario y Claude |
| 0.9.0 | 2026-12-06 | Cambio exigido por el SPEC de `consent-and-grants` v0.2.0 (sección 16 de ese contexto; Usuario, 2026-12-06 (SPEC de consent-and-grants v0.2.0)). Añadido FR-105 (responder a `consent-and-grants` si el navegador tiene una sesión válida de un `sub` dado; FR-012 de ese contexto). OQ-005 anota que el consentimiento del flujo de dispositivo usa el mismo contrato (sigue abierta). Actualizados actores, dependencias, interfaces y trazabilidad; añadida US-019 | Usuario y Claude |
| 0.10.0 | 2026-12-07 | Cambios exigidos por el SPEC de `audit-and-security` v0.2.0 (sección 16 de ese contexto; Usuario, 2026-12-07 (SPEC de audit-and-security v0.2.0)): añadidos FR-106 (publicación de los eventos de seguridad por el `EventBus` con Transactional Outbox, [ADR-004](../../../adr/ADR-004-use-transactional-outbox-with-in-process-relay-for-guaranteed-integration.md), Propuesto), FR-107 y FR-108 (bloqueo global de IP en los endpoints de inicio de sesión, con falla abierta; FR-107 bloqueado por la nueva OQ-016), FR-109 (cabeceras de seguridad comunes), BR-034 a BR-036 y OQ-016. `audit-and-security` añadido como actor interno. Actualizados glosario, dependencias, casos límite, interfaces, entrega y trazabilidad; añadida US-020 | Usuario y Claude |
| 0.10.1 | 2026-12-08 | Respuesta a OQ-016 (Usuario, 2026-12-08): el bloqueo global de IP aplica al envío de identificador y contraseña, al segundo factor, a la inscripción de factor, a la recuperación de contraseña y a la verificación de dispositivo, con la pantalla de bloqueo de FR-071, el código 429 y `Retry-After`. FR-107 desbloqueado y modificado (la parte de dispositivo sigue sujeta a OQ-005, como FR-085 y FR-090); BR-035 modificada. US-020 actualizada; sigue en `draft` por OQ-005 en la parte de dispositivo | Usuario y Claude |
| 0.10.2 | 2026-12-09 | ADR-004 pasa de Propuesto a Aceptado en las citas (Usuario, 2026-12-09). Sin cambios de comportamiento. | Usuario |
| 0.11.0 | 2026-12-16 | El secreto TOTP lo genera y guarda (pendiente) `identity-and-accounts`, no este contexto (Usuario, 2026-12-16; alinea el SPEC con la implementación). Modificados FR-041, FR-042, BR-009 y la interfaz con `identity-and-accounts`. US-005 re-aprobada el 2026-12-16 | Usuario y Claude |
| 0.12.0 | 2026-12-16 | Usuario, 2026-12-16: una sesión cerrada se borra tras confirmarse el aviso a `authorization` (FR-051, BR-020) y las sesiones presentadas se reasocian al nuevo identificador de navegador (añadido FR-110). US-006 y US-007 re-aprobadas el 2026-12-16 | Usuario y Claude |
| 0.12.1 | 2027-01-01 | El usuario aprueba US-019, ya implementada (pasa a `ready`; Usuario, 2027-01-01). Sin cambios de comportamiento. | Usuario |
| 0.13.0 | 2027-01-01 | Respondida OQ-002 (Usuario, 2027-01-01): contenido, origen y actualización de la lista local de contraseñas filtradas. FR-065 desbloqueado; US-009 pasa a `ready`. | Usuario y Claude |
| 0.14.0 | 2027-01-01 | Las pantallas pasan a `identity-web` ([ADR-006](../../../adr/ADR-006-serve-identity-ui-apart-from-the-oidc-engine-on-one-origin.md), Propuesto): añadidos FR-111 a FR-113 y US-021; modificadas BR-021, NFR-009 y NFR-011; NFR-008 se traslada. US-015 vuelve a `draft` hasta su re-aprobación. Pendiente de aprobación. | Usuario y Claude |
| 0.14.1 | 2027-01-01 | El usuario aprueba los cambios de v0.14.0; US-021 y US-015 pasan a `ready` (Usuario, 2027-01-01). Sin cambios de comportamiento. | Usuario |
| 0.15.0 | 2027-01-01 | Al integrar `feat/oidc-release`: FR-067 y FR-101 recogen que cambiar o recuperar la contraseña también anula los inicios de sesión a medias, ya implementado en esa rama. Pendiente de aprobación. | Usuario y Claude |
| 0.15.1 | 2027-01-01 | Retiradas las pantallas HTML (FR-113), con la aprobación del usuario: BR-021 ya no menciona su convivencia. | Usuario y Claude |
