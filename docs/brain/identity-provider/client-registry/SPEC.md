# SPEC: client-registry (registro dinámico de clientes OAuth 2.0 / OpenID Connect)

| Campo | Valor |
| --- | --- |
| Estado | en revisión |
| Versión | 0.10.4 |
| Responsable | `briancastro-bc` |
| Última actualización | 2027-01-01 |
| Relacionado | [README del Identity Provider](../README.md), [README del resource-server](../../resource-server/README.md), [RFC 6749](https://www.rfc-editor.org/rfc/rfc6749), [RFC 7591](https://www.rfc-editor.org/rfc/rfc7591), [RFC 7592](https://www.rfc-editor.org/rfc/rfc7592), [OpenID Connect Dynamic Client Registration 1.0](https://openid.net/specs/openid-connect-registration-1_0.html), [RFC 8252](https://www.rfc-editor.org/rfc/rfc8252), [RFC 9470](https://www.rfc-editor.org/rfc/rfc9470), [SPEC de identity-and-accounts](../identity-and-accounts/SPEC.md), [SPEC de consent-and-grants](../consent-and-grants/SPEC.md) v0.2.0, [SPEC de audit-and-security](../audit-and-security/SPEC.md) v0.2.0, [ADR-004](../../../adr/ADR-004-use-transactional-outbox-with-in-process-relay-for-guaranteed-integration.md) |

**Convenciones del documento.**

- Los requisitos usan la sintaxis EARS en español: "Cuando…", "Mientras…", "Si…, entonces…", "Donde…", siempre con "deberá".
- "El registro" es el sistema que describe este documento: el bounded context `client-registry` del Identity Provider.
- Un requisito marcado **(bloqueado por OQ-xxx)** no se puede implementar ni verificar hasta resolver esa pregunta abierta (sección 17).
- Los nombres de campos y valores del protocolo (`client_id`, `grant_types`, `invalid_client_metadata`, etc.) se escriben tal como los definen las RFC, sin traducir.

## 1. Resumen

El registro de clientes permite que una aplicación (un **cliente**) se dé de alta en el Identity Provider de Yimall, obtenga sus credenciales y gestione después su propio registro. Cumple la RFC 7591 (registro dinámico), la RFC 7592 (gestión del cliente registrado) y los metadatos de OpenID Connect Dynamic Client Registration 1.0. Lo usan las aplicaciones propias de Yimall y los integradores externos. Un administrador supervisa el ciclo de vida de los clientes mediante una API de administración. El resultado es que ningún cliente se configura a mano y que cada cliente queda registrado con un nivel de confianza, un estado y un historial auditable.

## 2. Planteamiento del problema

La RFC 6749 exige que el cliente se registre ante el servidor de autorización antes de iniciar el protocolo, pero deja fuera de su alcance cómo se hace ese registro:

> Before initiating the protocol, the client registers with the authorization server. The means through which the client registers with the authorization server are beyond the scope of this specification but typically involve end-user interaction with an HTML registration form.
>
> Client registration does not require a direct interaction between the client and the authorization server. When supported by the authorization server, registration can rely on other means for establishing trust and obtaining the required client properties (e.g., redirection URI, client type). For example, registration can be accomplished using a self-issued or third-party-issued assertion, or by the authorization server performing client discovery using a trusted channel.
>
> — RFC 6749, sección 2

El Identity Provider de Yimall es propio y no depende de un proveedor externo, así que necesita su propio mecanismo de registro. Sin él:

- cada aplicación propia de Yimall (app móvil, panel web, backends) tendría que configurarse a mano, con errores y sin trazabilidad;
- los integradores externos no tendrían una forma estándar de conectar sus aplicaciones;
- no habría control sobre quién puede obtener capacidades sensibles, como el acceso máquina a máquina, ni forma de suspender o revocar un cliente.

**Objetivos de este trabajo:**

1. Ofrecer un registro estándar (RFC 7591, RFC 7592 y OpenID Connect Dynamic Client Registration 1.0) para clientes propios y de terceros.
2. Distinguir clientes propios de clientes de terceros mediante un nivel de confianza que solo asigna el administrador.
3. Restringir las capacidades del registro abierto y reservar el acceso máquina a máquina a quien tenga un initial access token.
4. Permitir al administrador supervisar, suspender, reactivar y revocar clientes, con auditoría completa.

## 3. Objetivos y métricas de éxito

| Objetivo | Métrica | Meta | Cómo se mide |
|---|---|---|---|
| Ningún cliente propio se configura a mano | Porcentaje de clientes propios de Yimall registrados por el protocolo de registro | 100 % | Inventario de clientes propios contra los eventos de registro en la auditoría |
| Conformidad con los estándares | Porcentaje de pruebas de conformidad de las RFC 7591 y 7592 que pasan | 100 % | Ejecución de la suite de conformidad (la suite exacta es la pregunta OQ-019) |

## 4. No objetivos

Estos temas no los resuelve este bounded context, ni ahora ni después; los resuelven otros contextos del Identity Provider:

- Autenticar a los usuarios finales (contextos `identity-and-accounts` y autenticación).
- Pedir y registrar el consentimiento del usuario (contexto `consent-and-grants`).
- Emitir, validar o revocar tokens de acceso, de actualización o ID tokens, y exigir PKCE en el flujo de autorización (contexto `authorization`).
- Generar y rotar las claves de firma del Identity Provider (contexto `key-management`).

## 5. Alcance

### Dentro del alcance (MVP)

- Registro de clientes por el endpoint de registro (RFC 7591), en dos modalidades: **registro abierto** (sin credencial) y **registro con token** (con initial access token).
- Tipos de cliente: aplicación nativa o móvil, aplicación web de navegador (SPA), aplicación web con servidor y cliente máquina a máquina.
- Métodos de autenticación del cliente: `none`, `client_secret_basic`, `client_secret_post` y `private_key_jwt`.
- Grant types: `authorization_code`, `refresh_token` y `client_credentials`.
- Metadatos de OpenID Connect Dynamic Client Registration 1.0, incluidos los de cifrado y de request objects, con `subject_type` solo `public`.
- Validación estricta de redirect URIs según la RFC 8252, más `http://localhost` para clientes web.
- Recorte de scopes según el catálogo de scopes y el nivel de confianza.
- Límite de 5 registros por hora por dirección IP, sumando los abiertos y los con token.
- Gestión del cliente registrado (RFC 7592): leer, actualizar y eliminar su registro con el registration access token, que rota en cada actualización.
- API de administración: emitir initial access tokens, consultar clientes, suspender, reactivar, revocar, promover a propio, degradar a tercero y rotar el `client_secret`.
- Auditoría de los eventos del ciclo de vida, conservada indefinidamente.

### Fuera del alcance

| Ítem | Propuesta |
|---|---|
| Software statements (RFC 7591, sección 2.3) | [PROP-001](proposals/PROP-001-software-statements.md) |
| Consola web de administración | [PROP-002](proposals/PROP-002-admin-web-console.md) |
| `subject_type` pairwise | [PROP-003](proposals/PROP-003-pairwise-subject-type.md) |
| Catálogo de scopes administrable por API | [PROP-004](proposals/PROP-004-scope-catalog-admin-api.md) |
| Grant types `implicit` y `password` (el MVP los rechaza, FR-017 y FR-018) | [PROP-005](proposals/PROP-005-implicit-and-password-grants.md) |

## 6. Usuarios y actores

| Actor | Descripción | Permisos y capacidades |
|---|---|---|
| Integrador | Persona o software que registra un cliente. Puede ser un equipo de Yimall o un tercero. | Registrar clientes en registro abierto. No puede pedir `client_credentials`. |
| Integrador con token | Integrador que presenta un initial access token válido. | Lo mismo que el integrador, y además registrar clientes con `client_credentials`. |
| Cliente registrado | La aplicación ya registrada, que se identifica con su registration access token. | Leer, actualizar y eliminar su propio registro mientras esté activo. No puede cambiar su nivel de confianza ni su estado salvo eliminándose. |
| Administrador | Persona que opera el Identity Provider. Se autentica mediante el contexto `identity-and-accounts`, fuera del alcance de este documento. | Emitir y revocar initial access tokens, consultar clientes y eventos de auditoría, suspender, reactivar, revocar, promover a propio, degradar a tercero y rotar el `client_secret`. No puede modificar los metadatos de un cliente (BR-018). |
| Contextos internos | Otros bounded contexts del Identity Provider (`authorization`, `consent-and-grants`, `audit-and-security`) que necesitan los datos de un cliente. | Consultar un cliente por `client_id` y verificar su credencial de forma síncrona, en el momento de cada operación (BR-019). `consent-and-grants` recibe además los avisos de revocación y de cambio de nivel de confianza de un cliente (FR-097 a FR-099). `audit-and-security` recibe por el `EventBus` los eventos de seguridad del registro y los avisos de suspensión, reactivación, revocación y eliminación de un cliente (FR-102, FR-103), y responde la consulta «¿IP bloqueada?» del endpoint de registro (FR-104). |

## 7. Glosario

| Término | Definición | Ejemplo |
|---|---|---|
| Cliente | Aplicación que pide acceso a recursos en nombre de un usuario o en nombre propio (RFC 6749). | La app móvil de Yimall. |
| `client_id` | Identificador único del cliente que emite el registro. Nunca se reutiliza. | `c8f1a2…` |
| `client_secret` | Secreto que emite el registro para que un cliente confidencial se autentique con `client_secret_basic` o `client_secret_post`. | Se entrega una sola vez. |
| Cliente público | Cliente que no puede guardar un secreto de forma segura; se registra con el método `none`. | App móvil, SPA. |
| Cliente confidencial | Cliente que puede guardar una credencial: usa `client_secret_basic`, `client_secret_post` o `private_key_jwt`. | Backend del panel web. |
| Cliente máquina a máquina | Cliente confidencial que usa el grant type `client_credentials`, sin usuario final. | Backend del bot de WhatsApp. |
| `application_type` | Metadato de OpenID Connect que indica si el cliente es `web` (por defecto) o `native`. Determina las reglas de redirect URIs. | `native` para la app móvil. |
| Nivel de confianza | Clasificación del cliente: **propio** (aplicación de Yimall) o **tercero** (de un integrador externo). Todo cliente nace como tercero. | Tras revisión, el administrador promueve la app móvil a propio. |
| Registro abierto | Registro sin initial access token. | Un integrador externo prueba su aplicación. |
| Registro con token | Registro que presenta un initial access token válido. | Alta del backend del bot. |
| Initial access token | Token que emite el administrador para autorizar un registro con token. Es de un solo uso y expira a las 24 horas. | |
| Registration access token | Token que recibe el cliente al registrarse para leer, actualizar y eliminar su registro (RFC 7592). Rota en cada actualización exitosa. | |
| Endpoint de registro | Dirección donde se registran clientes nuevos (RFC 7591). | |
| Endpoint de configuración del cliente | Dirección propia de cada cliente (`registration_client_uri`) donde lee, actualiza o elimina su registro (RFC 7592). | |
| Metadatos del cliente | Datos que describe el cliente al registrarse: redirect URIs, grant types, método de autenticación, nombre, etc. | |
| Redirect URI | Dirección a la que el servidor de autorización devuelve al usuario con el resultado de la autorización. | `https://panel.ejemplo.co/callback` |
| Loopback | Dirección local de la propia máquina (`127.0.0.1` o `[::1]`) usada por aplicaciones nativas (RFC 8252). | `http://127.0.0.1:51004/cb` |
| Esquema privado | Esquema de URI propio de una aplicación nativa, basado en un dominio invertido (RFC 8252). | `co.yimall.app:/callback` |
| Scope | Permiso con nombre que un cliente puede pedir. | `openid`, `profile` |
| Catálogo de scopes | Lista de scopes que existen y lista de los permitidos para cada nivel de confianza. Se define en la configuración del Identity Provider (BR-017, BR-021). | |
| Scopes base | Scopes que permite el nivel tercero: `openid`, `profile`, `email` y `offline_access` (BR-021). | |
| Recorte de scopes | Registrar solo los scopes pedidos que el nivel de confianza permite y devolver el resultado al cliente. | |
| Grant type | Forma en que un cliente obtiene tokens (RFC 6749). | `authorization_code` |
| Response type | Valor que el cliente usa en la solicitud de autorización. En el MVP solo existe `code`. | `code` |
| PKCE | Mecanismo que protege el código de autorización de los clientes públicos (RFC 7636). Lo exige el contexto `authorization`, no este. | |
| Método de autenticación del cliente | Forma en que el cliente prueba su identidad ante el endpoint de token (`token_endpoint_auth_method`). | `private_key_jwt` |
| `private_key_jwt` | Método en el que el cliente firma un JWT con su clave privada y el servidor lo verifica con las claves públicas registradas. | |
| JWT | JSON Web Token: estructura firmada (y opcionalmente cifrada) con datos en formato JSON. | |
| JWKS / `jwks` / `jwks_uri` | Conjunto de claves públicas del cliente, registrado por valor (`jwks`) o por referencia a una URL (`jwks_uri`). | |
| ID token | Token de OpenID Connect que describe la autenticación del usuario. | |
| Userinfo | Endpoint de OpenID Connect que devuelve datos del usuario. | |
| Request object | JWT con los parámetros de una solicitud de autorización (OpenID Connect). | |
| `subject_type` | Forma de calcular el identificador del usuario (`sub`) para un cliente. En el MVP solo `public`: el mismo `sub` para todos los clientes. | |
| RS256 / ES256 / EdDSA | Algoritmos de firma: RSA con SHA-256, ECDSA P-256 con SHA-256 y Edwards-curve con Ed25519 (RFC 8037). | |
| Estado del cliente | **Activo** (opera), **suspendido** (bloqueado de forma reversible) o **revocado** (bloqueado de forma definitiva). | |
| Promover / degradar | Cambiar el nivel de confianza de tercero a propio, o de propio a tercero. | |
| Rotar | Reemplazar una credencial por una nueva e invalidar la anterior. | |
| Origen del registro | Si el cliente se creó por registro abierto o por registro con token. | |
| Evento de auditoría | Registro inmutable de un cambio en el ciclo de vida de un cliente o de un initial access token. | |
| Hash | Transformación de una vía que permite comprobar un secreto sin guardarlo en claro. | |
| `ssf.manage` | Scope con el que un cliente confidencial gestiona su stream de señales de seguridad en `audit-and-security` (BR-013 y BR-020 de ese contexto). Excepción a BR-002, BR-003 y BR-021 (FR-100, FR-101). | — |
| Transactional Outbox | Patrón en el que el registro guarda el evento en su propio esquema, en la misma transacción que el cambio, y lo entrega después al menos una vez ([ADR-004](../../../adr/ADR-004-use-transactional-outbox-with-in-process-relay-for-guaranteed-integration.md), Aceptado). | — |
| Bloqueo global de IP | Prohibición temporal que decide `audit-and-security` para una IP atacante; el registro la consulta con «¿IP bloqueada?» (BR-009 de `audit-and-security`). | IP 203.0.113.7 bloqueada 1 hora |
| Cabeceras de seguridad comunes | Cabeceras HTTP que toda respuesta del Identity Provider incluye (BR-010 de `audit-and-security`). | `X-Content-Type-Options: nosniff` |

## 8. Supuestos, restricciones y dependencias

- **Supuestos:** N/A — no hay supuestos sin confirmar; lo no confirmado está en la sección 17.
- **Restricciones:**
	- El Identity Provider se construye en Rust con Cargo ([README](../README.md)).
	- Conformidad con la RFC 7591, la RFC 7592 y OpenID Connect Dynamic Client Registration 1.0.
	- Todos los endpoints de este contexto exigen TLS (RFC 7591, sección 3; RFC 7592, sección 2).
	- El catálogo de scopes se define en la configuración del Identity Provider; cambiarlo requiere un despliegue.
- **Dependencias:**
	- `identity-and-accounts`: autentica y autoriza al administrador (respuesta a OQ-006).
	- `authorization`: consulta de forma síncrona los datos y el estado del cliente, exige PKCE y niega el acceso a un cliente revocado (BR-019). Suspender un cliente bloquea la emisión de tokens y revoca para siempre los ya emitidos (BR-012 de `authorization`; respuesta a OQ-029).
	- `consent-and-grants`: consulta de forma síncrona el cliente (FR-085) y usa su nivel de confianza y su estado para decidir sobre el consentimiento: un cliente propio no pide consentimiento (BR-002 de `consent-and-grants`); un cliente no activo no recibe consentimiento, uno revocado pierde sus concesiones y un cambio de nivel de confianza las recorta a los scopes registrados vigentes (BR-008 de `consent-and-grants`). Recibe avisos de revocación y de cambio de nivel de confianza, con reintentos hasta que los confirme (FR-097 a FR-099; [SPEC de consent-and-grants](../consent-and-grants/SPEC.md) v0.2.0, FR-040, FR-042, FR-051 y FR-052).
	- `key-management`: catálogo de algoritmos de firma y cifrado que admite el Identity Provider ([SPEC de key-management](../key-management/SPEC.md), FR-030; resuelve OQ-003 y OQ-004).
	- `audit-and-security` ([SPEC de audit-and-security](../audit-and-security/SPEC.md) v0.2.0): recibe por el `EventBus` con Transactional Outbox ([ADR-004](../../../adr/ADR-004-use-transactional-outbox-with-in-process-relay-for-guaranteed-integration.md), Aceptado) los eventos de seguridad del registro y los avisos de suspensión, reactivación, revocación y eliminación de un cliente (FR-102, FR-103; BR-001 y FR-063 a FR-066 y FR-073 de ese contexto); responde «¿IP bloqueada?» para el endpoint de registro (FR-104, FR-105); define las cabeceras HTTP de seguridad comunes (FR-106); consulta el cliente de forma síncrona (FR-085; FR-037 de ese contexto); exige la excepción de `ssf.manage` (FR-100, FR-101; BR-020 de ese contexto).

## 9. Visión general de la solución

El registro ofrece tres interfaces:

1. **Endpoint de registro (RFC 7591).** Un integrador envía los metadatos de su cliente. Si no presenta un initial access token, es un registro abierto: el cliente nace como tercero y no puede usar `client_credentials`. Si presenta un initial access token válido, puede además registrar `client_credentials`; el token se consume en ese intento aunque la validación falle. Todo registro, abierto o con token, cuenta para el límite de 5 registros por hora por IP. En ambos casos, el registro valida los metadatos, recorta los scopes, crea el cliente activo y devuelve sus credenciales.
2. **Endpoint de configuración del cliente (RFC 7592).** El cliente registrado usa su registration access token para leer, actualizar o eliminar su registro. Cada actualización exitosa emite un registration access token nuevo. Eliminarse deja al cliente revocado.
3. **API de administración.** El administrador emite initial access tokens, consulta clientes, cambia su estado y su nivel de confianza y rota secretos.

Beneficios por actor:

- **Integrador:** se da de alta solo, con un estándar conocido y sin esperar a nadie.
- **Equipos de Yimall:** sus aplicaciones se registran por el mismo protocolo y el administrador las promueve a propias.
- **Administrador:** controla quién obtiene acceso máquina a máquina, puede cortar un cliente en cualquier momento y tiene trazabilidad completa.

### UX/UI

N/A — el MVP no tiene interfaz gráfica; las tres interfaces son API. La consola web es [PROP-002](proposals/PROP-002-admin-web-console.md).

## 10. Requisitos funcionales

### 10.1 Registro (RFC 7591)

| ID | Requisito | Justificación | Verificación |
|---|---|---|---|
| FR-001 | Cuando el endpoint de registro reciba una solicitud con metadatos válidos, el registro deberá crear un cliente en estado activo. | Alta del cliente (RFC 7591, sección 3). | prueba |
| FR-002 | Cuando el registro cree un cliente, deberá responder con código 201 y un cuerpo que incluya `client_id`, `client_id_issued_at`, `registration_access_token`, `registration_client_uri` y todos los metadatos registrados. | Respuesta exigida por la RFC 7591 (sección 3.2.1) y la RFC 7592 (sección 3). | prueba |
| FR-003 | Cuando el registro cree un cliente cuyo método de autenticación sea `client_secret_basic` o `client_secret_post`, deberá generar un `client_secret` e incluirlo en la respuesta con `client_secret_expires_at` igual a 0. | El secreto no expira (BR-007). | prueba |
| FR-004 | Cuando el registro cree un cliente cuyo método de autenticación sea `none` o `private_key_jwt`, no deberá generar un `client_secret`. | Esos métodos no usan secreto. | prueba |
| FR-005 | Cuando el registro cree un cliente, deberá asignarle el nivel de confianza tercero. | BR-001. | prueba |
| FR-006 | Cuando el registro cree un cliente, deberá guardar su origen del registro: abierto o con token. | Las actualizaciones posteriores dependen del origen (FR-040). | inspección |
| FR-007 | Cuando una solicitud de registro no incluya un initial access token, el registro deberá procesarla como registro abierto. | BR-002. | prueba |
| FR-008 | Cuando una solicitud de registro incluya un initial access token válido como token Bearer, el registro deberá procesarla como registro con token. | RFC 7591, sección 3; RFC 6750. | prueba |
| FR-009 | Cuando el registro cree un cliente mediante registro con token, deberá marcar el initial access token como usado. | BR-004. | prueba |
| FR-010 | Si una solicitud de registro incluye un initial access token inválido, expirado, ya usado o revocado, entonces el registro deberá responder con código 401 y el error `invalid_token` sin crear el cliente. | RFC 7591, sección 3; RFC 6750, sección 3.1; BR-004. | prueba |
| FR-011 | Si una solicitud de registro con un initial access token válido falla una validación de metadatos, entonces el registro deberá marcar el initial access token como usado. | BR-004 (respuesta a OQ-010). | prueba |
| FR-012 | Si el cuerpo de la solicitud de registro no es un objeto JSON válido, entonces el registro deberá responder con código 400 y el error `invalid_client_metadata`. | RFC 7591, sección 3.2.2. | prueba |
| FR-013 | Cuando una solicitud de registro incluya metadatos que el registro no reconoce, el registro deberá ignorarlos y no incluirlos en la respuesta. | RFC 7591, sección 2. | prueba |
| FR-014 | Si una solicitud de registro incluye el metadato `software_statement`, entonces el registro deberá responder con código 400 y el error `invalid_software_statement` sin crear el cliente. | Los software statements están fuera del MVP (PROP-001); respuesta a OQ-014. | prueba |

### 10.2 Grant types, response types y métodos de autenticación

| ID | Requisito | Justificación | Verificación |
|---|---|---|---|
| FR-015 | Cuando una solicitud de registro no incluya `grant_types`, el registro deberá asignar `["authorization_code"]`. | Valor por defecto de la RFC 7591, sección 2. | prueba |
| FR-016 | Cuando una solicitud de registro no incluya `response_types`, el registro deberá asignar `["code"]`. | Valor por defecto de la RFC 7591, sección 2. | prueba |
| FR-017 | Si `grant_types` contiene un valor distinto de `authorization_code`, `refresh_token` o `client_credentials`, entonces el registro deberá responder con código 400 y el error `invalid_client_metadata`. | BR-012. | prueba |
| FR-018 | Si `response_types` contiene un valor distinto de `code`, entonces el registro deberá responder con código 400 y el error `invalid_client_metadata`. | Sin `implicit` solo existe `code` (BR-012). | prueba |
| FR-019 | Si `grant_types` contiene `authorization_code` y `response_types` no contiene `code`, entonces el registro deberá responder con código 400 y el error `invalid_client_metadata`. | Coherencia exigida por la RFC 7591, sección 2.1. | prueba |
| FR-020 | Si `response_types` contiene `code` y `grant_types` no contiene `authorization_code`, entonces el registro deberá responder con código 400 y el error `invalid_client_metadata`. | Coherencia exigida por la RFC 7591, sección 2.1. | prueba |
| FR-021 | Si un registro abierto pide el grant type `client_credentials`, salvo en el caso de FR-101, entonces el registro deberá responder con código 400 y el error `invalid_client_metadata`. | BR-002; excepción de `ssf.manage` (FR-101; BR-020 de `audit-and-security`, Usuario, 2026-12-07 (SPEC de audit-and-security v0.2.0); Usuario, 2026-12-08). | prueba |
| FR-022 | Si una solicitud pide el grant type `client_credentials` con el método de autenticación `none`, entonces el registro deberá responder con código 400 y el error `invalid_client_metadata`. | Un cliente público no puede autenticarse sin usuario (BR-003). | prueba |
| FR-023 | Cuando una solicitud de registro no incluya `token_endpoint_auth_method`, el registro deberá asignar `client_secret_basic`. | Valor por defecto de la RFC 7591, sección 2. | prueba |
| FR-024 | Si `token_endpoint_auth_method` es distinto de `none`, `client_secret_basic`, `client_secret_post` o `private_key_jwt`, entonces el registro deberá responder con código 400 y el error `invalid_client_metadata`. | BR-015. | prueba |
| FR-025 | Si el método de autenticación es `private_key_jwt` y la solicitud no incluye `jwks` ni `jwks_uri`, entonces el registro deberá responder con código 400 y el error `invalid_client_metadata`. | Sin claves públicas no se puede verificar al cliente. | prueba |
| FR-026 | Si una solicitud incluye `jwks` y `jwks_uri` a la vez, entonces el registro deberá responder con código 400 y el error `invalid_client_metadata`. | La RFC 7591 (sección 2) prohíbe usar ambos. | prueba |
| FR-027 | Cuando el método de autenticación sea `private_key_jwt` y la solicitud no incluya `token_endpoint_auth_signing_alg`, el registro deberá aceptar los algoritmos RS256, ES256 y EdDSA. | BR-014. | prueba |
| FR-028 | Si `token_endpoint_auth_signing_alg` es distinto de RS256, ES256 y EdDSA, entonces el registro deberá responder con código 400 y el error `invalid_client_metadata`. | BR-014. | prueba |

### 10.3 Redirect URIs

| ID | Requisito | Justificación | Verificación |
|---|---|---|---|
| FR-029 | Si `grant_types` contiene `authorization_code` y la solicitud no incluye `redirect_uris` o la lista está vacía, entonces el registro deberá responder con código 400 y el error `invalid_redirect_uri`. | RFC 7591, sección 2; OpenID Connect Registration, sección 2. | prueba |
| FR-030 | Si un redirect URI no es una URI absoluta, entonces el registro deberá responder con código 400 y el error `invalid_redirect_uri`. | BR-016. | prueba |
| FR-031 | Si un redirect URI contiene un fragmento (`#`), entonces el registro deberá responder con código 400 y el error `invalid_redirect_uri`. | RFC 6749, sección 3.1.2. | prueba |
| FR-032 | Si un redirect URI contiene un comodín (`*`) en el host o en la ruta, entonces el registro deberá responder con código 400 y el error `invalid_redirect_uri`. | Se exige coincidencia exacta (BR-016). | prueba |
| FR-033 | Mientras `application_type` sea `web`, si un redirect URI no usa `https` y no es `http://localhost` (con o sin puerto), entonces el registro deberá responder con código 400 y el error `invalid_redirect_uri`. | BR-016. | prueba |
| FR-034 | Mientras `application_type` sea `native`, si un redirect URI no es `https`, no es un loopback `http` con `127.0.0.1` o `[::1]` y no usa un esquema privado, entonces el registro deberá responder con código 400 y el error `invalid_redirect_uri`. | BR-016; RFC 8252, secciones 7 y 8.3. | prueba |
| FR-035 | Cuando una solicitud de registro no incluya `application_type`, el registro deberá asignar `web`. | Valor por defecto de OpenID Connect Registration, sección 2. | prueba |
| FR-036 | Si `application_type` es distinto de `web` o `native`, entonces el registro deberá responder con código 400 y el error `invalid_client_metadata`. | OpenID Connect Registration, sección 2. | prueba |

### 10.4 Scopes

| ID | Requisito | Justificación | Verificación |
|---|---|---|---|
| FR-037 | Cuando una solicitud pida scopes, el registro deberá registrar solo los scopes que la lista del nivel de confianza tercero permite, más `ssf.manage` en un cliente confidencial (FR-100). | BR-006; BR-021 (excepción de `ssf.manage`, Usuario, 2026-12-07 (SPEC de audit-and-security v0.2.0); Usuario, 2026-12-08). | prueba |
| FR-038 | Cuando el registro recorte scopes, deberá devolver en el campo `scope` de la respuesta los scopes efectivamente registrados. | RFC 7591, sección 3.2.1. | prueba |
| FR-039 | Cuando una solicitud no pida scopes, el registro deberá asignar `openid`, `email` y `profile`, recortados según FR-037. | Scopes básicos, correo y nombre público, como los IdP comunes (respuesta a OQ-002); coinciden con los scopes base del nivel tercero (BR-021). | prueba |

### 10.5 Metadatos de OpenID Connect

| ID | Requisito | Justificación | Verificación |
|---|---|---|---|
| FR-040 | Si un cliente con origen abierto pide `client_credentials` en una actualización, entonces el registro deberá responder con código 400 y el error `invalid_client_metadata`. | BR-002 se mantiene después del registro. | prueba |
| FR-041 | Cuando una solicitud no incluya `id_token_signed_response_alg`, el registro deberá asignar RS256. | Valor por defecto de OpenID Connect Registration, sección 2. | prueba |
| FR-042 | Si `id_token_signed_response_alg` es distinto de RS256, ES256 y EdDSA, entonces el registro deberá responder con código 400 y el error `invalid_client_metadata`. | BR-014. | prueba |
| FR-043 | Cuando una solicitud no incluya `subject_type`, el registro deberá asignar `public`. | BR-013. | prueba |
| FR-044 | Si `subject_type` es distinto de `public`, entonces el registro deberá responder con código 400 y el error `invalid_client_metadata`. | BR-013; pairwise es PROP-003. | prueba |
| FR-045 | Si un metadato `*_encrypted_response_alg` o `request_object_encryption_alg` tiene un valor distinto de RSA-OAEP y RSA-OAEP-256, o un metadato `*_encrypted_response_enc` o `request_object_encryption_enc` tiene un valor distinto de A128CBC-HS256 y A256GCM, entonces el registro deberá responder con código 400 y el error `invalid_client_metadata`. | Catálogo de `key-management` (BR-002 de ese contexto; respuesta a OQ-003). | prueba |
| FR-046 | Si un metadato `*_encrypted_response_enc` o `request_object_encryption_enc` se incluye sin su metadato `*_alg` correspondiente, entonces el registro deberá responder con código 400 y el error `invalid_client_metadata`. | OpenID Connect Registration, sección 2. | prueba |
| FR-047 | Cuando una solicitud incluya un metadato `*_encrypted_response_alg` o `request_object_encryption_alg` sin su `*_enc`, el registro deberá asignar `A128CBC-HS256` como `enc`. | Valor por defecto de OpenID Connect Registration, sección 2; está admitido por `key-management` (respuesta a OQ-003). | prueba |
| FR-048 | Si una solicitud pide cifrado de ID token o de userinfo y no incluye `jwks` ni `jwks_uri`, entonces el registro deberá responder con código 400 y el error `invalid_client_metadata`. | El servidor cifra esas respuestas con las claves del cliente (OpenID Connect Registration, sección 2). Los request objects los cifra el cliente con las claves del servidor (OpenID Connect Core, sección 6.3.1), así que no exigen claves del cliente (respuesta a OQ-022). | prueba |
| FR-049 | Si `userinfo_signed_response_alg` o `request_object_signing_alg` tiene un valor distinto de `none`, RS256, ES256 y EdDSA, entonces el registro deberá responder con código 400 y el error `invalid_client_metadata`. | Respuesta a OQ-004; catálogo de `key-management` (BR-001 y BR-011 de ese contexto). | prueba |
| FR-050 | Si un valor de `request_uris` no es una URL absoluta, o no usa `https` mientras `request_object_signing_alg` sea `none` o no esté registrado, entonces el registro deberá responder con código 400 y el error `invalid_client_metadata`. | `request_uris` debe usar `https` salvo que el request object esté firmado de forma verificable por el servidor (OpenID Connect Registration, sección 2; Core, sección 6.2); respuesta a OQ-005. | prueba |
| FR-051 | Si un valor de `post_logout_redirect_uris` no es una URI absoluta, o usa `http` en un cliente público, entonces el registro deberá responder con código 400 y el error `invalid_client_metadata`. | Se admiten `https` y esquemas alternativos; `http` solo en clientes confidenciales (OpenID Connect RP-Initiated Logout, sección 3.1); respuesta a OQ-005. | prueba |
| FR-052 | Si `logo_uri`, `client_uri`, `policy_uri`, `tos_uri`, `jwks_uri` o `sector_identifier_uri` no es una URL absoluta, entonces el registro deberá responder con código 400 y el error `invalid_client_metadata`. | RFC 7591 y OpenID Connect Registration definen estos campos como URL. | prueba |

### 10.6 Límite del registro abierto

| ID | Requisito | Justificación | Verificación |
|---|---|---|---|
| FR-053 | Si una dirección IP intenta un registro después de haber completado 5 registros en la última hora, entonces el registro deberá responder con código 429 y la cabecera `Retry-After` sin crear el cliente. | BR-005. | prueba |
| FR-054 | Cuando una dirección IP complete un registro con token, el registro deberá contarlo para el límite de BR-005. | Respuesta a OQ-009. | prueba |

### 10.7 Gestión del cliente registrado (RFC 7592)

| ID | Requisito | Justificación | Verificación |
|---|---|---|---|
| FR-055 | Cuando un cliente activo lea su endpoint de configuración con un registration access token válido, el registro deberá responder con código 200 y todos sus metadatos registrados. | RFC 7592, sección 2.1. | prueba |
| FR-056 | Cuando el registro responda una lectura o una actualización, no deberá incluir el `client_secret`. | El secreto se guarda con hash (NFR-002). | prueba |
| FR-057 | Cuando un cliente activo envíe una actualización con un registration access token válido y metadatos válidos, el registro deberá reemplazar todos sus metadatos por los enviados. | La RFC 7592 (sección 2.2) define la actualización como reemplazo completo. | prueba |
| FR-058 | Cuando el registro procese una actualización, deberá aplicar las mismas validaciones del registro (FR-012 a FR-052). | Un cliente no puede obtener por actualización lo que el registro le negaría. | prueba |
| FR-059 | Si una actualización cambia el `client_id`, entonces el registro deberá responder con código 400 y el error `invalid_client_metadata`. | RFC 7592, sección 2.2. | prueba |
| FR-060 | Si una actualización incluye un `client_secret` que no coincide con el vigente, entonces el registro deberá responder con código 400 y el error `invalid_client_metadata`. | RFC 7592, sección 2.2. | prueba |
| FR-061 | Cuando el registro complete una actualización, deberá emitir un registration access token nuevo, incluirlo en la respuesta e invalidar el anterior. | BR-008. | prueba |
| FR-062 | Cuando una actualización cambie el método de autenticación de `none` o `private_key_jwt` a `client_secret_basic` o `client_secret_post`, el registro deberá generar un `client_secret` e incluirlo en la respuesta. | Consecuencia de FR-003. | prueba |
| FR-063 | Cuando una actualización cambie el método de autenticación a `none` o `private_key_jwt`, el registro deberá invalidar el `client_secret` vigente. | Consecuencia de FR-004. | prueba |
| FR-064 | Cuando un cliente confidencial solicite en una actualización la rotación de su `client_secret` mediante el mecanismo que resuelva OQ-007, el registro deberá generar un `client_secret` nuevo, incluirlo en la respuesta e invalidar el anterior de inmediato. **(bloqueado por OQ-007)** | BR-007. | prueba |
| FR-065 | Cuando un cliente activo solicite eliminar su registro con un registration access token válido, el registro deberá cambiar su estado a revocado y responder con código 204. | RFC 7592, sección 2.3; BR-009. | prueba |
| FR-066 | Cuando un cliente pase a revocado, el registro deberá invalidar su registration access token. | RFC 7592, sección 2.3. | prueba |
| FR-067 | Si una solicitud al endpoint de configuración del cliente no incluye un registration access token, o lo incluye inválido o de otro cliente, entonces el registro deberá responder con código 401 y el error `invalid_token`. | RFC 7592, secciones 2 y 3. | prueba |
| FR-068 | Si una solicitud al endpoint de configuración del cliente corresponde a un cliente revocado, entonces el registro deberá responder con código 401 y el error `invalid_token`. | Un cliente revocado deja de existir para la RFC 7592 (sección 2.3). | prueba |
| FR-069 | Mientras un cliente esté suspendido, si solicita leer, actualizar o eliminar su registro, entonces el registro deberá responder con código 403. | BR-011; RFC 7592, sección 2. | prueba |

### 10.8 API de administración

| ID | Requisito | Justificación | Verificación |
|---|---|---|---|
| FR-070 | Si una solicitud a la API de administración no está autenticada, entonces el registro deberá responder con código 401 y el error `unauthenticated`; si la hace alguien autenticado por `identity-and-accounts` que no es administrador, con código 403 y el error `forbidden`. En ambos casos, sin ejecutar la operación. El administrador sin `mfa` se rige por FR-096. | Solo el administrador opera la API (respuesta a OQ-006); códigos de BR-022 (respuesta a OQ-026). | prueba |
| FR-096 | Si el access token es válido y su cuenta es administradora activa, pero su `acr` no es `mfa`, entonces el registro deberá responder con código 401 y el error `insufficient_user_authentication`, también en `WWW-Authenticate` con `acr_values="mfa"`, sin ejecutar la operación. | BR-022; RFC 9470, sección 3; FR-095 de `identity-and-accounts` (Usuario, 2026-12-03). | prueba |
| FR-071 | Cuando el administrador solicite un initial access token, el registro deberá emitirlo y devolver su valor y su fecha y hora de expiración. | BR-004. | prueba |
| FR-072 | Cuando el registro emita un initial access token, deberá fijar su expiración en 24 horas desde la emisión. | BR-004. | prueba |
| FR-073 | Cuando el administrador consulte la lista de clientes, el registro deberá devolver para cada uno su `client_id`, `client_name`, estado, nivel de confianza, origen del registro y fecha de registro. | Supervisión. | prueba |
| FR-074 | Cuando el administrador consulte un cliente por `client_id`, el registro deberá devolver sus metadatos, su estado, su nivel de confianza y su origen del registro, sin el `client_secret`. | Supervisión; NFR-002. | prueba |
| FR-075 | Cuando el administrador suspenda un cliente activo, el registro deberá cambiar su estado a suspendido. | BR-009. | prueba |
| FR-076 | Cuando el administrador reactive un cliente suspendido, el registro deberá cambiar su estado a activo. | BR-009. | prueba |
| FR-077 | Cuando el administrador revoque un cliente activo o suspendido, el registro deberá cambiar su estado a revocado. | BR-009. | prueba |
| FR-078 | Si el administrador intenta cambiar el estado o el nivel de confianza de un cliente revocado, entonces el registro deberá responder con código 409 y el error `invalid_state_transition`, sin cambiar el cliente. | La revocación es definitiva (BR-009); código de BR-022. | prueba |
| FR-079 | Si el administrador pide una transición de estado que no existe (por ejemplo, reactivar un cliente activo), entonces el registro deberá responder con código 409 y el error `invalid_state_transition`, sin cambiar el estado. | BR-009; código de BR-022. | prueba |
| FR-080 | Cuando el administrador promueva un cliente tercero, el registro deberá cambiar su nivel de confianza a propio. | BR-001. | prueba |
| FR-081 | Cuando el administrador degrade un cliente propio, el registro deberá cambiar su nivel de confianza a tercero. | BR-001. | prueba |
| FR-082 | Cuando el registro cambie el nivel de confianza de un cliente, deberá recortar sus scopes registrados a la lista permitida del nuevo nivel. | Respuesta a OQ-008. | prueba |
| FR-083 | Cuando el administrador rote el `client_secret` de un cliente con método `client_secret_basic` o `client_secret_post`, el registro deberá generar uno nuevo, devolverlo una sola vez e invalidar el anterior de inmediato. | BR-007. | prueba |
| FR-084 | Si el administrador intenta rotar el `client_secret` de un cliente con método `none` o `private_key_jwt`, entonces el registro deberá responder con código 409 y el error `client_has_no_secret`, sin generar ningún secreto. | Esos clientes no tienen secreto; código de BR-022. | prueba |

### 10.9 Consulta para otros contextos

| ID | Requisito | Justificación | Verificación |
|---|---|---|---|
| FR-085 | Cuando un contexto interno consulte un cliente por `client_id`, el registro deberá devolver en ese momento sus metadatos, su estado y su nivel de confianza vigentes, sin el `client_secret`. | Contrato síncrono (respuesta a OQ-017; BR-019). | prueba |
| FR-086 | Cuando un contexto interno pida verificar un `client_secret`, el registro deberá responder en ese momento si coincide con el vigente del cliente. | Solo el registro conoce el hash del secreto; contrato síncrono (respuesta a OQ-017). | prueba |

### 10.10 Auditoría

| ID | Requisito | Justificación | Verificación |
|---|---|---|---|
| FR-087 | Cuando ocurra un registro, una actualización, una eliminación, una suspensión, una reactivación, una revocación, una promoción, una degradación o una rotación de `client_secret`, el registro deberá guardar un evento de auditoría. | Trazabilidad del ciclo de vida. | prueba |
| FR-088 | Cuando el registro emita, marque como usado o revoque un initial access token, deberá guardar un evento de auditoría. | Trazabilidad de los tokens. | prueba |
| FR-089 | El registro deberá incluir en cada evento de auditoría el tipo de evento, la fecha y hora, el actor (administrador, cliente o integrador) y el `client_id` o el identificador del initial access token afectado. | Que cada evento sea interpretable por sí solo. | inspección |

### 10.11 Requisitos añadidos al responder las preguntas abiertas

| ID | Requisito | Justificación | Verificación |
|---|---|---|---|
| FR-090 | Cuando el administrador revoque un initial access token sin usar, el registro deberá invalidarlo. | Respuesta a OQ-015; BR-004. | prueba |
| FR-091 | Cuando el administrador consulte los eventos de auditoría, el registro deberá devolverlos con los datos de FR-089. | Respuesta a OQ-016. | prueba |
| FR-092 | Si al registrar o actualizar un cliente su `jwks_uri` no es accesible o no contiene un conjunto de claves JWK válido, entonces el registro deberá responder con código 400 y el error `invalid_client_metadata`. | La validación ocurre al registrar (respuesta a OQ-020). | prueba |
| FR-093 | Cuando un cliente confidencial registre un valor `http` absoluto en `post_logout_redirect_uris`, el registro deberá aceptarlo. | El estándar admite `http` en clientes confidenciales solo si el servidor lo permite; el Identity Provider lo permite (respuesta a OQ-030). Los clientes públicos siguen limitados a `https` o esquemas alternativos (FR-051). | prueba |
| FR-094 | Si el administrador consulta, cambia de estado, cambia de nivel de confianza o rota el `client_secret` de un `client_id` inexistente, entonces el registro deberá responder con código 404 y el error `not_found`. | Respuesta a OQ-026; código de BR-022. | prueba |
| FR-095 | Cuando un contexto interno consulte un `client_id` inexistente, el registro deberá responder con un resultado «no encontrado», distinto de los datos de un cliente revocado. | El contexto que consulta decide la respuesta a su cliente (por ejemplo, `authorization` responde `invalid_client`); respuesta a OQ-026. | prueba |

### 10.12 Avisos a `consent-and-grants`

| ID | Requisito | Justificación | Verificación |
|---|---|---|---|
| FR-097 | Cuando un cliente pase a revocado, el registro deberá avisar a `consent-and-grants` con su `client_id`. | FR-040 de `consent-and-grants` (Usuario, 2026-12-06 (SPEC de consent-and-grants v0.2.0)); la revocación la hace el administrador (FR-077) o el propio cliente al eliminarse (FR-065), BR-009. | prueba |
| FR-098 | Cuando el registro cambie el nivel de confianza de un cliente, deberá avisar a `consent-and-grants` con su `client_id` y el nuevo nivel de confianza. | FR-042, FR-051 y FR-052 de `consent-and-grants` (Usuario, 2026-12-06 (SPEC de consent-and-grants v0.2.0)); FR-080 a FR-082. | prueba |
| FR-099 | Si `consent-and-grants` no confirma un aviso, entonces el registro deberá reintentarlo a 1 segundo y duplicar el intervalo hasta un máximo de 5 minutos, sin límite de intentos, hasta que lo confirme. | Mismo criterio que FR-050 de `identity-and-accounts`; FR-043 de `consent-and-grants` confirma sin reaplicar los avisos repetidos (Usuario, 2026-12-06 (SPEC de consent-and-grants v0.2.0)). | prueba |

### 10.13 Integración con `audit-and-security`

| ID | Requisito | Justificación | Verificación |
|---|---|---|---|
| FR-100 | Cuando una solicitud de registro o de actualización de un cliente confidencial pida el scope `ssf.manage`, el registro deberá registrarlo sea cual sea el nivel de confianza del cliente. | BR-021 (excepción); BR-020 de `audit-and-security` (Usuario, 2026-12-07 (SPEC de audit-and-security v0.2.0)). | prueba |
| FR-101 | Cuando un registro abierto, o la actualización de un cliente registrado sin initial access token, pida el grant type `client_credentials` para un cliente confidencial cuyo scope registrado sea exactamente `ssf.manage`, el registro deberá aceptar ese grant type; si pide cualquier otro scope, se aplica FR-021. | BR-002 y BR-003 (excepción); BR-020 de `audit-and-security`; Usuario, 2026-12-08 (respuesta a OQ-035). `authorization` vuelve a comprobarlo en el endpoint de token (FR-145 de `authorization`). | prueba |
| FR-102 | Cuando el registro guarde un evento de auditoría de suspensión, reactivación, revocación, promoción, degradación, eliminación o rotación de `client_secret`, deberá publicarlo en el `EventBus` con Transactional Outbox, en la misma transacción que la auditoría local y con un identificador del evento de origen único. | BR-023; BR-001, BR-002 y FR-001 de `audit-and-security` (Usuario, 2026-12-07 (SPEC de audit-and-security v0.2.0)); [ADR-004](../../../adr/ADR-004-use-transactional-outbox-with-in-process-relay-for-guaranteed-integration.md) (Aceptado). | prueba |
| FR-103 | Cuando un cliente se suspenda, se reactive, pase a revocado por el administrador o se elimine, el registro deberá hacer llegar el aviso a `audit-and-security` con el `client_id` mediante el evento publicado por FR-102. | BR-023; FR-063 a FR-066 y FR-073 de `audit-and-security` (Usuario, 2026-12-07 (SPEC de audit-and-security v0.2.0)); la eliminación por el propio cliente (FR-065) cuenta como eliminación (Usuario, 2026-12-08). | prueba |
| FR-104 | Mientras `audit-and-security` responda que una IP está bloqueada, el registro deberá responder a las peticiones de esa IP al endpoint de registro con código 429 y la cabecera `Retry-After` igual a los segundos que faltan para que expire el bloqueo, sin procesar la petición. | BR-024; FR-025 y FR-028 de `audit-and-security` (Usuario, 2026-12-07 (SPEC de audit-and-security v0.2.0)). | prueba |
| FR-105 | Si la consulta «¿IP bloqueada?» a `audit-and-security` no responde en 2 segundos o devuelve un error, entonces el registro deberá atender la petición como si la IP no estuviera bloqueada y registrar el fallo de la consulta en su log. | BR-024; FR-029 de `audit-and-security` (falla abierta). | prueba |
| FR-106 | El registro deberá incluir en todas sus respuestas HTTP las cabeceras de seguridad comunes de FR-030 a FR-035 de `audit-and-security`. | BR-025; BR-010 de `audit-and-security` (Usuario, 2026-12-07 (SPEC de audit-and-security v0.2.0)). | prueba |
| FR-107 | Cuando un contexto interno consulte un cliente por `client_id`, el registro deberá incluir en la respuesta de FR-085 su origen del registro (abierto o con token). | BR-003; `authorization` lo necesita para FR-145 de ese contexto (Usuario, 2026-12-08, respuesta a OQ-035). | prueba |

## 11. Reglas de negocio y flujos

### Reglas de negocio

| ID | Regla | Aplica a | Fuente |
|---|---|---|---|
| BR-001 | Todo cliente nace con nivel de confianza tercero. Solo el administrador lo promueve a propio o lo degrada a tercero. | FR-005, FR-080, FR-081 | Usuario, 2026-11-23 |
| BR-002 | Un cliente de registro abierto queda como tercero y no puede usar `client_credentials`, ni al registrarse ni en actualizaciones posteriores. Excepción (BR-020 de `audit-and-security`): un cliente confidencial de registro abierto puede registrar `client_credentials` si su scope registrado es exactamente `ssf.manage`, al registrarse o en una actualización. | FR-007, FR-021, FR-040, FR-101 | Usuario, 2026-11-23; Usuario, 2026-12-07 (SPEC de audit-and-security v0.2.0); Usuario, 2026-12-08 (OQ-035) |
| BR-003 | `client_credentials` solo se admite en clientes confidenciales registrados con initial access token. La única capacidad extra del token es esa. Excepción (BR-020 de `audit-and-security`): un cliente confidencial registrado sin initial access token puede usar `client_credentials` si su scope registrado es exactamente `ssf.manage`; `authorization` rechaza con `invalid_scope` cualquier otro scope pedido con `client_credentials` por ese cliente (FR-145 de `authorization`). | FR-008, FR-021, FR-022, FR-101, FR-107 | Usuario, 2026-11-23; Usuario, 2026-12-07 (SPEC de audit-and-security v0.2.0); Usuario, 2026-12-08 (OQ-035) |
| BR-004 | Un initial access token sirve para un solo intento de registro, aunque ese intento falle en la validación, y expira 24 horas después de emitido. El administrador puede revocarlo mientras no se haya usado. | FR-009, FR-010, FR-011, FR-071, FR-072, FR-090 | Usuario, 2026-11-23 |
| BR-005 | Una dirección IP puede completar como máximo 5 registros por hora, sumando los abiertos y los con token. | FR-053, FR-054 | Usuario, 2026-11-23 |
| BR-006 | El catálogo de scopes define una lista de scopes permitidos por nivel de confianza. Los scopes pedidos fuera de esa lista se recortan, no se rechazan. | FR-037, FR-038 | Usuario, 2026-11-23 |
| BR-007 | El `client_secret` no expira. Lo rotan el cliente (RFC 7592) o el administrador, y el anterior deja de valer de inmediato. | FR-003, FR-064, FR-083 | Usuario, 2026-11-23 |
| BR-008 | El registration access token rota en cada actualización exitosa. | FR-061 | Usuario, 2026-11-23 |
| BR-009 | Estados del cliente: activo ↔ suspendido (reversible) y activo o suspendido → revocado (definitivo). Eliminarse por la RFC 7592 deja al cliente revocado. | FR-065, FR-075 a FR-079 | Usuario, 2026-11-23 |
| BR-010 | Un `client_id` nunca se reutiliza. Los clientes revocados se conservan indefinidamente para auditoría. | FR-001, FR-065 | Usuario, 2026-11-23 |
| BR-011 | Un cliente suspendido no puede leer, actualizar ni eliminar su registro por la RFC 7592. | FR-069 | Usuario, 2026-11-23 |
| BR-012 | Grant types admitidos: `authorization_code`, `refresh_token` y `client_credentials`. Response type admitido: `code`. | FR-017, FR-018 | Usuario, 2026-11-23 |
| BR-013 | El único `subject_type` admitido es `public`. | FR-043, FR-044 | Usuario, 2026-11-23 |
| BR-014 | Algoritmos de firma admitidos para el ID token y para `private_key_jwt`: RS256, ES256 y EdDSA. Los define el catálogo de `key-management`. | FR-027, FR-028, FR-041, FR-042 | Usuario, 2026-11-23; EdDSA añadido 2026-11-24 |
| BR-015 | Métodos de autenticación admitidos: `none`, `client_secret_basic`, `client_secret_post` y `private_key_jwt`. | FR-024 | Usuario, 2026-11-23 |
| BR-016 | Redirect URIs con coincidencia exacta y sin comodines. Clientes `web`: `https` o `http://localhost`. Clientes `native`: `https`, loopback `http` (`127.0.0.1` o `[::1]`) o esquema privado. | FR-030 a FR-034 | Usuario, 2026-11-23; RFC 8252 |
| BR-017 | El catálogo de scopes se define en la configuración del Identity Provider; cambiarlo requiere un despliegue. | FR-037 | Usuario, 2026-11-23 |
| BR-018 | El administrador no modifica los metadatos de un cliente; solo el propio cliente los cambia (RFC 7592). | FR-057, FR-074 | Usuario, 2026-11-23 (OQ-016) |
| BR-019 | La consulta de los contextos internos es síncrona: si un cliente está revocado, no obtiene acceso desde ese momento. | FR-085, FR-086 | Usuario, 2026-11-23 (OQ-017) |
| BR-020 | No se admiten metadatos con etiqueta de idioma (por ejemplo, `client_name#es`); se tratan como metadatos no reconocidos (FR-013). | FR-013 | Usuario, 2026-11-23 (OQ-018) |
| BR-021 | Los scopes base son `openid`, `profile`, `email` y `offline_access` (este último, por BR-010 de `authorization`, 2026-11-24). El nivel tercero solo permite los scopes base. El nivel propio permite todos los scopes del catálogo. Un scope que no está en el catálogo no está permitido para ningún nivel. Los scopes del catálogo distintos de los base se definirán cuando existan los demás bounded contexts del Identity Provider. Excepción (BR-020 de `audit-and-security`): el scope `ssf.manage` forma parte del catálogo y ambos niveles lo permiten a un cliente confidencial, sea `propio` o `tercero`. | FR-037, FR-039, FR-082, FR-100 | Usuario, 2026-11-23 (OQ-001) |; Usuario, 2026-12-07 (SPEC de audit-and-security v0.2.0)
| BR-022 | La API de administración rechaza con un cuerpo JSON `{error, error_description}` y estos códigos y errores, comunes con la API de administración de `key-management` (BR-014 de ese contexto): 401 `unauthenticated` o, si un administrador se autenticó sin `mfa`, 401 `insufficient_user_authentication` (RFC 9470); 403 `forbidden`; 400 `invalid_request` (solicitud mal formada); 404 `not_found`; 409 `invalid_state_transition` (cliente revocado o transición inexistente) o `client_has_no_secret`. | FR-070, FR-078, FR-079, FR-084, FR-094, FR-096 | Usuario, 2026-11-24 (OQ-026); Usuario, 2026-12-03 |
| BR-023 | Los eventos de auditoría de suspensión, reactivación, revocación, promoción, degradación, eliminación y rotación de `client_secret` se publican además en el `EventBus` con Transactional Outbox ([ADR-004](../../../adr/ADR-004-use-transactional-outbox-with-in-process-relay-for-guaranteed-integration.md), Aceptado): se guardan en el esquema propio en la misma transacción que la auditoría local, con un identificador del evento de origen único, y se entregan al menos una vez. Los de suspensión, reactivación, revocación y eliminación son además los avisos del ciclo de vida del cliente para `audit-and-security`. La auditoría local sigue siendo la fuente de verdad. La eliminación por el propio cliente cuenta como eliminación (Usuario, 2026-12-08). Los avisos a `consent-and-grants` (FR-097 a FR-099) no cambian. | FR-102, FR-103 | Usuario, 2026-12-07 (SPEC de audit-and-security v0.2.0); BR-001, BR-002 y BR-018 de `audit-and-security` |
| BR-024 | Bloqueo global de IP: antes de procesar una petición al endpoint de registro, el registro pregunta a `audit-and-security` «¿IP bloqueada?» con 2 segundos de espera; si está bloqueada responde 429 con `Retry-After` igual a los segundos restantes; ante error o tiempo agotado falla abierto (atiende la petición y lo registra en su log). El límite propio de BR-005 se conserva. | FR-104, FR-105 | Usuario, 2026-12-07 (SPEC de audit-and-security v0.2.0); BR-009 y BR-011 de `audit-and-security` |
| BR-025 | Todas las respuestas HTTP del registro incluyen las cabeceras de seguridad comunes de BR-010 de `audit-and-security`. | FR-106 | Usuario, 2026-12-07 (SPEC de audit-and-security v0.2.0); BR-010 de `audit-and-security` |

### Flujos

**Registro de un cliente (RFC 7591).**

```mermaid
flowchart TD
	A[Solicitud al endpoint de registro] --> C{¿IP con 5 registros en la última hora?}
	C -->|Sí| C1[429 + Retry-After]
	C -->|No| B{¿Trae initial access token?}
	B -->|No| D[Registro abierto]
	B -->|Sí| E{¿Token válido, vigente, sin usar y sin revocar?}
	E -->|No| E1[401 invalid_token]
	E -->|Sí| F[Registro con token]
	D --> G{¿Pide client_credentials?}
	G -->|Sí| G1[400 invalid_client_metadata]
	G -->|No| H[Validar metadatos]
	F --> H
	H -->|Inválidos| H1[400 invalid_client_metadata o invalid_redirect_uri]
	H -->|Válidos| I[Recortar scopes según nivel tercero]
	I --> J[Crear cliente activo, nivel tercero, guardar origen]
	J --> K{¿Método con secreto?}
	K -->|Sí| L[Generar client_secret]
	K -->|No| M[Sin secreto]
	L --> N[201: client_id, credenciales, registration access token, metadatos]
	M --> N
	N --> O[Evento de auditoría; marcar token como usado si aplica]
```

**Ciclo de vida del cliente.**

```mermaid
stateDiagram-v2
	[*] --> Activo: registro
	Activo --> Suspendido: administrador suspende
	Suspendido --> Activo: administrador reactiva
	Activo --> Revocado: administrador revoca / cliente se elimina (RFC 7592)
	Suspendido --> Revocado: administrador revoca
	Revocado --> [*]
```

**Nivel de confianza.**

```mermaid
stateDiagram-v2
	[*] --> Tercero: registro
	Tercero --> Propio: administrador promueve
	Propio --> Tercero: administrador degrada
```

**Gestión por el cliente (RFC 7592).**

```mermaid
sequenceDiagram
	participant C as Cliente registrado
	participant R as Registro de clientes
	C->>R: GET registration_client_uri (registration access token)
	R-->>C: 200 metadatos (sin client_secret)
	C->>R: PUT registration_client_uri (metadatos completos)
	R-->>C: 200 metadatos + registration access token nuevo
	Note over R: el token anterior queda invalidado
	C->>R: DELETE registration_client_uri
	R-->>C: 204 (cliente revocado, token invalidado)
```

### Matriz CRUD

| Entidad | Integrador | Integrador con token | Cliente registrado | Administrador | Contextos internos |
|---|---|---|---|---|---|
| Cliente | C | C | R, U, D (D = revocar) | R, U (estado, nivel de confianza, secreto) | R |
| `client_secret` | — | — | U (rotar) | U (rotar) | verificar |
| Initial access token | — | usar | — | C, D (revocar sin usar) | — |
| Registration access token | — | — | usar | — | — |
| Evento de auditoría | — | — | — | R | — |
| Catálogo de scopes | — | — | — | — (configuración, BR-017) | — |

## 12. Datos

| Entidad | Campo | Tipo | Obligatorio | Validación | Notas |
|---|---|---|---|---|---|
| Cliente | `client_id` | texto | sí | alfanumérico, de 30 a 36 caracteres, generado criptográficamente, único y nunca reutilizado | NFR-007 |
| Cliente | `client_secret` | hash | según método | formato a criterio de la implementación | Solo `client_secret_basic` y `client_secret_post` |
| Cliente | `client_id_issued_at` | fecha y hora | sí | — | |
| Cliente | `client_secret_expires_at` | número | según método | siempre 0 | BR-007 |
| Cliente | estado | activo \| suspendido \| revocado | sí | BR-009 | |
| Cliente | nivel de confianza | propio \| tercero | sí | BR-001 | |
| Cliente | origen del registro | abierto \| con token | sí | — | Inmutable |
| Cliente | `redirect_uris` | lista de URI | según grant type | FR-029 a FR-034 | Límite de elementos: OQ-011 |
| Cliente | `grant_types` | lista | sí (por defecto) | BR-012 | |
| Cliente | `response_types` | lista | sí (por defecto) | BR-012 | |
| Cliente | `token_endpoint_auth_method` | texto | sí (por defecto) | BR-015 | |
| Cliente | `token_endpoint_auth_signing_alg` | texto | no | BR-014 | |
| Cliente | `scope` | lista de scopes | no | BR-006 | Valor efectivo tras el recorte |
| Cliente | `application_type` | `web` \| `native` | sí (por defecto) | FR-036 | |
| Cliente | `client_name`, `contacts`, `software_id`, `software_version` | texto | no | — | Sin etiquetas de idioma (BR-020) |
| Cliente | `logo_uri`, `client_uri`, `policy_uri`, `tos_uri` | URL | no | FR-052 | |
| Cliente | `jwks` / `jwks_uri` | JSON / URL | según método y cifrado | FR-025, FR-026, FR-048 | Excluyentes |
| Cliente | `id_token_signed_response_alg` | texto | sí (por defecto) | BR-014 | |
| Cliente | `subject_type` | `public` | sí (por defecto) | BR-013 | |
| Cliente | metadatos de cifrado y de request objects | texto / lista | no | FR-045 a FR-050 | Valores admitidos según el catálogo de `key-management` |
| Cliente | `post_logout_redirect_uris` | lista de URI | no | FR-051, FR-093 | |
| Registration access token | valor | hash | sí | — | Uno vigente por cliente (NFR-009) |
| Initial access token | valor | hash | sí | — | NFR-009 |
| Initial access token | emitido en / expira en | fecha y hora | sí | expira 24 h después | |
| Initial access token | usado | sí \| no | sí | — | |
| Initial access token | revocado | sí \| no | sí | — | FR-090 |
| Evento de auditoría | tipo, fecha y hora, actor, `client_id` o id del token | — | sí | FR-089 | Inmutable |

- **Retención y privacidad:** los clientes revocados y los eventos de auditoría se conservan indefinidamente (BR-010; usuario, 2026-11-23). `contacts` puede contener datos personales (correos de los responsables del cliente); su tratamiento sigue la política de datos del proyecto. Los secretos nunca se guardan en claro ni se registran en la auditoría (NFR-002, NFR-003).

## 13. Casos límite y manejo de errores

| Categoría | Caso | Comportamiento esperado | Requisito |
|---|---|---|---|
| Nulo / vacío | Cuerpo vacío o JSON inválido | 400 `invalid_client_metadata` | FR-012 |
| Nulo / vacío | `authorization_code` sin `redirect_uris` | 400 `invalid_redirect_uri` | FR-029 |
| Nulo / vacío | Sin `grant_types`, `response_types`, `token_endpoint_auth_method`, `application_type`, `id_token_signed_response_alg` o `subject_type` | Se asignan los valores por defecto | FR-015, FR-016, FR-023, FR-035, FR-041, FR-043 |
| Nulo / vacío | Sin `scope` | Se asignan `openid`, `email` y `profile`, recortados según el nivel de confianza | FR-039 |
| Nulo / vacío | Cliente máquina a máquina sin `response_types` | Recibe `code` por defecto y falla por incoherencia: debe enviar `response_types: []` | FR-016, FR-020 |
| Duplicados / idempotencia | Dos registros con los mismos metadatos | Se crean dos clientes con `client_id` distintos (la RFC 7591 no exige unicidad de metadatos) | FR-001 |
| Duplicados / idempotencia | Reutilizar un initial access token ya usado, incluso si el primer intento falló en la validación | 401 `invalid_token` | FR-010, FR-011 |
| Permisos | Usar un initial access token revocado por el administrador | 401 `invalid_token` | FR-010, FR-090 |
| Duplicados / idempotencia | Reusar el registration access token anterior a una actualización | 401 `invalid_token` | FR-061, FR-067 |
| Duplicados / idempotencia | Eliminar un cliente ya revocado | 401 `invalid_token` | FR-068 |
| Concurrencia | Dos registros simultáneos con el mismo initial access token | Solo uno se crea; el otro recibe 401 `invalid_token` | FR-009, FR-010 |
| Concurrencia | Dos actualizaciones simultáneas con el mismo registration access token | Solo una se aplica; la otra recibe 401 `invalid_token` porque el token ya rotó | FR-061 |
| Concurrencia | El administrador revoca mientras el cliente actualiza | Gana la primera operación; si la revocación ocurre antes, la actualización recibe 401 | FR-068, FR-077 |
| Permisos | Registro abierto pide `client_credentials` | 400 `invalid_client_metadata` | FR-021 |
| Permisos | Cliente de origen abierto pide `client_credentials` por actualización | 400 `invalid_client_metadata` | FR-040 |
| Permisos | Cliente suspendido usa la RFC 7592 | 403 | FR-069 |
| Permisos | Token de otro cliente en el endpoint de configuración | 401 `invalid_token` | FR-067 |
| Permisos | Llamada a la API de administración sin autenticar, o de alguien que no es administrador | 401 `unauthenticated` o 403 `forbidden`, sin ejecutar la operación | FR-070 |
| Permisos | Administrador autenticado con un token sin `mfa` | 401 `insufficient_user_authentication`, sin ejecutar la operación | FR-096 |
| Nulo / vacío | Operación de administración sobre un `client_id` inexistente | 404 `not_found` | FR-094 |
| Nulo / vacío | Un contexto interno consulta un `client_id` inexistente | Resultado «no encontrado» | FR-095 |
| Permisos | Pedir scopes no permitidos para tercero | Se recortan y se devuelve el `scope` efectivo | FR-037, FR-038 |
| Límites | Sexto registro de una IP en una hora, sumando abiertos y con token | 429 + `Retry-After` (valor: OQ-024) | FR-053, FR-054 |
| Límites | Initial access token usado 24 h y 1 s después de emitido | 401 `invalid_token` | FR-010, FR-072 |
| Límites | Número de redirect URIs, longitud de campos y tamaño del cuerpo | Por definir | OQ-011 |
| Límites | Redirect URI con fragmento o comodín | 400 `invalid_redirect_uri` | FR-031, FR-032 |
| Límites | Cliente `web` con `http://127.0.0.1` | 400 `invalid_redirect_uri` (solo `http://localhost` se admite en web) | FR-033 |
| Fallo externo | `jwks_uri` inaccesible o sin claves válidas al registrar o actualizar | 400 `invalid_client_metadata` | FR-092 |
| Fallo externo | `consent-and-grants` no confirma un aviso de revocación o de cambio de nivel de confianza | Se reintenta a 1 segundo duplicando el intervalo hasta 5 minutos, sin límite de intentos, hasta que lo confirme | FR-099 |
| Fallo externo | Falla el almacenamiento al crear el cliente | No se devuelve 201, no se marca el initial access token como usado y no se emite evento | FR-001, FR-009 |
| Límites | Una IP bloqueada por `audit-and-security` pide registrar un cliente | 429 con `Retry-After` igual a los segundos que faltan del bloqueo, sin crear el cliente | FR-104 |
| Fallo externo | `audit-and-security` no responde «¿IP bloqueada?» en 2 segundos o devuelve un error | Se atiende el registro como si la IP no estuviera bloqueada y se registra el fallo en el log | FR-105 |
| Validación | Registro abierto confidencial con `client_credentials` y scopes «openid ssf.manage» | 400 `invalid_client_metadata` (el scope debe ser exactamente `ssf.manage`) | FR-021, FR-101 |
| Fallo externo | El proceso termina después de confirmar la transacción y antes de entregar el evento a `audit-and-security` | El evento queda en el outbox del esquema propio y se entrega después, al menos una vez | FR-102, FR-103 |

## 14. Requisitos no funcionales

| ID | Categoría | Requisito | Medida / umbral | Verificación |
|---|---|---|---|---|
| NFR-001 | rendimiento | El registro deberá responder el registro, la lectura y la actualización de un cliente dentro del umbral indicado. | p95 < 300 ms medido en el servidor, sin red; carga de referencia por definir (OQ-013) | prueba |
| NFR-002 | seguridad | El registro deberá guardar el `client_secret` solo como hash y entregarlo únicamente en el registro o en una rotación. | 0 secretos en claro en el almacenamiento y 0 respuestas de lectura o consulta con `client_secret` | inspección y prueba |
| NFR-003 | seguridad | El registro no deberá escribir `client_secret`, initial access tokens ni registration access tokens en la auditoría ni en los registros de operación. | 0 apariciones en una búsqueda sobre auditoría y registros de una ejecución de prueba completa | inspección |
| NFR-004 | seguridad | El registro deberá exponer sus endpoints solo sobre TLS. | 100 % de los endpoints; las conexiones sin TLS se rechazan (RFC 7591, sección 3; RFC 7592, sección 2) | prueba |
| NFR-005 | auditoría | El registro deberá conservar los eventos de auditoría indefinidamente. | 0 eventos borrados; sin política de expiración | inspección |
| NFR-006 | cumplimiento | El registro deberá cumplir la RFC 7591, la RFC 7592 y OpenID Connect Dynamic Client Registration 1.0 en el alcance del MVP. | 100 % de las pruebas de conformidad aplicables (suite: OQ-019) | prueba |
| NFR-007 | seguridad | El registro deberá generar cada `client_id` como una cadena alfanumérica aleatoria de origen criptográfico y única. | Longitud entre 30 y 36 caracteres; 0 colisiones con `client_id` existentes o revocados | inspección y prueba |
| NFR-008 | disponibilidad | El registro deberá cumplir el objetivo de disponibilidad que resuelva OQ-013. **(bloqueado por OQ-013)** | Por definir | análisis |
| NFR-009 | seguridad | El registro deberá guardar los initial access tokens y los registration access tokens solo como hash. | 0 tokens en claro en el almacenamiento | inspección |

## 15. Interfaces y recursos externos

| Interfaz / recurso | Propósito | Enlace / contrato |
|---|---|---|
| Endpoint de registro | Alta de clientes | [RFC 7591, sección 3](https://www.rfc-editor.org/rfc/rfc7591#section-3) |
| Endpoint de configuración del cliente | Lectura, actualización y eliminación por el cliente | [RFC 7592, sección 2](https://www.rfc-editor.org/rfc/rfc7592#section-2) |
| Metadatos de OpenID Connect | Metadatos adicionales del cliente | [OpenID Connect Dynamic Client Registration 1.0, sección 2](https://openid.net/specs/openid-connect-registration-1_0.html#ClientMetadata) |
| Reglas de redirect URIs nativas | Loopback y esquemas privados | [RFC 8252, secciones 7 y 8](https://www.rfc-editor.org/rfc/rfc8252) |
| Uso de tokens Bearer | Presentación del initial access token y del registration access token | [RFC 6750](https://www.rfc-editor.org/rfc/rfc6750) |
| API de administración | Operaciones del administrador | Contrato por definir en el diseño; autenticación delegada en `identity-and-accounts` |
| Consulta para contextos internos | Datos del cliente y verificación del secreto | Contrato síncrono (BR-019); detalle por definir con `authorization` |
| Avisos a `consent-and-grants` | Revocación y cambio de nivel de confianza de un cliente, con reintentos hasta confirmarse | FR-097 a FR-099; [SPEC de consent-and-grants](../consent-and-grants/SPEC.md) v0.2.0, FR-040, FR-042, FR-043 y FR-051 |
| Contexto `key-management` | Catálogo de algoritmos que admite el Identity Provider | [SPEC de key-management](../key-management/SPEC.md), FR-030 |
| `EventBus` (salida, Transactional Outbox) | Eventos de seguridad y avisos del ciclo de vida del cliente para `audit-and-security` | FR-102, FR-103; [ADR-004](../../../adr/ADR-004-use-transactional-outbox-with-in-process-relay-for-guaranteed-integration.md) (Aceptado); BR-001 y FR-063 a FR-067 de [audit-and-security](../audit-and-security/SPEC.md) |
| «¿IP bloqueada?» de `audit-and-security` | Bloqueo global de IP en el endpoint de registro | FR-104, FR-105; FR-025 y FR-029 de `audit-and-security` |
| Cabeceras de seguridad comunes | Cabeceras de toda respuesta HTTP | FR-106; FR-030 a FR-035 de `audit-and-security` |

## 16. Consideraciones de entrega

- **Migración:** N/A — no hay clientes existentes; es el primer bounded context del Identity Provider.
- **Despliegue:** los clientes propios de Yimall se registran por el protocolo (registro con token cuando necesiten `client_credentials`) y el administrador los promueve a propios. El catálogo de scopes se publica con la configuración del despliegue.
- **Dependencia de arquitectura:** FR-102 y FR-103 dependen de [ADR-004](../../../adr/ADR-004-use-transactional-outbox-with-in-process-relay-for-guaranteed-integration.md) (Aceptado).
- **Reversión:** como los clientes revocados se conservan y los `client_id` no se reutilizan, revertir una versión no pierde datos. El efecto de revertir el catálogo de scopes sobre los scopes ya registrados es la pregunta OQ-031.

## 17. Preguntas abiertas

| ID | Pregunta | Responsable | Bloquea | Estado | Respuesta |
|---|---|---|---|---|---|
| OQ-001 | ¿Qué scopes contiene el catálogo y cuáles permite cada nivel de confianza? | Usuario | Valores de prueba de FR-037 | respondida (2026-11-23) | tercero: scopes base (userinfo, profile). propietario: todos los scopes. Los scopes se definen una vez estén creados los otros Bounded Context del IdP. Aclaración (2026-11-23): "userinfo" es `openid`, "propietario" es el nivel propio y `email` también es scope base. Aplicado en BR-021. |
| OQ-002 | ¿Qué scopes se asignan cuando el cliente no pide ninguno? | Usuario | FR-039 | respondida (2026-11-23) | Scopes básicos, acceso al correo y nombre público como IdP's comunes. Interpretación aplicada en FR-039: `openid`, `email` y `profile`. |
| OQ-003 | ¿Qué algoritmos de cifrado (`alg` y `enc`) se admiten para ID token, userinfo y request objects? | `key-management` | FR-045, FR-047 | respondida (2026-11-24) | `alg`: RSA-OAEP y RSA-OAEP-256; `enc`: A128CBC-HS256 y A256GCM (BR-002 de `key-management`). Aplicado en FR-045 y FR-047. |
| OQ-004 | ¿Qué algoritmos de firma se admiten para userinfo y request objects? ¿Se admite `none`? | Usuario / `key-management` | FR-049 | respondida (2026-11-24) | `none`, RS256, ES256 y EdDSA (BR-001 y BR-011 de `key-management`). Aplicado en FR-049. |
| OQ-005 | ¿Qué reglas de validación aplican a `request_uris` y a `post_logout_redirect_uris`? | Usuario | FR-050, FR-051 | respondida (2026-11-23) | Las reglas definidas por estándar |
| OQ-006 | ¿Cómo se autentica y autoriza el administrador ante la API de administración? | Usuario / `identity-and-accounts` | FR-070 y todas las historias de administración | respondida (2026-11-23) | Por medio del Bounded Context de `identity-and-accounts` que está fuera de este scope |
| OQ-007 | ¿Con qué mecanismo pide el cliente, en una actualización RFC 7592, la rotación de su `client_secret`? | Usuario | FR-064 | abierta | — |
| OQ-008 | Al promover o degradar un cliente, ¿qué pasa con sus scopes registrados (se amplían, se recortan, no cambian)? | Usuario | FR-082 | respondida (2026-11-23) | Se recortan |
| OQ-009 | ¿Los registros con initial access token cuentan para el límite de 5 registros por hora por IP? | Usuario | FR-054 | respondida (2026-11-23) | Sí, sí cuentan |
| OQ-010 | Si un registro con token falla en la validación, ¿se consume el initial access token? | Usuario | FR-011 | respondida (2026-11-23) | Sí, se consume |
| OQ-011 | ¿Qué límites aplican al número de redirect URIs, a la longitud de los campos y al tamaño del cuerpo? | Usuario | Casos límite de la sección 13 | abierta | — |
| OQ-012 | ¿Qué entropía y formato tienen `client_id`, `client_secret` y los tokens? ¿Los initial access tokens y registration access tokens se guardan con hash? | Usuario | NFR-007 | respondida (2026-11-23) | `client_id`: cadena de alfanuméricos de 30 a 36 caracteres generados de forma criptográfica y únicos. `client_secret` a conveniencia. Los initial_access_tokens y registration_access_tokens se guardan con hash. |
| OQ-013 | ¿Bajo qué carga se mide el p95 de NFR-001 y cuál es el objetivo de disponibilidad? | Usuario | NFR-001 (condición), NFR-008 | abierta | — |
| OQ-014 | Mientras PROP-001 no se promueva, ¿un `software_statement` recibido se ignora o se rechaza con `invalid_software_statement`? | Usuario | FR-014 | respondida (2026-11-23) | Se rechaza |
| OQ-015 | ¿El administrador puede revocar un initial access token sin usar? | Usuario | Nada (sería un requisito nuevo) | respondida (2026-11-23) | Sí, puede revocarlo |
| OQ-016 | ¿El administrador puede consultar los eventos de auditoría por la API de administración? ¿Puede editar metadatos de un cliente? | Usuario | Nada (serían requisitos nuevos) | respondida (2026-11-23) | Puede consultar eventos, no puede modificar metadatos. |
| OQ-017 | ¿Cuál es el contrato de consulta con `authorization` y `consent-and-grants`, y qué efecto tiene la suspensión o revocación sobre los tokens ya emitidos? | Usuario / `authorization` | FR-085, FR-086 | respondida (2026-11-23) | Contrato de sincronicidad, si uno revoca, no hay acceso |
| OQ-018 | ¿Se admiten metadatos con etiqueta de idioma (por ejemplo, `client_name#es`)? | Usuario | Nada (sería un requisito nuevo) | respondida (2026-11-23) | No |
| OQ-019 | ¿Qué suite de pruebas de conformidad se usa para la métrica de la sección 3 y NFR-006? | Usuario | Medición de NFR-006 | abierta | — |
| OQ-020 | ¿Se valida que `jwks_uri` sea accesible y contenga claves válidas al registrar, o solo al usarlas? | Usuario | Caso límite de la sección 13 | respondida (2026-11-23) | Al registrar |
| OQ-021 | Si se recortan todos los scopes pedidos, ¿la respuesta omite `scope` o lo devuelve vacío? | Usuario | FR-038 (caso límite) | abierta | — |
| OQ-022 | FR-048 exigía `jwks` o `jwks_uri` también para `request_object_encryption_alg`, pero en OpenID Connect el cliente cifra los request objects con las claves del servidor. ¿Se corrige FR-048? | Usuario | FR-048 | respondida (2026-11-23) | Actuar según OpenID Connect: FR-048 aplica solo al cifrado de ID token y de userinfo |
| OQ-023 | ¿Se rechaza un esquema privado que no se basa en un dominio invertido (por ejemplo, `yimall:/cb`)? | Usuario | FR-034 (caso límite) | abierta | — |
| OQ-024 | ¿Qué valor lleva la cabecera `Retry-After` cuando se supera el límite de registros? | Usuario | FR-053 (valor de la cabecera) | abierta | — |
| OQ-025 | ¿Un initial access token sigue siendo válido exactamente a las 24 h de emitido, o expira en ese instante? | Usuario | FR-072 (caso límite) | abierta | — |
| OQ-026 | ¿Qué código y error devuelve la API de administración al rechazar una operación (FR-070, FR-078, FR-079, FR-084) y al consultar un `client_id` inexistente (FR-074, FR-085)? | Usuario | Código exacto de esas respuestas | respondida (2026-11-24) | Mismos códigos que `key-management`: 401 `unauthenticated`, 403 `forbidden`, 400 `invalid_request`, 404 `not_found`, 409 `invalid_state_transition` / `client_has_no_secret`; interfaz interna: resultado «no encontrado». Aplicado en BR-022, FR-070, FR-078, FR-079, FR-084, FR-094 y FR-095. |
| OQ-027 | ¿Qué ocurre al promover un cliente que ya es propio, degradar uno que ya es tercero, rotar el secreto de un cliente suspendido o revocado, o pedir rotación desde un cliente `none` o `private_key_jwt`? | Usuario | Casos límite de FR-064, FR-080, FR-081 y FR-083 | abierta | — |
| OQ-028 | ¿Las operaciones rechazadas (validación, límite, token inválido) generan evento de auditoría? | Usuario | FR-087 (alcance) | abierta | — |
| OQ-029 | ¿La suspensión de un cliente también le quita el acceso de inmediato, igual que la revocación (BR-019)? | Usuario / `authorization` | Contrato con `authorization` | respondida (2026-11-24) | Sí, y además revoca para siempre los tokens ya emitidos; al reactivarse, el cliente empieza de cero (BR-012 de `authorization`). Aplicado en la sección 8, US-017 y US-020. |
| OQ-030 | ¿El Identity Provider admite `http` en `post_logout_redirect_uris` de clientes confidenciales? (El estándar lo deja a decisión del servidor.) | Usuario | FR-093 | respondida (2026-11-24) | Sí en clientes confidenciales; en los demás, solo por TLS (`https`). Aplicado en FR-093. |
| OQ-031 | Si se cambia o se revierte el catálogo de scopes en la configuración, ¿qué pasa con los scopes ya registrados de los clientes existentes? | Usuario | Consideraciones de reversión (sección 16) | abierta | — |
| OQ-032 | ¿Qué responde el registro si el administrador intenta revocar un initial access token ya usado o expirado? | Usuario | Caso límite de FR-090 | abierta | — |
| OQ-033 | ¿Se consume el initial access token cuando el registro se rechaza por el límite de BR-005 (429) o por un `software_statement` (FR-014)? | Usuario | Casos límite de FR-011, FR-014 y FR-053 | abierta | — |
| OQ-034 | ¿La consulta de eventos de auditoría (FR-091) admite filtros (por cliente, tipo o fechas) o paginación? | Usuario | Detalle de FR-091 | abierta | — |
| OQ-035 | BR-020 de `audit-and-security` permite a un cliente confidencial registrado sin initial access token usar `client_credentials` solo con el scope `ssf.manage`. ¿Quién garantiza esa restricción y cómo: `authorization` en el endpoint de token (con qué error si pide otro scope; hoy FR-072 de `authorization` está bloqueado por su OQ-002) o el registro al aceptar los metadatos? | Usuario / `authorization` | FR-101 (uso del grant), US-025 | respondida (2026-12-08) | Lo garantizan los dos contextos: el registro acepta `client_credentials` sin initial access token solo si el scope registrado es exactamente `ssf.manage` (FR-101) y `authorization` rechaza con 400 `invalid_scope` cualquier otro scope pedido con `client_credentials` por ese cliente (FR-145 de ese contexto; RFC 6749, sección 5.2); el registro informa el origen del registro (FR-107). |

## 18. Trazabilidad

### Requisitos → historias de usuario

Historias `ready` (23): US-001, US-002, US-003, US-004, US-005, US-006, US-007, US-008, US-009, US-010, US-011, US-012, US-014, US-015, US-016, US-017, US-018, US-019, US-020, US-021, US-023, US-024, US-025.

Historias `draft` (2): US-013, US-022.

| Requisito | Historias de usuario | Estado |
|---|---|---|
| FR-001 | [US-001](user-stories/US-001-open-registration.md) | cubierto |
| FR-002 | [US-001](user-stories/US-001-open-registration.md) | cubierto |
| FR-003 | [US-001](user-stories/US-001-open-registration.md) | cubierto |
| FR-004 | [US-001](user-stories/US-001-open-registration.md) | cubierto |
| FR-005 | [US-001](user-stories/US-001-open-registration.md) | cubierto |
| FR-006 | [US-001](user-stories/US-001-open-registration.md) | cubierto |
| FR-007 | [US-001](user-stories/US-001-open-registration.md) | cubierto |
| FR-008 | [US-008](user-stories/US-008-token-registration.md) | cubierto |
| FR-009 | [US-008](user-stories/US-008-token-registration.md) | cubierto |
| FR-010 | [US-008](user-stories/US-008-token-registration.md) | cubierto |
| FR-011 | [US-008](user-stories/US-008-token-registration.md) | cubierto |
| FR-012 | [US-001](user-stories/US-001-open-registration.md) | cubierto |
| FR-013 | [US-001](user-stories/US-001-open-registration.md) | cubierto |
| FR-014 | [US-010](user-stories/US-010-software-statement-handling.md) | cubierto |
| FR-015 | [US-002](user-stories/US-002-grant-and-response-types.md) | cubierto |
| FR-016 | [US-002](user-stories/US-002-grant-and-response-types.md) | cubierto |
| FR-017 | [US-002](user-stories/US-002-grant-and-response-types.md) | cubierto |
| FR-018 | [US-002](user-stories/US-002-grant-and-response-types.md) | cubierto |
| FR-019 | [US-002](user-stories/US-002-grant-and-response-types.md) | cubierto |
| FR-020 | [US-002](user-stories/US-002-grant-and-response-types.md) | cubierto |
| FR-021 | [US-002](user-stories/US-002-grant-and-response-types.md), [US-025](user-stories/US-025-ssf-manage-exception.md) | cubierto |
| FR-022 | [US-004](user-stories/US-004-client-authentication-methods.md) | cubierto |
| FR-023 | [US-004](user-stories/US-004-client-authentication-methods.md) | cubierto |
| FR-024 | [US-004](user-stories/US-004-client-authentication-methods.md) | cubierto |
| FR-025 | [US-004](user-stories/US-004-client-authentication-methods.md) | cubierto |
| FR-026 | [US-004](user-stories/US-004-client-authentication-methods.md) | cubierto |
| FR-027 | [US-004](user-stories/US-004-client-authentication-methods.md) | cubierto |
| FR-028 | [US-004](user-stories/US-004-client-authentication-methods.md) | cubierto |
| FR-029 | [US-003](user-stories/US-003-redirect-uri-validation.md) | cubierto |
| FR-030 | [US-003](user-stories/US-003-redirect-uri-validation.md) | cubierto |
| FR-031 | [US-003](user-stories/US-003-redirect-uri-validation.md) | cubierto |
| FR-032 | [US-003](user-stories/US-003-redirect-uri-validation.md) | cubierto |
| FR-033 | [US-003](user-stories/US-003-redirect-uri-validation.md) | cubierto |
| FR-034 | [US-003](user-stories/US-003-redirect-uri-validation.md) | cubierto |
| FR-035 | [US-003](user-stories/US-003-redirect-uri-validation.md) | cubierto |
| FR-036 | [US-003](user-stories/US-003-redirect-uri-validation.md) | cubierto |
| FR-037 | [US-005](user-stories/US-005-scope-trimming.md), [US-025](user-stories/US-025-ssf-manage-exception.md) | cubierto |
| FR-038 | [US-005](user-stories/US-005-scope-trimming.md) | cubierto |
| FR-039 | [US-005](user-stories/US-005-scope-trimming.md) | cubierto |
| FR-040 | [US-012](user-stories/US-012-update-client-registration.md) | cubierto |
| FR-041 | [US-006](user-stories/US-006-oidc-signing-and-subject.md) | cubierto |
| FR-042 | [US-006](user-stories/US-006-oidc-signing-and-subject.md) | cubierto |
| FR-043 | [US-006](user-stories/US-006-oidc-signing-and-subject.md) | cubierto |
| FR-044 | [US-006](user-stories/US-006-oidc-signing-and-subject.md) | cubierto |
| FR-045 | [US-007](user-stories/US-007-oidc-encryption-and-request-objects.md) | cubierto |
| FR-046 | [US-007](user-stories/US-007-oidc-encryption-and-request-objects.md) | cubierto |
| FR-047 | [US-007](user-stories/US-007-oidc-encryption-and-request-objects.md) | cubierto |
| FR-048 | [US-007](user-stories/US-007-oidc-encryption-and-request-objects.md) | cubierto |
| FR-049 | [US-007](user-stories/US-007-oidc-encryption-and-request-objects.md) | cubierto |
| FR-050 | [US-007](user-stories/US-007-oidc-encryption-and-request-objects.md) | cubierto |
| FR-051 | [US-007](user-stories/US-007-oidc-encryption-and-request-objects.md) | cubierto |
| FR-052 | [US-006](user-stories/US-006-oidc-signing-and-subject.md) | cubierto |
| FR-053 | [US-009](user-stories/US-009-open-registration-rate-limit.md) | cubierto |
| FR-054 | [US-009](user-stories/US-009-open-registration-rate-limit.md) | cubierto |
| FR-055 | [US-011](user-stories/US-011-read-client-registration.md) | cubierto |
| FR-056 | [US-011](user-stories/US-011-read-client-registration.md), [US-012](user-stories/US-012-update-client-registration.md) | cubierto |
| FR-057 | [US-012](user-stories/US-012-update-client-registration.md) | cubierto |
| FR-058 | [US-012](user-stories/US-012-update-client-registration.md) | cubierto |
| FR-059 | [US-012](user-stories/US-012-update-client-registration.md) | cubierto |
| FR-060 | [US-012](user-stories/US-012-update-client-registration.md) | cubierto |
| FR-061 | [US-012](user-stories/US-012-update-client-registration.md) | cubierto |
| FR-062 | [US-012](user-stories/US-012-update-client-registration.md) | cubierto |
| FR-063 | [US-012](user-stories/US-012-update-client-registration.md) | cubierto |
| FR-064 | [US-013](user-stories/US-013-client-secret-rotation-by-client.md) | cubierto (bloqueado por OQ-007) |
| FR-065 | [US-014](user-stories/US-014-delete-client-registration.md) | cubierto |
| FR-066 | [US-014](user-stories/US-014-delete-client-registration.md), [US-017](user-stories/US-017-admin-client-status.md) | cubierto |
| FR-067 | [US-011](user-stories/US-011-read-client-registration.md) | cubierto |
| FR-068 | [US-011](user-stories/US-011-read-client-registration.md), [US-014](user-stories/US-014-delete-client-registration.md), [US-017](user-stories/US-017-admin-client-status.md) | cubierto |
| FR-069 | [US-011](user-stories/US-011-read-client-registration.md) | cubierto |
| FR-070 | [US-015](user-stories/US-015-issue-initial-access-token.md), [US-016](user-stories/US-016-admin-client-queries.md), [US-017](user-stories/US-017-admin-client-status.md), [US-018](user-stories/US-018-admin-trust-level.md), [US-019](user-stories/US-019-admin-secret-rotation.md) | cubierto |
| FR-071 | [US-015](user-stories/US-015-issue-initial-access-token.md) | cubierto |
| FR-072 | [US-015](user-stories/US-015-issue-initial-access-token.md) | cubierto |
| FR-073 | [US-016](user-stories/US-016-admin-client-queries.md) | cubierto |
| FR-074 | [US-016](user-stories/US-016-admin-client-queries.md), [US-019](user-stories/US-019-admin-secret-rotation.md) | cubierto |
| FR-075 | [US-017](user-stories/US-017-admin-client-status.md) | cubierto |
| FR-076 | [US-017](user-stories/US-017-admin-client-status.md) | cubierto |
| FR-077 | [US-017](user-stories/US-017-admin-client-status.md) | cubierto |
| FR-078 | [US-017](user-stories/US-017-admin-client-status.md), [US-018](user-stories/US-018-admin-trust-level.md) | cubierto |
| FR-079 | [US-017](user-stories/US-017-admin-client-status.md) | cubierto |
| FR-080 | [US-018](user-stories/US-018-admin-trust-level.md) | cubierto |
| FR-081 | [US-018](user-stories/US-018-admin-trust-level.md) | cubierto |
| FR-082 | [US-018](user-stories/US-018-admin-trust-level.md) | cubierto |
| FR-083 | [US-019](user-stories/US-019-admin-secret-rotation.md) | cubierto |
| FR-084 | [US-019](user-stories/US-019-admin-secret-rotation.md) | cubierto |
| FR-085 | [US-020](user-stories/US-020-internal-client-lookup.md) | cubierto |
| FR-086 | [US-020](user-stories/US-020-internal-client-lookup.md) | cubierto |
| FR-087 | [US-021](user-stories/US-021-audit-trail.md) | cubierto |
| FR-088 | [US-021](user-stories/US-021-audit-trail.md) | cubierto |
| FR-089 | [US-021](user-stories/US-021-audit-trail.md) | cubierto |
| FR-090 | [US-015](user-stories/US-015-issue-initial-access-token.md) | cubierto |
| FR-091 | [US-016](user-stories/US-016-admin-client-queries.md) | cubierto |
| FR-092 | [US-004](user-stories/US-004-client-authentication-methods.md), [US-012](user-stories/US-012-update-client-registration.md) | cubierto |
| FR-093 | [US-007](user-stories/US-007-oidc-encryption-and-request-objects.md) | cubierto |
| FR-094 | [US-016](user-stories/US-016-admin-client-queries.md), [US-017](user-stories/US-017-admin-client-status.md) | cubierto |
| FR-095 | [US-020](user-stories/US-020-internal-client-lookup.md) | cubierto |
| FR-096 | [US-015](user-stories/US-015-issue-initial-access-token.md), [US-016](user-stories/US-016-admin-client-queries.md), [US-017](user-stories/US-017-admin-client-status.md), [US-018](user-stories/US-018-admin-trust-level.md), [US-019](user-stories/US-019-admin-secret-rotation.md) | cubierto |
| FR-097 | [US-023](user-stories/US-023-consent-and-grants-notices.md) | cubierto |
| FR-098 | [US-023](user-stories/US-023-consent-and-grants-notices.md) | cubierto |
| FR-099 | [US-023](user-stories/US-023-consent-and-grants-notices.md) | cubierto |
| FR-100 | [US-025](user-stories/US-025-ssf-manage-exception.md) | cubierto |
| FR-101 | [US-025](user-stories/US-025-ssf-manage-exception.md) | cubierto |
| FR-107 | [US-025](user-stories/US-025-ssf-manage-exception.md) | cubierto |
| FR-102 | [US-024](user-stories/US-024-audit-and-security-integration.md) | cubierto |
| FR-103 | [US-024](user-stories/US-024-audit-and-security-integration.md) | cubierto |
| FR-104 | [US-024](user-stories/US-024-audit-and-security-integration.md) | cubierto |
| FR-105 | [US-024](user-stories/US-024-audit-and-security-integration.md) | cubierto |
| FR-106 | [US-024](user-stories/US-024-audit-and-security-integration.md) | cubierto |
| BR-001 | [US-001](user-stories/US-001-open-registration.md), [US-018](user-stories/US-018-admin-trust-level.md) | cubierto |
| BR-002 | [US-002](user-stories/US-002-grant-and-response-types.md), [US-012](user-stories/US-012-update-client-registration.md), [US-025](user-stories/US-025-ssf-manage-exception.md) | cubierto |
| BR-003 | [US-004](user-stories/US-004-client-authentication-methods.md), [US-008](user-stories/US-008-token-registration.md), [US-025](user-stories/US-025-ssf-manage-exception.md) | cubierto |
| BR-004 | [US-008](user-stories/US-008-token-registration.md), [US-015](user-stories/US-015-issue-initial-access-token.md) | cubierto |
| BR-005 | [US-009](user-stories/US-009-open-registration-rate-limit.md) | cubierto |
| BR-006 | [US-005](user-stories/US-005-scope-trimming.md) | cubierto |
| BR-007 | [US-013](user-stories/US-013-client-secret-rotation-by-client.md), [US-019](user-stories/US-019-admin-secret-rotation.md), [US-020](user-stories/US-020-internal-client-lookup.md) | cubierto |
| BR-008 | [US-012](user-stories/US-012-update-client-registration.md) | cubierto |
| BR-009 | [US-014](user-stories/US-014-delete-client-registration.md), [US-017](user-stories/US-017-admin-client-status.md) | cubierto |
| BR-010 | [US-001](user-stories/US-001-open-registration.md), [US-014](user-stories/US-014-delete-client-registration.md) | cubierto |
| BR-011 | [US-011](user-stories/US-011-read-client-registration.md) | cubierto |
| BR-012 | [US-002](user-stories/US-002-grant-and-response-types.md) | cubierto |
| BR-013 | [US-006](user-stories/US-006-oidc-signing-and-subject.md) | cubierto |
| BR-014 | [US-004](user-stories/US-004-client-authentication-methods.md), [US-006](user-stories/US-006-oidc-signing-and-subject.md) | cubierto |
| BR-015 | [US-004](user-stories/US-004-client-authentication-methods.md) | cubierto |
| BR-016 | [US-003](user-stories/US-003-redirect-uri-validation.md) | cubierto |
| BR-017 | [US-005](user-stories/US-005-scope-trimming.md) | cubierto |
| BR-018 | [US-016](user-stories/US-016-admin-client-queries.md) | cubierto |
| BR-019 | [US-020](user-stories/US-020-internal-client-lookup.md) | cubierto |
| BR-020 | [US-001](user-stories/US-001-open-registration.md) | cubierto |
| BR-021 | [US-005](user-stories/US-005-scope-trimming.md), [US-018](user-stories/US-018-admin-trust-level.md), [US-025](user-stories/US-025-ssf-manage-exception.md) | cubierto |
| BR-022 | [US-015](user-stories/US-015-issue-initial-access-token.md), [US-016](user-stories/US-016-admin-client-queries.md), [US-017](user-stories/US-017-admin-client-status.md), [US-018](user-stories/US-018-admin-trust-level.md), [US-019](user-stories/US-019-admin-secret-rotation.md) | cubierto |
| BR-023 | [US-024](user-stories/US-024-audit-and-security-integration.md) | cubierto |
| BR-024 | [US-024](user-stories/US-024-audit-and-security-integration.md) | cubierto |
| BR-025 | [US-024](user-stories/US-024-audit-and-security-integration.md) | cubierto |
| NFR-001 | [US-022](user-stories/US-022-quality-and-conformance.md) | cubierto |
| NFR-002 | [US-001](user-stories/US-001-open-registration.md) | cubierto |
| NFR-003 | [US-021](user-stories/US-021-audit-trail.md) | cubierto |
| NFR-004 | [US-001](user-stories/US-001-open-registration.md) | cubierto |
| NFR-005 | [US-021](user-stories/US-021-audit-trail.md) | cubierto |
| NFR-006 | [US-022](user-stories/US-022-quality-and-conformance.md) | cubierto |
| NFR-007 | [US-001](user-stories/US-001-open-registration.md) | cubierto |
| NFR-008 | [US-022](user-stories/US-022-quality-and-conformance.md) | cubierto (bloqueado por OQ-013) |
| NFR-009 | [US-001](user-stories/US-001-open-registration.md), [US-015](user-stories/US-015-issue-initial-access-token.md) | cubierto |

### Índice de propuestas

| ID | Título | Estado |
|---|---|---|
| [PROP-001](proposals/PROP-001-software-statements.md) | Software statements (RFC 7591, sección 2.3) | proposed |
| [PROP-002](proposals/PROP-002-admin-web-console.md) | Consola web de administración | proposed |
| [PROP-003](proposals/PROP-003-pairwise-subject-type.md) | subject_type pairwise | proposed |
| [PROP-004](proposals/PROP-004-scope-catalog-admin-api.md) | Catálogo de scopes administrable por API | proposed |
| [PROP-005](proposals/PROP-005-implicit-and-password-grants.md) | Grant types implicit y password | proposed |

## 19. Registro de cambios

| Versión | Fecha | Cambio | Autor |
|---|---|---|---|
| 0.1.0 | — | Documento inicial: cita de la RFC 6749 sobre el registro de clientes | Usuario |
| 0.2.0 | 2026-11-23 | Especificación completa del MVP a partir de la entrevista: requisitos, reglas, datos, casos límite, preguntas abiertas y división de alcance | Claude (con el usuario) |
| 0.2.1 | 2026-11-23 | Historias US-001 a US-022 y propuestas PROP-001 a PROP-005; trazabilidad completa; preguntas OQ-021 a OQ-028 | Claude (con el usuario) |
| 0.3.0 | 2026-11-23 | Respuestas a preguntas abiertas (Usuario). Integración de las respuestas: FR-010, FR-011, FR-014, FR-039, FR-048 a FR-051, FR-053, FR-054, FR-070, FR-082, FR-085, FR-086, FR-088, BR-004, BR-005 y NFR-007 modificados; FR-090 a FR-093, BR-018 a BR-020 y NFR-009 añadidos; OQ-029 a OQ-034 añadidas; historias y propuestas actualizadas; trazabilidad regenerada (Claude) | Usuario y Claude |
| 0.3.1 | 2026-11-23 | Respuesta a la OQ-001 y OQ-003 (Usuario). Integración: aclaración de OQ-001, BR-021 añadida, FR-039 y glosario ajustados; OQ-003 sigue abierta a cargo de `key-management`; US-005 y US-018 actualizadas (Claude) | Usuario y Claude |
| 0.4.0 | 2026-11-24 | Respuestas a OQ-003 y OQ-004 desde `key-management`. EdDSA añadido a BR-014; modificados FR-027, FR-028, FR-042, FR-045, FR-047 y FR-049 (ya no bloqueados); glosario y dependencias actualizados; US-004, US-006 y US-007 actualizadas | Usuario y Claude |
| 0.4.1 | 2026-11-24 | El usuario aprueba los requisitos modificados en la v0.4.0; US-004 y US-006 vuelven a `ready` | Usuario y Claude |
| 0.5.0 | 2026-11-24 | Respuesta a OQ-030 (Usuario): FR-093 modificado (`http` admitido en `post_logout_redirect_uris` de clientes confidenciales); US-007 actualizada | Usuario y Claude |
| 0.5.1 | 2026-11-24 | El usuario aprueba US-007; pasa a `ready` | Usuario y Claude |
| 0.6.0 | 2026-11-24 | Respuesta a OQ-026 (Usuario): BR-022 añadida (contrato de errores común con `key-management`); FR-070, FR-078, FR-079 y FR-084 modificados; FR-094 y FR-095 añadidos; US-015 a US-020 actualizadas | Usuario y Claude |
| 0.6.1 | 2026-11-24 | El usuario aprueba de nuevo US-015 a US-020 (pasan a `ready`). Trazabilidad corregida: US-014 cubre FR-068; US-017 cubre FR-066 y FR-068; US-019 cubre FR-074; US-020 cubre BR-007 | Usuario y Claude |
| 0.7.0 | 2026-11-24 | Ajustes desde `authorization`: `offline_access` pasa a scope base (BR-021 y glosario; BR-010 de `authorization`); respuesta a OQ-029 (la suspensión bloquea y revoca para siempre los tokens; BR-012 de `authorization`). US-005, US-017, US-018 y US-020 actualizadas | Usuario y Claude |
| 0.8.0 | 2026-12-03 | RFC 9470 en la API de administración (Usuario, 2026-12-03; BR-021 de `identity-and-accounts`): añadido FR-096; modificados FR-070 y BR-022. US-015, US-016, US-017, US-018, US-019 pendientes de re-aprobación | Usuario y Claude |
| 0.8.1 | 2026-12-06 | El usuario aprueba de nuevo US-015 a US-019 (pasan a `ready`); en sus escenarios de RFC 9470, `acr_values="mfa"` va entre comillas como en FR-096. Corregida la lista de historias por estado (US-007 es `ready`) y eliminado el bloque duplicado e incompleto de la matriz de trazabilidad | Usuario y Claude |
| 0.9.0 | 2026-12-06 | Cambios exigidos por el SPEC de `consent-and-grants` v0.2.0 (sección 16 de ese contexto; Usuario, 2026-12-06 (SPEC de consent-and-grants v0.2.0)): añadidos FR-097 (aviso de revocación de un cliente), FR-098 (aviso de cambio de nivel de confianza) y FR-099 (reintentos hasta confirmarse, mismo criterio que FR-050 de `identity-and-accounts`). La dependencia con `consent-and-grants` cita sus BR-002 y BR-008; actualizados actores, casos límite, interfaces y trazabilidad; añadida US-023 | Usuario y Claude |
| 0.10.0 | 2026-12-07 | Cambios exigidos por el SPEC de `audit-and-security` v0.2.0 (sección 16 de ese contexto; Usuario, 2026-12-07 (SPEC de audit-and-security v0.2.0)). Añadidos FR-100 (`ssf.manage` en clientes confidenciales de cualquier nivel), FR-101 (`client_credentials` con `ssf.manage` sin initial access token), FR-102 (publicación de eventos de seguridad por el `EventBus` con Transactional Outbox, [ADR-004](../../../adr/ADR-004-use-transactional-outbox-with-in-process-relay-for-guaranteed-integration.md), Propuesto), FR-103 (avisos de suspensión, reactivación, revocación y eliminación a `audit-and-security`), FR-104 y FR-105 (bloqueo global de IP en el endpoint de registro, con falla abierta), FR-106 (cabeceras de seguridad comunes), BR-023 a BR-025 y OQ-035. Modificados BR-002, BR-003 y BR-021 (excepción de `ssf.manage`), FR-021 y FR-037. Actualizados actores, glosario, dependencias, casos límite, interfaces, entrega y trazabilidad. US-002, US-004, US-005, US-008, US-012 y US-018 pasan a `draft` pendientes de re-aprobación; añadidas US-024 y US-025 | Usuario y Claude |
| 0.10.1 | 2026-12-08 | Respuesta a OQ-035 (Usuario, 2026-12-08): lo garantizan el registro y `authorization`. Modificados FR-101 (`client_credentials` sin initial access token solo si el scope registrado es exactamente `ssf.manage`), BR-002 y BR-003; añadido FR-107 (la consulta interna incluye el origen del registro, para FR-145 de `authorization`). El usuario aprueba las inferencias de la v0.10.0: fuente añadida en FR-021, FR-037, FR-103 y BR-023, sin cambio de comportamiento. US-025 actualizada y pasa a `ready` | Usuario y Claude |
| 0.10.2 | 2026-12-09 | ADR-004 pasa de Propuesto a Aceptado en las citas (Usuario, 2026-12-09). Sin cambios de comportamiento. | Usuario |
| 0.10.3 | 2026-12-30 | US-023 y US-024 pasan de `draft` a `ready` (Usuario, 2026-12-30). Sin cambios de comportamiento. | Usuario |
| 0.10.4 | 2027-01-01 | El usuario aprueba US-002, US-004, US-005, US-008, US-012, US-018 y US-025, ya implementadas (pasan a `ready`; Usuario, 2027-01-01). Sin cambios de comportamiento. | Usuario |
