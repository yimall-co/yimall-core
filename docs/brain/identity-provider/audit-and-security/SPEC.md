# SPEC: audit-and-security (auditoría central, detección, políticas de seguridad y señales a clientes)

| Campo | Valor |
| --- | --- |
| Estado | borrador |
| Versión | 0.5.1 |
| Responsable | `briancastro-bc` |
| Última actualización | 2027-01-01 |
| Relacionado | [README del Identity Provider](../README.md), [SPEC de client-registry](../client-registry/SPEC.md) v0.10.1, [SPEC de identity-and-accounts](../identity-and-accounts/SPEC.md) v0.11.0, [SPEC de authentication](../authentication/SPEC.md) v0.10.1, [SPEC de authorization](../authorization/SPEC.md) v0.8.1, [SPEC de consent-and-grants](../consent-and-grants/SPEC.md) v0.3.0, [SPEC de key-management](../key-management/SPEC.md) v0.8.1, [ADR-002](../../../adr/ADR-002-use-shared-postgresql-with-schema-isolation-and-cqrs-evolution.md), [ADR-004](../../../adr/ADR-004-use-transactional-outbox-with-in-process-relay-for-guaranteed-integration.md), [RFC 8417](https://www.rfc-editor.org/rfc/rfc8417), [RFC 8935](https://www.rfc-editor.org/rfc/rfc8935), [RFC 8936](https://www.rfc-editor.org/rfc/rfc8936), [RFC 9493](https://www.rfc-editor.org/rfc/rfc9493), [RFC 7662](https://www.rfc-editor.org/rfc/rfc7662), [RFC 9470](https://www.rfc-editor.org/rfc/rfc9470), [RFC 9700](https://www.rfc-editor.org/rfc/rfc9700), [OpenID Shared Signals Framework 1.0](https://openid.net/specs/openid-sharedsignals-framework-1_0.html), [OpenID CAEP 1.0](https://openid.net/specs/openid-caep-1_0.html), [OpenID RISC Profile 1.0](https://openid.net/specs/openid-risc-1_0.html) |

**Convenciones del documento.**

- Los requisitos usan la sintaxis EARS en español: "Cuando…", "Mientras…", "Si…, entonces…", "Donde…", siempre con "deberá".
- "El servicio de seguridad" es el sistema que describe este documento: el bounded context `audit-and-security` del Identity Provider, con esquema PostgreSQL `idp_audit_and_security` ([ADR-002](../../../adr/ADR-002-use-shared-postgresql-with-schema-isolation-and-cqrs-evolution.md)).
- "El Identity Provider" designa el conjunto de los siete contextos. Los requisitos con ese sujeto son políticas transversales que define este contexto y que aplica cada contexto en sus propias respuestas (cambios listados en la sección 16).
- Un requisito marcado **(bloqueado por OQ-xxx)** no se puede implementar ni verificar hasta resolver esa pregunta abierta (sección 17).
- Los nombres de parámetros, campos, cabeceras, eventos y errores de protocolo (`sub`, `client_id`, `iss_sub`, `session-revoked`, `Retry-After`, etc.) se escriben tal como los definen las RFC y las especificaciones de OpenID, sin traducir.
- "Errores de API" son los cuerpos JSON `{error, error_description}` y los códigos de BR-019 de `authorization`.
- Las referencias a otros contextos se escriben como "FR-xxx de `<contexto>`".

## 1. Resumen

El servicio de seguridad recibe de los otros seis contextos del Identity Provider una copia de sus eventos de seguridad, la conserva 90 días y permite al administrador consultarla en un solo lugar. Sobre esa copia aplica cuatro detecciones fijas (ataques de una IP contra muchas cuentas, de muchas IP contra una cuenta, reuso de credenciales y fallos operativos de claves), crea alertas que el administrador consulta por API y que se envían a un webhook, y bloquea durante 1 hora la IP que ataca muchas cuentas. Define dos políticas transversales del Identity Provider: el bloqueo global de IP y las cabeceras HTTP de seguridad comunes. Por último, actúa como transmisor del OpenID Shared Signals Framework: emite a los clientes confidenciales que lo pidan señales CAEP y RISC (sesión revocada, cambio de credencial, cuenta deshabilitada, purgada o habilitada, credencial comprometida) firmadas como Security Event Tokens.

## 2. Planteamiento del problema

Cada contexto guarda su propia auditoría local, inmutable e indefinida, con consulta para el administrador (FR-087 y FR-088 de `client-registry`; FR-073, FR-074, FR-080 y FR-105 de `identity-and-accounts`; FR-085 a FR-087 de `authentication`; FR-115 a FR-118 de `authorization`, sin API de consulta; FR-048 a FR-050 de `consent-and-grants`; FR-035 y FR-037 de `key-management`). Sin este contexto:

- el administrador tiene que consultar seis auditorías distintas para seguir un incidente, y la de `authorization` no tiene consulta;
- nadie correlaciona eventos de varios contextos ni detecta patrones de ataque (relleno de credenciales, fuerza bruta distribuida, reuso de códigos o refresh tokens), de modo que el Identity Provider no reacciona ni avisa;
- no hay un lugar que defina las políticas de seguridad del Identity Provider en su conjunto (sección «Fuera del alcance» de US-021 de `client-registry`), como el bloqueo de una IP atacante en todos los puntos de entrada o las cabeceras HTTP comunes;
- los clientes (relying parties) no se enteran de que una sesión se revocó, de que una credencial cambió o de que una cuenta se deshabilitó, y siguen confiando en sesiones locales que ya no son válidas (OpenID Shared Signals Framework 1.0, CAEP 1.0, RISC 1.0).

Objetivos de este trabajo:

1. Dar al administrador una consulta unificada de los eventos de seguridad de todos los contextos.
2. Detectar cuatro patrones de ataque o fallo y alertar al administrador por API y webhook.
3. Bloquear automáticamente la IP que ataca muchas cuentas y aplicar cabeceras de seguridad comunes en todo el Identity Provider.
4. Avisar a los clientes confidenciales, con el estándar Shared Signals, de los cambios de seguridad que afectan a sus usuarios.

## 3. Objetivos y métricas de éxito

| Objetivo | Métrica | Meta | Cómo se mide |
| --- | --- | --- | --- |
| Consulta unificada | Eventos de la lista aprobada (BR-001) publicados por los contextos que aparecen en la copia central | 100 % | Pruebas de aceptación de US-001 con los seis contextos |
| Sin duplicados | Eventos guardados más de una vez en la copia central al recibir el mismo evento repetido | 0 | Pruebas de aceptación de US-001 |
| Detección | Escenarios de ataque de prueba que cumplen un umbral y generan alerta | 100 % | Pruebas de aceptación de US-003 a US-005 |
| Bloqueo efectivo | Peticiones de una IP bloqueada atendidas por los endpoints de BR-009 mientras el servicio de seguridad responde | 0 | Pruebas de extremo a extremo de US-008 |
| Señales entregadas | SETs generados para un stream habilitado que el cliente recibe (push confirmado o poll reconocido) o que se descartan con evento de auditoría | 100 % | Pruebas de aceptación de US-019 y US-020 |

## 4. No objetivos

- Sustituir la auditoría local de cada contexto: sigue siendo la fuente de verdad; la copia central es una réplica de 90 días (BR-002).
- Riesgo adaptativo en el inicio de sesión: es la PROP-005 de `authentication`.
- Cierre de sesión por front-channel o back-channel hacia los clientes: es la PROP-001 de `authorization`.
- Límites de peticiones propios de cada contexto: los conserva cada contexto (BR-011).
- Gestionar el ciclo de vida de las alertas (asignar, cerrar, comentar): las alertas son inmutables y sin estados (BR-006).
- Configurar umbrales o ventanas de detección: son fijos (BR-004).
- Firmar o custodiar claves: lo hace `key-management`; este contexto solo pide la firma de los SETs (BR-014).

## 5. Alcance

### Dentro del alcance (MVP)

1. Copia central: cada contexto publica sus eventos de seguridad aprobados por el `EventBus` con Transactional Outbox; ingesta idempotente; inmutable; 90 días.
2. Consulta unificada para el administrador (contexto de origen, `sub`, `client_id`, tipo, rango de fechas; páginas de 100).
3. Cuatro detecciones fijas, deduplicación de alertas y alertas inmutables conservadas indefinidamente.
4. Consulta de alertas para el administrador y envío de cada alerta a un webhook firmado con HMAC-SHA256.
5. Bloqueo global de IP durante 1 hora por la detección «una IP, muchas cuentas»; consulta «¿IP bloqueada?» para `authentication`, `authorization` y `client-registry` con falla abierta; listado y desbloqueo por el administrador.
6. Cabeceras HTTP de seguridad comunes en todas las respuestas del Identity Provider.
7. Transmisor del Shared Signals Framework: metadatos, un stream por cliente confidencial activo, gestión por el cliente (`ssf.manage`) y por el administrador, entrega push y poll, sujeto `iss_sub`, SETs firmados RS256.
8. Señales CAEP `session-revoked` y `credential-change`; RISC `account-disabled`, `account-purged`, `account-enabled` y `credential-compromise`.
9. Efectos del ciclo de vida del cliente sobre su stream (suspendido, revocado, reactivado).
10. Auditoría propia inmutable e indefinida; requisitos no funcionales en la línea de `consent-and-grants`.

### Fuera del alcance

| Elemento | Propuesta |
| --- | --- |
| Vista del usuario final de su actividad y alertas de seguridad | [PROP-001](proposals/PROP-001-end-user-security-activity-view.md) |
| Límites globales de peticiones | [PROP-002](proposals/PROP-002-global-rate-limits.md) |
| Alertas por correo a administradores | [PROP-003](proposals/PROP-003-admin-email-alerts.md) |
| Bloqueo manual de IP por el administrador | [PROP-004](proposals/PROP-004-manual-ip-block.md) |
| Revocación automática de sesiones y tokens ante una detección | [PROP-005](proposals/PROP-005-automatic-session-revocation-on-detection.md) |
| Alerta por avisos entre contextos sin confirmar durante 1 hora | [PROP-006](proposals/PROP-006-unconfirmed-cross-context-notices-alert.md) |
| Más eventos CAEP y RISC | [PROP-007](proposals/PROP-007-additional-caep-risc-events.md) |
| Otros formatos de sujeto de la RFC 9493 | [PROP-008](proposals/PROP-008-additional-subject-formats.md) |
| Varios streams por cliente | [PROP-009](proposals/PROP-009-multiple-streams-per-client.md) |
| Exportación a un SIEM externo | [PROP-010](proposals/PROP-010-siem-export.md) |

## 6. Usuarios y actores

| Actor | Descripción | Permisos / capacidades |
| --- | --- | --- |
| Administrador | Cuenta con rol `admin` que presenta un access token obtenido con `acr` `mfa` (BR-021 de `identity-and-accounts`). | Consultar la copia central y las alertas; listar bloqueos de IP y desbloquear una IP; consultar cualquier stream y deshabilitarlo. |
| Cliente receptor | Cliente confidencial en estado activo, de nivel `propio` o `tercero`, que recibe señales de seguridad (relying party). Se autentica con un access token obtenido con `client_credentials` y el scope `ssf.manage`. | Crear, leer, actualizar y eliminar su stream; leer y actualizar su estado; pedir un evento de verificación; recibir SETs por push o recogerlos por poll. |
| Operador | Persona que despliega el Identity Provider. | Configurar la URL y el secreto HMAC del webhook de alertas. |
| Receptor del webhook | Sistema externo que el operador designa para recibir alertas. | Recibir alertas y confirmarlas. |
| Contextos de origen | `client-registry`, `identity-and-accounts`, `authentication`, `authorization`, `consent-and-grants` y `key-management` (sistemas). | Publicar sus eventos de seguridad aprobados en el `EventBus`. |
| Contextos que aplican el bloqueo | `authentication`, `authorization` y `client-registry` (sistemas). | Consultar «¿IP bloqueada?». |
| `consent-and-grants` y `authorization` | Contextos dueños de las concesiones y los tokens (sistemas). | Responder qué `client_id` tienen una concesión o tokens activos para un `sub`. |
| `key-management` | Contexto dueño de las claves (sistema). | Firmar los SETs con RS256; publicar los metadatos del transmisor junto con el descubrimiento. |
| `identity-and-accounts` | Contexto dueño de las cuentas (sistema). | Responder si un access token es de un administrador con `mfa` (FR-062 y FR-095 de ese contexto). |

El usuario final no es actor de este contexto en el MVP; su vista de actividad es la [PROP-001](proposals/PROP-001-end-user-security-activity-view.md).

## 7. Glosario

| Término | Definición | Ejemplo |
| --- | --- | --- |
| Evento de seguridad | Evento de auditoría de un contexto de origen cuyo tipo está en la lista aprobada (BR-001). | Fallo de credenciales en `authentication`. |
| Contexto de origen | Contexto que generó y publicó un evento de seguridad. | `authorization` |
| Copia central | Réplica, guardada por el servicio de seguridad, de los eventos de seguridad de todos los contextos de origen. Se conserva 90 días (BR-002). | — |
| Identificador del evento de origen | Identificador único que el contexto de origen asigna a cada evento publicado; permite reconocer un evento recibido dos veces. | — |
| `EventBus` | Canal de mensajería asíncrona entre contextos del Identity Provider (`AGENTS.md` del repositorio). | — |
| Transactional Outbox | Patrón en el que un contexto guarda el evento en su propia base de datos en la misma transacción que el cambio y lo publica después, reintentando hasta que se entrega. | — |
| Entrega al menos una vez | Garantía de que un evento publicado llega, aunque puede llegar más de una vez. | — |
| Ingesta idempotente | Guardar un evento una sola vez aunque se reciba varias veces. | — |
| Inicio de sesión fallido | Evento «fallo de credenciales o de factor» de `authentication` (FR-085 de `authentication`). | Contraseña incorrecta para el `sub` 7f3c…. |
| `sub` conocido | El evento de inicio de sesión fallido incluye un `sub`, porque el identificador enviado corresponde a una cuenta existente (FR-086 de `authentication`). | — |
| Ventana deslizante | Intervalo de duración fija que termina en el instante de cada evento evaluado. | Los 15 minutos anteriores a cada fallo. |
| Detección | Regla fija que, al cumplirse sobre la copia central, crea una alerta. Hay cuatro: «una IP, muchas cuentas», «muchas IP, una cuenta», «reuso de credenciales» y «fallos operativos» (BR-004). | — |
| Alerta | Registro inmutable de que se cumplió una detección: id, tipo de detección, sujeto, ventana (en las de umbral) e instante. | — |
| Sujeto de la alerta | Lo que la alerta señala: una IP, un `sub`, un `client_id` o un `kid`. | IP 203.0.113.7 |
| Webhook | Envío HTTP de cada alerta a una URL configurada por el operador. | — |
| HMAC-SHA256 | Código de autenticación de mensajes con la función SHA-256 y un secreto compartido (RFC 2104). | — |
| Bloqueo de IP | Prohibición temporal (1 hora) de que una IP use los endpoints de BR-009. | — |
| Fallar abierto | Ante una dependencia que no responde, atender la petición como si no hubiera bloqueo y registrar el fallo. | — |
| Shared Signals Framework (SSF) | Especificación de OpenID para que un transmisor envíe eventos de seguridad a receptores mediante streams (OpenID Shared Signals Framework 1.0). | — |
| Transmisor | Quien emite los eventos SSF: el servicio de seguridad. | — |
| Receptor | Quien recibe los eventos SSF: el cliente receptor. | — |
| Stream | Configuración SSF que une un transmisor con un receptor: método de entrega, eventos pedidos y estado (`enabled`, `paused` o `disabled`). | — |
| SET (Security Event Token) | JWT firmado que transporta uno o más eventos de seguridad (RFC 8417). | — |
| CAEP | Continuous Access Evaluation Profile: eventos sobre sesiones y credenciales (OpenID CAEP 1.0). | `session-revoked` |
| RISC | Risk Incident Sharing and Coordination: eventos sobre cuentas (OpenID RISC Profile 1.0). | `account-disabled` |
| Entrega push | El transmisor envía cada SET al endpoint del receptor (RFC 8935). | — |
| Entrega poll | El receptor pide los SETs pendientes y reconoce los recibidos (RFC 8936). | — |
| Formato `iss_sub` | Identificador de sujeto formado por el emisor (`iss`) y el `sub` del usuario (RFC 9493). | `{"format":"iss_sub","iss":"<issuer>","sub":"7f3c…"}` |
| Destinatarios | Clientes a los que se envía un SET, según la relación del usuario con cada cliente (BR-015). | — |
| Consulta de pertenencia | Consulta síncrona a `consent-and-grants` (concesiones) y a `authorization` (tokens activos) de los `client_id` relacionados con un `sub`. | — |
| `ssf.manage` | Scope que permite a un cliente gestionar su stream. | — |
| Cliente confidencial | Cliente que se autentica con un secreto o clave ante el servidor de autorización (RFC 6749, sección 2.1). | — |
| `kid` | Identificador de una clave de `key-management`. | — |
| `jti` | Identificador único de un JWT, incluido un SET (RFC 7519). | — |
| Introspección | Consulta a `authorization` sobre si un access token está activo y de quién es (RFC 7662; FR-137 de `authorization`). | — |
| Cabeceras de seguridad comunes | Cabeceras HTTP que toda respuesta del Identity Provider debe incluir (BR-010). | `X-Content-Type-Options: nosniff` |
| `sub` | Identificador del usuario final (UUID v4; FR-035 de `identity-and-accounts`). Siempre `public`, igual para todos los clientes (BR-013 de `client-registry`). | — |

## 8. Supuestos, restricciones y dependencias

- **Supuestos:**
	- Los eventos de inicio de sesión fallido de `authentication` incluyen la IP y, si el identificador corresponde a una cuenta, el `sub` (FR-086 de `authentication`).
	- El `sub` es el mismo para todos los clientes (BR-013 de `client-registry`), de modo que el sujeto `iss_sub` identifica al usuario ante cualquier cliente.
- **Restricciones:**
	- Stack del Identity Provider: Rust, Cargo, SeaORM y PostgreSQL ([README](../README.md)); esquema `idp_audit_and_security` sin `FOREIGN KEY`, vistas ni `JOIN` con otros esquemas ([ADR-002](../../../adr/ADR-002-use-shared-postgresql-with-schema-isolation-and-cqrs-evolution.md)).
	- Conservación indefinida e inmutable de la auditoría propia (como los demás contextos).
	- Umbrales, ventanas y duraciones fijos (BR-004, BR-009).
- **Dependencias** (cada una exige cambios en el otro contexto, listados en la sección 16):
	- **[ADR-004](../../../adr/ADR-004-use-transactional-outbox-with-in-process-relay-for-guaranteed-integration.md) (Aceptado) de `EventBus` + Transactional Outbox**: la ingesta (FR-001, FR-002) y los avisos de `client-registry` (FR-063 a FR-066) dependen de él. Hoy no existe un ADR de `EventBus` ni de outbox (hallazgos P1.3 y P2.2 de `docs/audit/AUDIT-001`).
	- Los seis contextos de origen: publicar los tipos de BR-001 por el `EventBus` con outbox.
	- `authorization`: introspección para contextos internos (FR-137 de `authorization`); consulta de pertenencia (tokens activos por `sub`); `client_id` afectados en los eventos de revocación; indicar en la causa «baja de la cuenta» el estado alcanzado (`desactivada`, `en borrado` o `borrada`).
	- `consent-and-grants`: consulta de pertenencia (concesiones por `sub`).
	- `client-registry`: consulta síncrona del cliente (FR-085 de `client-registry`); avisos de suspensión, revocación, reactivación y eliminación; excepción de `ssf.manage` en BR-021 y BR-003 de ese contexto (BR-020).
	- `identity-and-accounts`: comprobación de administrador con `mfa` (FR-062 y FR-095 de ese contexto).
	- `key-management`: firma RS256 de los SETs y publicación de los metadatos del transmisor junto con el descubrimiento (FR-029 de `key-management`).

## 9. Visión general de la solución

Flujo de un evento de seguridad:

1. Un contexto de origen guarda un evento de auditoría de un tipo de BR-001 y lo publica en el `EventBus` con Transactional Outbox.
2. El servicio de seguridad lo guarda en la copia central una sola vez (FR-001, FR-002) y lo evalúa con las detecciones (FR-009 a FR-013) y con el mapeo de señales (BR-016).
3. Si una detección se cumple y no está deduplicada, crea una alerta (FR-014, FR-015), la envía al webhook (FR-018) y, si es «una IP, muchas cuentas», bloquea la IP 1 hora (FR-023). Si es «muchas IP, una cuenta», emite `credential-compromise` (FR-057).
4. Si el evento corresponde a una señal (BR-016), calcula los destinatarios (BR-015) y genera un SET firmado por `key-management` para cada cliente con un stream habilitado (FR-049 a FR-051), que se entrega por push o queda disponible por poll (FR-058 a FR-062).

Mientras tanto, `authentication`, `authorization` y `client-registry` preguntan «¿IP bloqueada?» en cada petición de sus endpoints de entrada (FR-025, FR-028), y todo el Identity Provider responde con las cabeceras comunes (FR-030 a FR-035). El administrador consulta la copia central, las alertas, los bloqueos y los streams por la API de administración.

Beneficios: el administrador investiga incidentes en un solo lugar y recibe alertas; un atacante que prueba credenciales desde una IP queda fuera de todos los puntos de entrada a la vez; los clientes cierran sesiones locales y reaccionan a cambios de cuenta sin sondear al Identity Provider.

### UX/UI

N/A — este contexto no tiene pantallas en el MVP: expone API para el administrador y los clientes, y la vista del usuario final es la [PROP-001](proposals/PROP-001-end-user-security-activity-view.md). Las cabeceras comunes (sección 10.7) sí afectan a las pantallas de los demás contextos.

## 10. Requisitos funcionales

### 10.1 Ingesta y copia central

| ID | Requisito | Justificación | Verificación |
| --- | --- | --- | --- |
| FR-001 | Cuando el servicio de seguridad reciba del `EventBus` un evento de un tipo de la lista aprobada (BR-001), deberá guardarlo en la copia central con los mismos campos del evento de auditoría de origen, el contexto de origen y el identificador del evento de origen. | BR-001, BR-002. | prueba |
| FR-002 | Si el servicio de seguridad recibe un evento cuyo identificador del evento de origen ya está en la copia central, entonces deberá no guardarlo de nuevo. | BR-002: la entrega del outbox es al menos una vez, por lo que la ingesta debe ser idempotente. | prueba |
| FR-003 | Si el servicio de seguridad recibe un evento de un tipo que no está en la lista aprobada (BR-001), entonces deberá no guardarlo en la copia central. | BR-001 (solo se copian esos tipos). | prueba |
| FR-004 | El servicio de seguridad no deberá modificar un evento de la copia central mientras lo conserve. | BR-002. | prueba |
| FR-005 | Cuando un evento de la copia central cumpla 90 días desde que se guardó, el servicio de seguridad deberá eliminarlo automáticamente. | BR-002; la auditoría local sigue siendo la fuente de verdad. | prueba |

### 10.2 Consulta unificada y API de administración

| ID | Requisito | Justificación | Verificación |
| --- | --- | --- | --- |
| FR-006 | Cuando el administrador consulte la copia central con cualquier combinación de filtros por contexto de origen, `sub`, `client_id`, tipo de evento y rango de fechas (desde, hasta), o sin filtros, el servicio de seguridad deberá devolver los eventos que cumplan todos los filtros enviados, ordenados por instante de más reciente a más antiguo, en páginas de 100. | BR-003. | prueba |
| FR-007 | Si un filtro de una consulta de la API de administración tiene un formato inválido, entonces el servicio de seguridad deberá responder con código 400 y el error `invalid_request` sin ejecutar la consulta. | BR-003; errores de API. | prueba |
| FR-008 | Si el access token de una petición a la API de administración no es de una cuenta administradora activa con `acr` `mfa` según `identity-and-accounts`, entonces el servicio de seguridad deberá responder con 401 `unauthenticated`, con 401 `insufficient_user_authentication` y `WWW-Authenticate` con `acr_values="mfa"` si solo falta `mfa`, o con 403 `forbidden` si la cuenta no es administradora, sin ejecutar la operación. | BR-003; FR-062 y FR-095 de `identity-and-accounts`; RFC 9470, sección 3. | prueba |
| FR-083 | Si `identity-and-accounts`, la introspección de `authorization` o `client-registry` no responden en 2 segundos al validar una petición a la API de administración, a la API de streams o al endpoint de poll, entonces el servicio de seguridad deberá responder con código 503 y el error `temporarily_unavailable` sin ejecutar la operación. | BR-025 (falla cerrado). | prueba |

### 10.3 Detección y alertas

| ID | Requisito | Justificación | Verificación |
| --- | --- | --- | --- |
| FR-009 | Cuando, en una ventana deslizante de 15 minutos, la copia central acumule al menos 50 inicios de sesión fallidos con `sub` conocido desde una misma IP contra al menos 20 `sub` distintos, el servicio de seguridad deberá crear una alerta «una IP, muchas cuentas» con esa IP como sujeto. | BR-004. | prueba |
| FR-010 | El servicio de seguridad no deberá contar para las detecciones «una IP, muchas cuentas» y «muchas IP, una cuenta» los inicios de sesión fallidos sin `sub` conocido. | BR-004 (los fallos contra identificadores inexistentes no cuentan). | prueba |
| FR-011 | Cuando, en una ventana deslizante de 60 minutos, la copia central acumule al menos 50 inicios de sesión fallidos contra un mismo `sub` desde al menos 10 IP distintas, el servicio de seguridad deberá crear una alerta «muchas IP, una cuenta» con ese `sub` como sujeto. | BR-004. | prueba |
| FR-012 | Cuando el servicio de seguridad guarde un evento de rechazo de `authorization` por reuso de código o por reuso de refresh token (FR-117 de `authorization`), deberá crear una alerta «reuso de credenciales» con el `client_id` del evento como sujeto. | BR-004. | prueba |
| FR-013 | Cuando el servicio de seguridad guarde un evento de `key-management` de fallo de rotación o de deshabilitación por límite (FR-037 de `key-management`), deberá crear una alerta «fallos operativos» con el `kid` del evento como sujeto. | BR-004. | prueba |
| FR-014 | Si se cumple una detección «una IP, muchas cuentas» o «muchas IP, una cuenta» para una IP o un `sub` que ya tiene una alerta del mismo tipo creada hace menos de la duración de su ventana (15 o 60 minutos), entonces el servicio de seguridad deberá no crear otra alerta. | BR-005. | prueba |
| FR-015 | El servicio de seguridad deberá crear exactamente una alerta «reuso de credenciales» o «fallos operativos» por cada evento de origen que la dispare. | BR-005. | prueba |
| FR-016 | El servicio de seguridad deberá conservar cada alerta indefinidamente y sin modificarla. | BR-006. | prueba |

### 10.4 Consulta de alertas

| ID | Requisito | Justificación | Verificación |
| --- | --- | --- | --- |
| FR-017 | Cuando el administrador consulte las alertas con cualquier combinación de filtros por tipo de detección, rango de fechas, `sub`, IP y `client_id`, o sin filtros, el servicio de seguridad deberá devolver las alertas que cumplan todos los filtros enviados, cada una con id, tipo de detección, sujeto, ventana (en las detecciones de umbral) e instante, ordenadas de más reciente a más antigua, en páginas de 100. | BR-006, BR-007. | prueba |

### 10.5 Webhook de alertas

| ID | Requisito | Justificación | Verificación |
| --- | --- | --- | --- |
| FR-018 | Donde el operador haya configurado la URL y el secreto HMAC del webhook, cuando se cree una alerta, el servicio de seguridad deberá enviar a esa URL una petición HTTP POST con un cuerpo JSON con los campos `id`, `type` (FR-074), `subject` (objeto con `ip`, `sub`, `client_id` y `kid`, cada uno presente cuando aplique), `window_start` y `window_end` (en las detecciones de umbral) y `occurred_at`. | BR-007, BR-021, BR-028. | prueba |
| FR-019 | Cuando el servicio de seguridad envíe una alerta al webhook, deberá incluir la cabecera `X-Yimall-Signature` con el HMAC-SHA256, codificado en hexadecimal y calculado con el secreto configurado, de la cadena `<timestamp>.<cuerpo>` (el valor de `X-Yimall-Timestamp`, un punto y el cuerpo). | BR-007, BR-021; RFC 2104. | prueba |
| FR-020 | Cuando el servicio de seguridad envíe una alerta al webhook, deberá incluir la cabecera `X-Yimall-Timestamp` con el instante del envío en segundos Unix. | BR-007, BR-021. | prueba |
| FR-021 | Si el webhook no confirma la recepción de una alerta con una respuesta 2xx, entonces el servicio de seguridad deberá reintentar el envío a 1 segundo y duplicar el intervalo hasta un máximo de 5 minutos, sin límite de intentos, hasta que lo confirme. | BR-007, BR-021. | prueba |
| FR-022 | El servicio de seguridad deberá mantener cada alerta disponible en la consulta de FR-017 sea cual sea el resultado de su envío al webhook. | BR-007. | prueba |
| FR-074 | Cuando el servicio de seguridad envíe una alerta al webhook, deberá usar en `type` el valor `ip_many_accounts` para «una IP, muchas cuentas», `account_many_ips` para «muchas IP, una cuenta», `credential_reuse` para «reuso de credenciales», `key_rotation_failure` para «fallos operativos» por fallo de rotación y `key_disabled_by_limit` para «fallos operativos» por deshabilitación por límite. | BR-021. | prueba |
| FR-075 | El servicio de seguridad deberá escribir `window_start`, `window_end` y `occurred_at` del cuerpo del webhook en formato RFC 3339 en UTC. | BR-021; RFC 3339. | prueba |
| FR-076 | Si un intento de envío al webhook no recibe respuesta en 10 segundos, entonces el servicio de seguridad deberá tratarlo como no confirmado y reintentarlo según FR-021. | BR-021. | prueba |

### 10.6 Bloqueo global de IP

| ID | Requisito | Justificación | Verificación |
| --- | --- | --- | --- |
| FR-023 | Cuando se cree una alerta «una IP, muchas cuentas», el servicio de seguridad deberá bloquear la IP sujeto de la alerta durante 1 hora. | BR-008, BR-009. | prueba |
| FR-024 | Cuando un bloqueo de IP cumpla 1 hora, el servicio de seguridad deberá darlo por expirado automáticamente. | BR-009. | prueba |
| FR-025 | Cuando `authentication`, `authorization` o `client-registry` consulten «¿IP bloqueada?» para una IP, el servicio de seguridad deberá responder `bloqueada` con los segundos que faltan para que expire el bloqueo vigente, o `no_bloqueada` si no hay bloqueo vigente. | BR-009. | prueba |
| FR-026 | Cuando el administrador liste los bloqueos de IP con filtros opcionales por IP y por bloqueo vigente o histórico, el servicio de seguridad deberá devolver los bloqueos que cumplan los filtros, cada uno con la IP, la alerta que lo originó, el instante de inicio, el instante de expiración previsto y, si terminó, el instante y la causa (expirado o desbloqueado por el administrador), de más reciente a más antiguo, en páginas de 100. | BR-009, BR-024. | prueba |
| FR-027 | Cuando el administrador pida desbloquear una IP con un bloqueo vigente, el servicio de seguridad deberá terminar ese bloqueo y responder con código 204, o con código 404 y el error `not_found` si la IP no tiene un bloqueo vigente. | BR-009. | prueba |
| FR-028 | Mientras una IP esté bloqueada, el Identity Provider deberá responder a las peticiones de esa IP a los endpoints de inicio de sesión del usuario final (`authentication`), al token endpoint (`authorization`) y al endpoint de registro dinámico de clientes (`client-registry`) con código 429 y la cabecera `Retry-After` igual a los segundos que faltan para que expire el bloqueo, sin procesar la petición. | BR-009; RFC 6585, sección 4; RFC 9110, sección 10.2.3. | prueba |
| FR-029 | Si la consulta «¿IP bloqueada?» no responde en 2 segundos o devuelve un error, entonces el contexto que la hizo deberá atender la petición como si la IP no estuviera bloqueada y registrar el fallo de la consulta en su log. | BR-009 (falla abierta). | prueba |
| FR-082 | Cuando se cree una alerta «una IP, muchas cuentas» para una IP que ya tiene un bloqueo vigente, el servicio de seguridad deberá reiniciar ese bloqueo para que expire 1 hora después de la nueva alerta. | BR-024. | prueba |

### 10.7 Cabeceras HTTP de seguridad comunes

| ID | Requisito | Justificación | Verificación |
| --- | --- | --- | --- |
| FR-030 | El Identity Provider deberá incluir en toda respuesta HTTP la cabecera `Strict-Transport-Security: max-age=31536000; includeSubDomains`. | BR-010; RFC 6797, sección 6.1. | prueba |
| FR-031 | El Identity Provider deberá incluir en toda respuesta HTTP la cabecera `X-Content-Type-Options: nosniff`. | BR-010. | prueba |
| FR-032 | El Identity Provider deberá incluir en toda respuesta HTTP la cabecera `Referrer-Policy: no-referrer`. | BR-010. | prueba |
| FR-033 | El Identity Provider deberá incluir en toda respuesta HTTP una cabecera `Content-Security-Policy` que contenga la directiva `frame-ancestors 'none'`. | BR-010; RFC 6749, sección 10.13; W3C CSP Level 3. | prueba |
| FR-034 | Si una pantalla de un contexto define su propia `Content-Security-Policy`, entonces el Identity Provider deberá conservar en ella la directiva `frame-ancestors 'none'` y no deberá añadir directivas que permitan más de lo que permite la política común. | BR-010 (se puede endurecer, nunca relajar). | inspección |
| FR-035 | El Identity Provider deberá incluir la cabecera `Cache-Control: no-store` en toda respuesta que contenga tokens, códigos o datos personales. | BR-010; RFC 6749, sección 5.1. | prueba |

### 10.8 Transmisor SSF y streams

| ID | Requisito | Justificación | Verificación |
| --- | --- | --- | --- |
| FR-036 | El servicio de seguridad deberá aportar a `key-management` los metadatos del transmisor SSF (`issuer`, `jwks_uri`, `delivery_methods_supported` con los métodos push de la RFC 8935 y poll de la RFC 8936, `configuration_endpoint`, `status_endpoint` y `verification_endpoint`) para que se publiquen en `/.well-known/ssf-configuration` junto con el documento de descubrimiento (FR-029 de `key-management`). | BR-012; OpenID Shared Signals Framework 1.0. | prueba |
| FR-037 | Si una petición a la API de streams o al endpoint de poll no trae un access token obtenido con `client_credentials` que la introspección de `authorization` declare activo, entonces el servicio de seguridad deberá responder con 401 `unauthenticated`; si el token no tiene el scope `ssf.manage` o `client-registry` responde que su cliente no es confidencial o no está activo, deberá responder con 403 `forbidden`; en ambos casos sin ejecutar la operación. | BR-012, BR-013, BR-020; FR-137 de `authorization`; FR-085 de `client-registry`. | prueba |
| FR-038 | Cuando un cliente receptor sin stream pida crear su stream con un método de entrega (push o poll) y los eventos que quiere recibir, el servicio de seguridad deberá crear un único stream para su `client_id` con estado `enabled` y devolver su configuración. | BR-012, BR-013, BR-020. | prueba |
| FR-039 | Si un cliente receptor que ya tiene un stream pide crear otro, entonces el servicio de seguridad deberá responder con código 409 sin crear un segundo stream. | BR-012 (un stream por `client_id`); OpenID Shared Signals Framework 1.0. | prueba |
| FR-040 | Cuando un cliente receptor pida leer la configuración de su stream, el servicio de seguridad deberá devolverla, o responder con código 404 y el error `not_found` si no tiene stream. | BR-013. | prueba |
| FR-041 | Cuando un cliente receptor pida actualizar la configuración de su stream (método de entrega, endpoint de entrega push o eventos pedidos), el servicio de seguridad deberá guardar la nueva configuración y devolverla. | BR-013. | prueba |
| FR-042 | Cuando un cliente receptor pida eliminar su stream, el servicio de seguridad deberá eliminarlo, descartar sus SETs pendientes y responder con código 204. | BR-013. | prueba |
| FR-043 | Cuando un cliente receptor pida leer el estado de su stream, el servicio de seguridad deberá devolver `enabled`, `paused` o `disabled`. | BR-013; OpenID Shared Signals Framework 1.0. | prueba |
| FR-044 | Cuando un cliente receptor pida cambiar el estado de su stream a `enabled`, `paused` o `disabled`, el servicio de seguridad deberá guardar el nuevo estado, salvo en el caso de FR-071. | BR-013, BR-027. | prueba |
| FR-045 | Cuando un cliente receptor pida un evento de verificación con un valor `state`, el servicio de seguridad deberá entregarle por su stream un SET de verificación que contenga ese `state`. | BR-013; OpenID Shared Signals Framework 1.0. | prueba |
| FR-046 | El servicio de seguridad deberá entregar en cada stream solo los tipos de evento que estén a la vez entre los pedidos por el cliente y los de BR-016. | BR-016; OpenID Shared Signals Framework 1.0 (`events_requested`, `events_delivered`). | prueba |
| FR-047 | Cuando el administrador consulte el stream de un `client_id`, el servicio de seguridad deberá devolver su configuración y su estado, o responder con código 404 y el error `not_found` si ese cliente no tiene stream. | BR-013. | prueba |
| FR-048 | Cuando el administrador pida deshabilitar el stream de un `client_id`, el servicio de seguridad deberá cambiar su estado a `disabled` y responder con código 204. | BR-013. | prueba |
| FR-070 | Mientras un stream esté en `paused` o `disabled` por decisión del cliente o del administrador, el servicio de seguridad deberá descartar los SETs que se generarían para él, sin acumularlos, y guardar un evento de auditoría por cada SET descartado. | BR-027. | prueba |
| FR-071 | Si un cliente receptor pide poner en `enabled` un stream que el administrador deshabilitó, entonces el servicio de seguridad deberá responder con 403 `forbidden` sin cambiar su estado. | BR-027. | prueba |

### 10.9 Emisión de SETs

| ID | Requisito | Justificación | Verificación |
| --- | --- | --- | --- |
| FR-049 | Cuando el servicio de seguridad genere un SET, deberá pedir a `key-management` que lo firme con RS256 e incluir la cabecera `typ` `secevent+jwt`, los claims `iss`, `iat`, `jti`, `aud` igual al `client_id` del destinatario y `events`. | BR-014; RFC 8417, secciones 2.2 y 2.3; RFC 7518, sección 3.3. | prueba |
| FR-050 | El servicio de seguridad deberá identificar al usuario de cada SET con el formato `iss_sub`, con el `issuer` del Identity Provider y el `sub` del usuario. | BR-014; RFC 9493. | prueba |
| FR-051 | El servicio de seguridad deberá entregar SETs solo a destinatarios que tengan un stream con estado `enabled`; los generados para un stream en otro estado se descartan según FR-064 y FR-070. | BR-012, BR-015, BR-027. | prueba |
| FR-052 | Cuando el servicio de seguridad guarde un evento de revocación de `authorization` con causa cierre de sesión, expiración de la sesión, administrador, revocación de concesión, reuso de código o reuso de refresh token, deberá generar un SET CAEP `session-revoked` para cada par (`sub`, `client_id`) afectado que traiga el evento. | BR-015, BR-016; OpenID CAEP 1.0. | prueba |
| FR-053 | Cuando el servicio de seguridad guarde un evento de `identity-and-accounts` de cambio de contraseña (incluida la recuperación) o de alta o baja de un factor, deberá generar un SET CAEP `credential-change` para cada `client_id` que la consulta de pertenencia devuelva en ese momento y para cada `client_id` del evento de revocación de `authorization` con causa «cambio de contraseña» del mismo cambio, si lo hay. | BR-015, BR-016, BR-022; OpenID CAEP 1.0. | prueba |
| FR-054 | Cuando el servicio de seguridad guarde un evento de revocación de `authorization` con causa «baja de la cuenta» que indique que la cuenta pasó a `desactivada`, deberá generar un SET RISC `account-disabled` para cada `client_id` de ese evento y guardar esos `client_id` para el `sub`: si la cuenta se borra después, ya no quedarán tokens que los indiquen. Un evento con esa causa sin estado (originado por un cierre de sesión de `authentication`, FR-140 de `authorization`) no genera ninguna señal RISC `account-*`. | BR-015, BR-016, BR-023; OpenID RISC Profile 1.0. Aclaración: Usuario, 2026-12-08 (OQ-018 de `authorization`). | prueba |
| FR-055 | Cuando el servicio de seguridad guarde un evento de revocación de `authorization` con causa «baja de la cuenta» que indique que la cuenta pasó a `borrada`, deberá generar un SET RISC `account-purged` para cada `client_id` guardado para ese `sub` al pasar a `desactivada` (FR-054) o a `en borrado` (FR-080) y para cada `client_id` de ese evento, sin consultar a `consent-and-grants`. Los `client_id` guardados que ya avisó FR-087 no se repiten. Un evento con esa causa sin estado (originado por un cierre de sesión de `authentication`, FR-140 de `authorization`) no genera ninguna señal RISC `account-*`. | BR-015, BR-016, BR-023; OpenID RISC Profile 1.0. Aclaración: Usuario, 2026-12-08 (OQ-018 de `authorization`). | prueba |
| FR-056 | Cuando el servicio de seguridad guarde un evento de `identity-and-accounts` de reactivación de una cuenta, deberá generar un SET RISC `account-enabled` para cada `client_id` que la consulta de pertenencia devuelva en ese momento. | BR-015, BR-016; OpenID RISC Profile 1.0; FR-076 de `identity-and-accounts`. | prueba |
| FR-057 | Cuando se cree una alerta «muchas IP, una cuenta», el servicio de seguridad deberá generar un SET RISC `credential-compromise` para cada `client_id` que la consulta de pertenencia devuelva en ese momento para el `sub` sujeto de la alerta. | BR-008, BR-015, BR-016, BR-022; OpenID RISC Profile 1.0. | prueba |
| FR-077 | El servicio de seguridad no deberá generar SETs `credential-change` a partir de los eventos de `authentication` (cambio de contraseña, inscripción de factor o generación de códigos de respaldo). | BR-022. | prueba |
| FR-078 | Cuando el servicio de seguridad genere un SET `credential-change`, deberá incluir `credential_type` `password` para un cambio de contraseña o `totp` para un factor, y `change_type` `update` para un cambio de contraseña, `create` para el alta de un factor y `delete` para la baja de un factor. | BR-022; OpenID CAEP 1.0. | prueba |
| FR-079 | Cuando el servicio de seguridad genere un SET `credential-compromise`, deberá incluir `credential_type` `password`. | BR-022; OpenID RISC Profile 1.0. | prueba |
| FR-080 | Cuando el servicio de seguridad guarde un evento de revocación de `authorization` con causa «baja de la cuenta» que indique que la cuenta pasó a `en borrado`, deberá generar un SET RISC `account-disabled` para cada `client_id` de ese evento y guardar esos `client_id` para el `sub`. Un evento con esa causa sin estado (originado por un cierre de sesión de `authentication`, FR-140 de `authorization`) no genera ninguna señal RISC `account-*`. | BR-023; BR-014 de `identity-and-accounts`. Aclaración: Usuario, 2026-12-08 (OQ-018 de `authorization`). | prueba |
| FR-081 | Cuando el servicio de seguridad guarde un evento de `identity-and-accounts` de cancelación del borrado de una cuenta, deberá generar un SET RISC `account-enabled` para cada `client_id` que la consulta de pertenencia devuelva en ese momento, salvo que el evento indique que la cuenta volvió a `desactivada`: en ese caso no deberá generar ninguna señal, porque la cuenta sigue deshabilitada. | BR-023; BR-014 y FR-107 de `identity-and-accounts`; Usuario, 2027-01-01. | prueba |
| FR-087 | Cuando el servicio de seguridad guarde un evento de `identity-and-accounts` de eliminación de los datos de una cuenta, deberá generar un SET RISC `account-purged` para cada `client_id` guardado para ese `sub` al pasar a `desactivada` (FR-054) o a `en borrado` (FR-080) y olvidar esos `client_id`, sin consultar a `consent-and-grants`. | BR-016, BR-023; al pasar a `en borrado` se revocan todos los tokens, así que al eliminarse `authorization` no tiene qué revocar ni publica evento (FR-140 de `authorization`); FR-034 y FR-107 de `identity-and-accounts`; Usuario, 2027-01-01. | prueba |
| FR-084 | Si la consulta de pertenencia o la firma de `key-management` fallan o no responden al emitir un SET, entonces el servicio de seguridad deberá reintentarlas a 1 segundo y duplicar el intervalo hasta un máximo de 5 minutos dentro del mismo plazo de 24 horas de BR-017 y, si se agota, descartar el SET y guardar un evento de auditoría. | BR-025. | prueba |

### 10.10 Entrega push y poll

| ID | Requisito | Justificación | Verificación |
| --- | --- | --- | --- |
| FR-058 | Mientras un stream tenga entrega push, cuando el servicio de seguridad genere un SET para ese stream, deberá enviarlo al endpoint de entrega configurado según la RFC 8935 y darlo por entregado cuando el receptor responda con código 202. | BR-012, BR-017; RFC 8935, sección 2. | prueba |
| FR-059 | Si el receptor no confirma un SET enviado por push, entonces el servicio de seguridad deberá reintentar el envío a 1 segundo y duplicar el intervalo hasta un máximo de 5 minutos, durante 24 horas desde la generación del SET. | BR-017. | prueba |
| FR-060 | Si un SET enviado por push sigue sin confirmar 24 horas después de su generación, entonces el servicio de seguridad deberá descartarlo y guardar un evento de auditoría. | BR-017, BR-019. | prueba |
| FR-061 | Mientras un stream tenga entrega poll, cuando el cliente receptor pida sus SETs según la RFC 8936 con el access token de FR-037, el servicio de seguridad deberá devolverle los SETs pendientes y dejar de devolver los que el cliente reconozca. | BR-012, BR-017, BR-020; RFC 8936, sección 2. | prueba |
| FR-062 | Si un SET de un stream con entrega poll sigue sin reconocer 7 días después de su generación, entonces el servicio de seguridad deberá descartarlo y guardar un evento de auditoría. | BR-017, BR-019. | prueba |

### 10.11 Ciclo de vida del cliente

| ID | Requisito | Justificación | Verificación |
| --- | --- | --- | --- |
| FR-063 | Cuando `client-registry` avise que un cliente se suspendió, el servicio de seguridad deberá pausar su stream y confirmar el aviso. | BR-018. | prueba |
| FR-064 | Mientras el stream de un cliente esté pausado por su suspensión, el servicio de seguridad deberá descartar los SETs que se generarían para él, sin acumularlos, y guardar un evento de auditoría por cada SET descartado. | BR-018, BR-027. | prueba |
| FR-065 | Cuando `client-registry` avise que un cliente suspendido se reactivó, el servicio de seguridad deberá devolver su stream al estado que tenía antes de la suspensión (FR-072), de modo que un stream `disabled` sigue `disabled`, y confirmar el aviso. | BR-018, BR-027. | prueba |
| FR-066 | Cuando `client-registry` avise que un cliente se revocó, el servicio de seguridad deberá eliminar su stream y confirmar el aviso. | BR-018. | prueba |
| FR-067 | Cuando llegue un aviso de `client-registry` repetido que ya se aplicó, el servicio de seguridad deberá confirmarlo sin volver a aplicarlo. | Los avisos llegan por el `EventBus` con entrega al menos una vez (BR-002). | prueba |
| FR-072 | Cuando el servicio de seguridad pause un stream por la suspensión de su cliente, deberá guardar el estado que tenía antes (`enabled`, `paused` o `disabled`). | BR-027. | prueba |
| FR-073 | Cuando `client-registry` avise que un cliente se eliminó, el servicio de seguridad deberá eliminar su stream y confirmar el aviso. | BR-027. | prueba |

### 10.12 Auditoría propia

| ID | Requisito | Justificación | Verificación |
| --- | --- | --- | --- |
| FR-068 | Cuando se cree una alerta, falle o se confirme un envío al webhook, se bloquee una IP automáticamente, el administrador desbloquee una IP, expire un bloqueo, se cree, actualice, elimine, pause, reanude o verifique un stream, se entregue un SET (push confirmado o poll reconocido) o se descarte un SET por los plazos de 24 horas o 7 días, por estar su stream en `paused` o `disabled` o por agotar los reintentos de emisión, el servicio de seguridad deberá guardar un evento de auditoría. | BR-019, BR-025, BR-027. | prueba |
| FR-069 | El servicio de seguridad deberá guardar en cada evento de auditoría el tipo, el instante, el actor cuando lo haya (el cliente, el administrador o el contexto que avisa) y los identificadores del objeto afectado (id de alerta, IP, `client_id` o `jti` del SET), sin secretos ni valores de tokens. | BR-019; NFR-005. | inspección |
| FR-085 | Cuando el administrador consulte la auditoría propia con cualquier combinación de filtros por tipo, `client_id`, IP y rango de fechas, o sin filtros, el servicio de seguridad deberá devolver los eventos que cumplan todos los filtros enviados, de más reciente a más antiguo, en páginas de 100. | BR-026. | prueba |
| FR-086 | Cuando el administrador consulte la auditoría propia, el servicio de seguridad deberá guardar un evento de auditoría. | BR-026. | prueba |

### 10.13 IP del cliente detrás de un proxy

| ID | Requisito | Justificación | Verificación |
| --- | --- | --- | --- |
| FR-088 | Cuando una conexión venga de un proxy de confianza configurado, el Identity Provider deberá usar como IP del cliente la que ese proxy indique en la cabecera acordada, en los límites, los bloqueos y la auditoría de todos los contextos. | BR-029; sin esto, «una IP, muchas cuentas» bloquearía a todos los usuarios; derivado de ADR-006, aprobado por el usuario el 2027-01-01. | prueba |
| FR-089 | Si una conexión no viene de un proxy de confianza o no hay ninguno configurado, entonces el Identity Provider deberá usar la IP del socket e ignorar la cabecera. | BR-029; la cabecera se puede falsificar; derivado de ADR-006, aprobado por el usuario el 2027-01-01. | prueba |
| FR-090 | Si una conexión de un proxy de confianza no trae una IP válida en la cabecera, entonces el Identity Provider deberá tratar la petición como sin IP conocida, sin usar la del proxy, y registrar el fallo en su log. | BR-029; las operaciones que exigen la IP ya responden 503; derivado de ADR-006, aprobado por el usuario el 2027-01-01. | prueba |

## 11. Reglas de negocio y flujos

### Reglas de negocio

| ID | Regla | Aplica a | Fuente |
| --- | --- | --- | --- |
| BR-001 | Solo se copian a la copia central estos tipos de evento. `client-registry`: suspensión, reactivación, revocación, promoción, degradación, eliminación y rotación de `client_secret`. `identity-and-accounts`: cambio de correo, contraseña, factor, estado y rol. `authentication`: inicio de sesión exitoso, fallo de credenciales o de factor, bloqueo, inscripción de factor, generación de códigos de respaldo, cambio de contraseña y cierre de sesión con causa. `authorization`: revocaciones con cualquiera de las 11 causas de FR-116 de `authorization` y rechazos de FR-117 de `authorization` (reuso de código, reuso de refresh token, fallo de PKCE, fallo de autenticación del cliente y límite de intentos). `consent-and-grants`: revocación de concesión, recorte por cambio de confianza y eliminación por cuenta borrada. `key-management`: revocación de clave, fallo de rotación y deshabilitación por límite. | FR-001, FR-003 | Usuario, 2026-12-07 |
| BR-002 | Cada contexto conserva su auditoría local, que es la fuente de verdad, y además publica sus eventos de seguridad por el `EventBus` con Transactional Outbox (entrega garantizada al menos una vez). Como un evento puede llegar más de una vez, la ingesta es idempotente: un mismo evento se guarda una sola vez. Los eventos copiados conservan los campos del evento de origen más el contexto de origen, son inmutables y se eliminan automáticamente a los 90 días. | FR-001, FR-002, FR-004, FR-005, FR-067, NFR-006 | Usuario, 2026-12-07 |
| BR-003 | La API de administración exige una cuenta administradora activa con `acr` `mfa` (BR-021 de `identity-and-accounts`; RFC 9470) y usa los errores de BR-019 de `authorization`. La consulta unificada admite filtros combinables por contexto de origen, `sub`, `client_id`, tipo de evento y rango de fechas, con orden de más reciente a más antiguo y páginas de 100. | FR-006 a FR-008 | Usuario, 2026-12-07 |
| BR-004 | Detecciones del MVP, con valores fijos y no configurables: (1) «una IP, muchas cuentas»: al menos 50 inicios de sesión fallidos contra al menos 20 cuentas distintas desde la misma IP en una ventana deslizante de 15 minutos; (2) «muchas IP, una cuenta»: al menos 50 inicios de sesión fallidos contra la misma cuenta desde al menos 10 IP distintas en una ventana deslizante de 60 minutos; en (1) y (2) solo cuentan los fallos con `sub` conocido; (3) «reuso de credenciales»: rechazos de `authorization` por reuso de código o de refresh token; (4) «fallos operativos»: fallo de rotación y deshabilitación por límite de `key-management`. | FR-009 a FR-013 | Usuario, 2026-12-07 |
| BR-005 | Deduplicación: las detecciones de umbral (1 y 2 de BR-004) crean como máximo una alerta por tipo de detección y por IP o cuenta en cada ventana de detección; las demás (3 y 4) crean exactamente una alerta por hecho. | FR-014, FR-015 | Usuario, 2026-12-07 |
| BR-006 | Las alertas son de solo lectura e inmutables, no tienen estados y se conservan indefinidamente. El administrador las consulta con filtros por tipo de detección, rango de fechas, `sub`, IP y `client_id`, de más reciente a más antigua, en páginas de 100. | FR-016, FR-017 | Usuario, 2026-12-07 |
| BR-007 | Canales de alerta: la API de administración y un webhook. El operador configura la URL y el secreto HMAC. El cuerpo es JSON con el id de la alerta, el tipo de detección, el sujeto (IP, `sub`, `client_id` o `kid`), la ventana y el instante; la firma es el HMAC-SHA256 en hexadecimal del cuerpo en la cabecera `X-Yimall-Signature` y el instante va en `X-Yimall-Timestamp`. Los reintentos empiezan a 1 segundo y duplican el intervalo hasta 5 minutos, sin límite de intentos. La alerta sigue en la API pase lo que pase con el webhook. | FR-017 a FR-022 | Usuario, 2026-12-07 |
| BR-008 | Las únicas acciones automáticas ante una detección son el bloqueo global de IP (BR-009) y la emisión de una señal a los clientes (`credential-compromise`, BR-016). | FR-023, FR-057 | Usuario, 2026-12-07 |
| BR-009 | Bloqueo global de IP: lo dispara solo la detección «una IP, muchas cuentas»; dura 1 hora y expira solo. Se aplica a los endpoints de inicio de sesión del usuario final (`authentication`), al token endpoint (`authorization`) y al registro dinámico de clientes (`client-registry`), que responden 429 con `Retry-After` igual a los segundos restantes. Esos contextos preguntan «¿IP bloqueada?» de forma síncrona con 2 segundos de espera; ante error o tiempo agotado fallan abierto (atienden la petición y lo registran). El administrador lista los bloqueos vigentes y su historial y puede desbloquear antes de la expiración; no puede añadir IP manualmente. | FR-023 a FR-029 | Usuario, 2026-12-07 |
| BR-010 | Cabeceras comunes de toda respuesta del Identity Provider: `Strict-Transport-Security: max-age=31536000; includeSubDomains`, `X-Content-Type-Options: nosniff`, `Referrer-Policy: no-referrer` y una `Content-Security-Policy` común mínima con `frame-ancestors 'none'`, que cada pantalla puede endurecer pero nunca relajar; además `Cache-Control: no-store` en toda respuesta que contenga tokens, códigos o datos personales. | FR-030 a FR-035 | Usuario, 2026-12-07 |
| BR-011 | En el MVP no hay límites globales de peticiones; cada contexto conserva los suyos. | — (sección 4; PROP-002) | Usuario, 2026-12-07 |
| BR-012 | Señales a clientes según OpenID Shared Signals Framework 1.0, CAEP 1.0 y RISC 1.0, con SETs de la RFC 8417. Entrega push (RFC 8935) y poll (RFC 8936), que el cliente elige al configurar su stream. Un stream por `client_id`. Son elegibles los clientes confidenciales en estado activo, de nivel `propio` o `tercero`. | FR-036 a FR-039, FR-051, FR-058, FR-061 | Usuario, 2026-12-07 |
| BR-013 | El cliente gestiona su propio stream con un access token obtenido con `client_credentials` y el scope `ssf.manage`: crear, leer, actualizar y eliminar el stream, leer y actualizar su estado y pedir un evento de verificación. El administrador, por la API de administración, consulta cualquier stream y deshabilita cualquier stream. No hay endpoints para añadir o quitar sujetos: los sujetos son implícitos (BR-015). | FR-037 a FR-048 | Usuario, 2026-12-07 |
| BR-014 | El único formato de sujeto es `iss_sub` (RFC 9493). Los SETs los firma `key-management` con RS256. | FR-049, FR-050 | Usuario, 2026-12-07 |
| BR-015 | Destinatarios: los clientes con los que el usuario tiene una concesión en `consent-and-grants` o tokens activos emitidos por `authorization`, evaluados con el estado anterior al cambio que origina el evento, según el detalle de cada evento en BR-016. | FR-051 a FR-057 | Usuario, 2026-12-07 |
| BR-016 | Mapeo de señales. CAEP `session-revoked`: eventos de revocación de `authorization` con causa cierre de sesión, expiración de la sesión, administrador, revocación de concesión, reuso de código o reuso de refresh token; destinatarios: los `client_id` que trae ese evento. CAEP `credential-change`: cambio de contraseña o de factor (eventos de `identity-and-accounts` o `authentication`); destinatarios: consulta síncrona de pertenencia al emitir más los `client_id` del evento de revocación de `authorization` con causa «cambio de contraseña», si lo hay. RISC `account-disabled` y `account-purged`: evento de revocación de `authorization` con causa «baja de la cuenta», que indica si la cuenta se desactivó o se borró; destinatarios: solo los `client_id` de ese evento, sin esperar a `consent-and-grants`. RISC `account-purged` también: evento de eliminación de los datos de `identity-and-accounts`; destinatarios: los `client_id` guardados (BR-023). RISC `account-enabled`: evento de reactivación de cuenta de `identity-and-accounts`; destinatarios: consulta de pertenencia al emitir. RISC `credential-compromise`: solo la detección «muchas IP, una cuenta»; destinatarios: consulta de pertenencia al emitir. | FR-046, FR-052 a FR-057 | Usuario, 2026-12-07 |
| BR-017 | Push: ante un fallo, reintentos desde 1 segundo, duplicando el intervalo hasta 5 minutos, durante 24 horas; después el SET se descarta y se audita. Poll: los SETs sin reconocer se conservan 7 días; después se descartan y se auditan. | FR-058 a FR-062 | Usuario, 2026-12-07 |
| BR-018 | Ciclo de vida del cliente (avisos de `client-registry`): suspendido → el stream se pausa y los SETs generados mientras tanto se descartan, sin acumularse; reactivado → el stream pausado se reanuda; revocado → el stream se elimina. | FR-063 a FR-066 | Usuario, 2026-12-07 |
| BR-019 | La auditoría propia registra: alerta creada; envío al webhook fallido o confirmado; IP bloqueada automáticamente, desbloqueada por el administrador o expirada; stream creado, actualizado, eliminado, pausado o reanudado y verificado, con su actor (cliente o administrador); SET entregado (push confirmado o poll reconocido) y SET descartado por los plazos de 24 horas o 7 días. Se conserva indefinidamente y es inmutable. | FR-060, FR-062, FR-068, FR-069, NFR-007 | Usuario, 2026-12-07 |
| BR-020 | Excepción de `client-registry` para señales: cualquier cliente confidencial activo, `propio` o `tercero`, puede pedir el scope `ssf.manage` y usar `client_credentials` solo con ese scope. El endpoint de poll usa el mismo access token. | FR-037, FR-038, FR-061 | Usuario, 2026-12-07 (responde OQ-001) |
| BR-021 | Formato del webhook: método POST; campos `id`, `type`, `subject` (objeto con `ip`, `sub`, `client_id` y `kid`, cada uno cuando aplique), `window_start`, `window_end` y `occurred_at`; instantes RFC 3339 en UTC; valores de `type`: `ip_many_accounts`, `account_many_ips`, `credential_reuse`, `key_rotation_failure` y `key_disabled_by_limit`; `X-Yimall-Timestamp` en segundos Unix; firma HMAC-SHA256 en hexadecimal sobre `<timestamp>.<cuerpo>` en `X-Yimall-Signature`; cualquier respuesta 2xx confirma; 10 segundos de espera por intento. | FR-018 a FR-021, FR-074 a FR-076 | Usuario, 2026-12-07 (responde OQ-006) |
| BR-022 | Señales de credencial: `credential-change` solo lo origina `identity-and-accounts` (cambio de contraseña, incluida la recuperación, y alta o baja de un factor); los eventos equivalentes de `authentication` no generan SET. `credential_type` es `password` o `totp` y `change_type` es `create`, `update` o `delete`. `credential-compromise` lleva `credential_type` `password`. | FR-053, FR-057, FR-077 a FR-079 | Usuario, 2026-12-07 (responde OQ-007) |
| BR-023 | Ciclo de borrado: el evento de revocación de `authorization` originado por el aviso de `identity-and-accounts` indica el estado alcanzado (`desactivada`, `en borrado` o `borrada`). `desactivada` y `en borrado` → `account-disabled` a los `client_id` de esa revocación, que se guardan; cancelación del borrado → `account-enabled` a los destinatarios por consulta de pertenencia, como en la reactivación, salvo que la cuenta vuelva a `desactivada`, que no genera señal; eliminación de los datos (evento de `identity-and-accounts`) o `borrada` → `account-purged` a los `client_id` guardados. El evento con la causa «baja de la cuenta» originado por un cierre de sesión de `authentication` no lleva estado y no genera señales RISC `account-*` (Usuario, 2026-12-08). | FR-054, FR-055, FR-080, FR-081, FR-087 | Usuario, 2026-12-07 (responde OQ-008); Usuario, 2027-01-01 |
| BR-024 | Bloqueos de IP: el listado del administrador filtra por IP y por bloqueo vigente o histórico, de más reciente a más antiguo, en páginas de 100. Una nueva alerta `ip_many_accounts` para una IP ya bloqueada reinicia el bloqueo a 1 hora. | FR-026, FR-082 | Usuario, 2026-12-07 (responde OQ-009) |
| BR-025 | Dependencias que no responden: las API (de administración y del cliente) fallan cerrado con 503 `temporarily_unavailable` tras 2 segundos si `identity-and-accounts`, la introspección de `authorization` o `client-registry` no responden. La emisión de SETs reintenta las consultas de destinatarios y la firma de `key-management` desde 1 segundo, duplicando el intervalo hasta 5 minutos, dentro de las mismas 24 horas; después descarta el SET y lo audita. | FR-068, FR-083, FR-084 | Usuario, 2026-12-07 (responde OQ-010) |
| BR-026 | El administrador consulta la auditoría propia con filtros por tipo, `client_id`, IP y rango de fechas, de más reciente a más antiguo, en páginas de 100; cada consulta se audita. | FR-085, FR-086 | Usuario, 2026-12-07 (responde OQ-011) |
| BR-027 | Estados del stream: mientras el cliente lo tenga en `paused` o `disabled`, los SETs que se generen se descartan y se auditan, como con un cliente suspendido. El cliente no puede volver a `enabled` un stream que deshabilitó el administrador. Al suspenderse el cliente, el stream se pausa y recuerda su estado previo; al reactivarse, vuelve a ese estado (si era `disabled`, sigue `disabled`). Al eliminarse el cliente en `client-registry`, su stream se elimina. | FR-044, FR-051, FR-064, FR-065, FR-068, FR-070 a FR-073 | Usuario, 2026-12-07 (responde OQ-003, OQ-004 y OQ-005) |
| BR-028 | Decisiones confirmadas: la `Content-Security-Policy` común es solo `frame-ancestors 'none'`; los 90 días de la copia central se cuentan desde que se guarda; un SET por par (`sub`, `client_id`); un segundo stream responde 409; la entrega push se da por entregada con 202; eliminar un stream descarta sus SETs pendientes; desbloquear responde 204 o 404 `not_found`; un filtro con formato inválido responde 400 `invalid_request`; el webhook usa POST. | FR-005, FR-007, FR-018, FR-027, FR-033, FR-039, FR-042, FR-052, FR-058 | Usuario, 2026-12-07 (responde OQ-002) |
| BR-029 | La IP del cliente se resuelve en un solo punto para todo el Identity Provider. Los proxies de confianza los configura el operador; por defecto no hay ninguno. El proxy sobrescribe la cabecera con la IP que ve, sin conservar la que envíe el cliente. | FR-088 a FR-090 | derivada de ADR-006, aprobado por el usuario el 2027-01-01 |

### Flujos

Ingesta, detección y acciones:

```mermaid
sequenceDiagram
    participant O as Contexto de origen
    participant EB as EventBus (outbox)
    participant AS as audit-and-security
    participant KM as key-management
    participant W as Webhook
    participant C as Cliente receptor
    O->>O: Guarda evento local y en outbox
    O->>EB: Publica evento (al menos una vez)
    EB->>AS: Evento
    alt Identificador ya guardado
        AS->>AS: No guardar de nuevo (FR-002)
    else Nuevo
        AS->>AS: Guardar en copia central (FR-001)
        AS->>AS: Evaluar detecciones (FR-009 a FR-015)
        opt Se crea alerta
            AS->>W: POST firmado (FR-018 a FR-021)
            opt «una IP, muchas cuentas»
                AS->>AS: Bloquear IP 1 h (FR-023)
            end
        end
        opt Evento o alerta con señal (BR-016)
            AS->>AS: Calcular destinatarios (BR-015)
            AS->>KM: Firmar SET RS256 (FR-049)
            AS->>C: Push (FR-058) o disponible por poll (FR-061)
        end
    end
```

Bloqueo de IP en un punto de entrada:

```mermaid
sequenceDiagram
    participant B as Navegador o cliente
    participant X as authentication / authorization / client-registry
    participant AS as audit-and-security
    B->>X: Petición desde IP 203.0.113.7
    X->>AS: ¿IP bloqueada? (espera 2 s)
    alt bloqueada (N segundos)
        AS-->>X: bloqueada, N (FR-025)
        X-->>B: 429, Retry-After: N (FR-028)
    else no_bloqueada
        AS-->>X: no_bloqueada
        X->>X: Procesar petición
    else Error o sin respuesta en 2 s
        X->>X: Registrar fallo y procesar petición (FR-029)
    end
```

Ciclo de vida de un bloqueo de IP:

```mermaid
stateDiagram-v2
    [*] --> Vigente: Alerta «una IP, muchas cuentas» (FR-023)
    Vigente --> Expirado: Pasa 1 hora (FR-024)
    Vigente --> Desbloqueado: El administrador desbloquea (FR-027)
    Expirado --> [*]
    Desbloqueado --> [*]
```

Ciclo de vida de un stream:

```mermaid
stateDiagram-v2
    [*] --> enabled: El cliente lo crea (FR-038)
    enabled --> paused: Cliente suspendido (FR-063) o el cliente lo pide (FR-044)
    paused --> enabled: Cliente reactivado (FR-065) o el cliente lo pide (FR-044)
    enabled --> disabled: El administrador lo deshabilita (FR-048) o el cliente lo pide (FR-044)
    paused --> disabled: El administrador lo deshabilita (FR-048)
    enabled --> [*]: El cliente lo elimina (FR-042) o cliente revocado (FR-066)
    paused --> [*]: El cliente lo elimina (FR-042) o cliente revocado (FR-066)
    disabled --> [*]: El cliente lo elimina (FR-042) o cliente revocado (FR-066)
```

El cliente no puede volver a `enabled` un stream que deshabilitó el administrador (FR-071). Al suspenderse el cliente, el stream se pausa y recuerda su estado previo; al reactivarse vuelve a ese estado (FR-072, FR-065). Si el cliente se elimina en `client-registry`, el stream se elimina (FR-073). Mientras el stream no esté en `enabled`, los SETs se descartan y se auditan (FR-064, FR-070).

### Matriz CRUD

| Entidad | Administrador | Cliente receptor | Operador | Contextos de origen | Contextos que aplican el bloqueo | `client-registry` |
| --- | --- | --- | --- | --- | --- | --- |
| Evento de la copia central | R | — | — | C (al publicar) | — | C (al publicar) |
| Alerta | R | — | — | — | — | — |
| Bloqueo de IP | R, U (desbloquear) | — | — | — | R («¿IP bloqueada?») | R («¿IP bloqueada?») |
| Stream | R, U (deshabilitar) | C R U D (el suyo) | — | — | — | U D (por aviso: pausar, reanudar, eliminar) |
| SET pendiente | — | R, D (al reconocer por poll) | — | — | — | — |
| Configuración del webhook | — | — | C U (en el despliegue) | — | — | — |
| Evento de auditoría propio | R | — | — | — | — | — |

El servicio de seguridad crea las alertas, los bloqueos, los SETs y los eventos de auditoría propios. El administrador consulta la auditoría propia (FR-085).

## 12. Datos

| Entidad | Campo | Tipo | Obligatorio | Validación | Notas |
| --- | --- | --- | --- | --- | --- |
| Evento de la copia central | identificador del evento de origen | texto | sí | Único en la copia central | FR-002. |
| Evento de la copia central | contexto de origen | uno de los seis contextos | sí | — | FR-001. |
| Evento de la copia central | tipo | texto | sí | Tipo de BR-001 | — |
| Evento de la copia central | campos del evento de origen | según el contexto de origen | sí | Iguales a los del evento local | Por ejemplo, FR-086 de `authentication`. |
| Evento de la copia central | instante de guardado | instante UTC | sí | — | Base del plazo de 90 días (FR-005). |
| Alerta | id | texto opaco | sí | Único | — |
| Alerta | tipo de detección | una de las cuatro de BR-004 | sí | — | Valor de `type` en el webhook: FR-074. |
| Alerta | sujeto | IP, `sub`, `client_id` o `kid` | sí | Según el tipo | — |
| Alerta | ventana (inicio y fin) | instantes UTC | sí en detecciones de umbral | 15 o 60 minutos | — |
| Alerta | instante | instante UTC | sí | — | — |
| Bloqueo de IP | IP, alerta de origen, inicio, expiración prevista | — | sí | Expiración = inicio + 1 hora | FR-023. |
| Bloqueo de IP | fin y causa | instante UTC; `expirado` \| `desbloqueado` | sí si terminó | — | FR-024, FR-027. |
| Stream | `client_id` | texto | sí | Único (un stream por cliente) | BR-012. |
| Stream | método de entrega | push \| poll | sí | — | BR-012. |
| Stream | endpoint de entrega y cabecera de autorización | URL; texto | sí si push | — | La cabecera de autorización es un secreto (NFR-005). |
| Stream | eventos pedidos | conjunto de tipos | sí | — | FR-046. |
| Stream | estado | `enabled` \| `paused` \| `disabled` | sí | — | — |
| Stream | deshabilitado por el administrador | booleano | sí | — | Impide que el cliente vuelva a `enabled` (FR-071). |
| Stream | estado previo a la suspensión | `enabled` \| `paused` \| `disabled` | sí mientras el cliente esté suspendido | — | FR-072, FR-065. |
| `client_id` guardados por cuenta desactivada o en borrado | `sub`, conjunto de `client_id` | — | sí | — | FR-054, FR-080; se conservan si la cuenta se reactiva o se cancela su borrado; destinatarios de `account-purged` (FR-055, FR-087). |
| SET pendiente | `jti`, `client_id`, SET firmado, instante de generación | — | sí | — | Se descarta a las 24 horas (push) o 7 días (poll). |
| Configuración del webhook | URL, secreto HMAC | URL; secreto | no | — | Del operador. El secreto nunca se registra (NFR-005). |
| Evento de auditoría propio | tipo, instante, actor, identificadores del objeto afectado | — | sí (actor solo si lo hay) | — | FR-069. |

- **Retención y privacidad:** la copia central se elimina a los 90 días (NFR-006); las alertas y la auditoría propia se conservan indefinidamente y no se modifican (FR-016, NFR-007). Los SETs pendientes se descartan a las 24 horas (push) o a los 7 días (poll). Se guarda el `sub` (seudónimo) y la IP, no datos del perfil. Valores de tokens, cookies, secretos, cabeceras de autorización de los streams y el secreto HMAC no se registran (NFR-005).

## 13. Casos límite y manejo de errores

| Categoría | Caso | Comportamiento esperado | Requisito |
| --- | --- | --- | --- |
| Nulo / vacío | Consulta unificada o de alertas sin filtros | Se devuelven todos los registros, paginados | FR-006, FR-017 |
| Nulo / vacío | Inicio de sesión fallido sin `sub` conocido | No cuenta para las detecciones | FR-010 |
| Nulo / vacío | El operador no configuró el webhook | No se envía; la alerta sigue en la API | FR-018, FR-022 |
| Nulo / vacío | Ningún cliente con stream `enabled` es destinatario | No se genera ningún SET | FR-051 |
| Duplicados / idempotencia | El mismo evento llega dos veces del `EventBus` | Se guarda una vez; no crea alertas ni SETs duplicados | FR-002, FR-015 |
| Duplicados / idempotencia | La detección de umbral se sigue cumpliendo dentro de la ventana | No se crea otra alerta | FR-014 |
| Duplicados / idempotencia | Aviso repetido de `client-registry` | Se confirma sin reaplicar | FR-067 |
| Duplicados / idempotencia | Un cliente con stream pide crear otro | 409 | FR-039 |
| Duplicados / idempotencia | Alerta «una IP, muchas cuentas» para una IP que ya está bloqueada | El bloqueo se reinicia para expirar 1 hora después de la nueva alerta | FR-082 |
| Concurrencia | Un cambio de contraseña llega desde `identity-and-accounts` y desde `authentication` | Solo el evento de `identity-and-accounts` genera `credential-change` | FR-053, FR-077 |
| Concurrencia | El administrador desbloquea una IP que expira en ese momento | El primero que termina el bloqueo gana; el otro responde 404 `not_found` | FR-024, FR-027 |
| Permisos / visibilidad | Administrador sin `mfa` | 401 `insufficient_user_authentication` | FR-008 |
| Permisos / visibilidad | Cliente público o no activo pide crear un stream | 403 `forbidden` | FR-037 |
| Permisos / visibilidad | Token sin `ssf.manage` | 403 `forbidden` | FR-037 |
| Permisos / visibilidad | El cliente intenta reactivar un stream que el administrador deshabilitó | 403 `forbidden`; el estado no cambia | FR-071 |
| Límites | Evento con destinatario cuyo stream está en `paused` o `disabled` | SET descartado y auditado | FR-064, FR-070 |
| Límites | 49 fallos contra 20 cuentas, o 50 fallos contra 19 cuentas, desde una IP en 15 minutos | No hay alerta | FR-009 |
| Límites | Petición a un endpoint protegido con 1 segundo de bloqueo restante | 429 con `Retry-After: 1` | FR-028 |
| Límites | SET push sin confirmar a las 24 horas | Descartado y auditado | FR-060 |
| Límites | SET poll sin reconocer a los 7 días | Descartado y auditado | FR-062 |
| Límites | Evento de la copia central con 90 días | Eliminado | FR-005 |
| Ciclo de vida | Cliente suspendido con stream `paused` o `disabled` | Se pausa recordando el estado previo; al reactivarse vuelve a él (`disabled` sigue `disabled`) | FR-065, FR-072 |
| Ciclo de vida | Cliente eliminado en `client-registry` | Se elimina su stream | FR-073 |
| Ciclo de vida | Cuenta que pasa a `en borrado` | `account-disabled` a los `client_id` de la revocación, que se guardan | FR-080 |
| Ciclo de vida | Se cancela el borrado de una cuenta que vuelve a `activa` | `account-enabled` por consulta de pertenencia | FR-081 |
| Ciclo de vida | Se cancela el borrado de una cuenta que vuelve a `desactivada` | Ninguna señal | FR-081 |
| Ciclo de vida | La cuenta pasa a `borrada` después de `en borrado` | `account-purged` a los `client_id` guardados, aunque ya no queden tokens que revocar | FR-087 |
| Ciclo de vida | La cuenta se desactiva y después se borra | `account-purged` a los `client_id` guardados al desactivarla | FR-054, FR-087 |
| Fallo externo | «¿IP bloqueada?» no responde en 2 segundos | El contexto atiende la petición y registra el fallo | FR-029 |
| Fallo externo | El webhook no confirma | Reintentos 1 s, 2 s, 4 s… hasta 5 min, sin límite | FR-021 |
| Fallo externo | El receptor push no responde 202 | Reintentos durante 24 horas | FR-059 |
| Fallo externo | `identity-and-accounts`, la introspección o `client-registry` no responden en 2 segundos en una API | 503 `temporarily_unavailable` (falla cerrado) | FR-083 |
| Fallo externo | La consulta de pertenencia o la firma de `key-management` no responden al emitir un SET | Reintentos 1 s… 5 min dentro de 24 horas; después descarte auditado | FR-084 |
| Fallo externo | El webhook no responde en 10 segundos | Intento no confirmado; se reintenta | FR-076 |
| Nulo / vacío | Evento de revocación de `authorization` con causa «baja de la cuenta» sin estado de la cuenta (originado por un cierre de sesión de `authentication`) | Se guarda en la copia central y no genera ninguna señal RISC `account-*` | FR-054, FR-055, FR-080 |
| Permisos / visibilidad | Un cliente envía la cabecera de IP sin pasar por el proxy | Se ignora y se usa la IP del socket | FR-089 |

## 14. Requisitos no funcionales

| ID | Categoría | Requisito | Medida / umbral | Verificación |
| --- | --- | --- | --- | --- |
| NFR-001 | rendimiento | El servicio de seguridad deberá responder la consulta «¿IP bloqueada?» a tiempo. | p95 ≤ 50 ms a 50 solicitudes/s, medido en el servidor | prueba |
| NFR-002 | rendimiento | El servicio de seguridad deberá responder las peticiones de la API de administración a tiempo. | p95 ≤ 200 ms a 50 solicitudes/s, medido en el servidor | prueba |
| NFR-003 | disponibilidad | El servicio de seguridad deberá estar disponible. | 99,9 % mensual | análisis |
| NFR-004 | seguridad | El servicio de seguridad deberá atender solo por TLS. | 0 respuestas por HTTP sin TLS | prueba |
| NFR-005 | privacidad | Los valores de tokens, cookies, secretos (incluidos el secreto HMAC del webhook y las cabeceras de autorización de los streams) no deberán aparecer en logs, auditoría ni respuestas de error. | 0 apariciones en una búsqueda sobre logs, auditoría y respuestas de error de las pruebas | inspección |
| NFR-006 | retención | Los eventos de la copia central deberán eliminarse a los 90 días. | 0 eventos con más de 90 días tras la ejecución de la eliminación | prueba |
| NFR-007 | observabilidad | Los eventos de auditoría propios deberán conservarse indefinidamente y ser inmutables. | 0 eventos borrados o modificados; sin política de expiración | inspección |

## 15. Interfaces y recursos externos

| Interfaz / recurso | Propósito | Enlace / contrato |
| --- | --- | --- |
| `EventBus` (entrada) | Eventos de seguridad de los seis contextos; avisos de `client-registry` | FR-001 a FR-003, FR-063 a FR-067; [ADR-004](../../../adr/ADR-004-use-transactional-outbox-with-in-process-relay-for-guaranteed-integration.md) (Aceptado) de `EventBus` + Transactional Outbox |
| API de administración | Copia central, alertas, bloqueos de IP, streams, auditoría propia | FR-006 a FR-008, FR-017, FR-026, FR-027, FR-047, FR-048, FR-083, FR-085; BR-019 de `authorization`; RFC 9470 |
| «¿IP bloqueada?» (entrada síncrona) | `bloqueada` con segundos restantes / `no_bloqueada` | FR-025; BR-009 |
| Webhook de alertas (salida) | POST JSON firmado con HMAC-SHA256 | FR-018 a FR-021, FR-074 a FR-076; BR-021; RFC 2104; RFC 3339 |
| Metadatos del transmisor SSF | `/.well-known/ssf-configuration` | FR-036; FR-029 de `key-management`; OpenID Shared Signals Framework 1.0 |
| API de streams (cliente receptor) | Configuración, estado, verificación, poll | FR-037 a FR-046, FR-061; RFC 6750; RFC 8936 |
| Entrega push (salida) | SETs al endpoint del receptor | FR-058 a FR-060; RFC 8935 |
| `authorization` (salida) | Introspección; consulta de pertenencia (tokens activos por `sub`) | FR-037, FR-053, FR-056, FR-057; FR-137 de `authorization`; RFC 7662 |
| `consent-and-grants` (salida) | Consulta de pertenencia (concesiones por `sub`) | FR-053, FR-056, FR-057 |
| `client-registry` (salida) | Consulta síncrona del cliente | FR-037; FR-085 de `client-registry` |
| `identity-and-accounts` (salida) | ¿Administrador activo con `mfa`? | FR-008; FR-062 y FR-095 de `identity-and-accounts` |
| `key-management` (salida) | Firma RS256 de SETs | FR-049 |

Normas de referencia para este contexto:

| Norma | Sección | Uso en este documento |
| --- | --- | --- |
| [RFC 6749](https://www.rfc-editor.org/rfc/rfc6749) | 2.1 (cliente confidencial); 5.1 (`Cache-Control: no-store`); 10 (consideraciones de seguridad); 10.13 (clickjacking) | FR-033, FR-035, BR-012 |
| [RFC 6750](https://www.rfc-editor.org/rfc/rfc6750) | 2.1 (Bearer en la cabecera `Authorization`) | FR-008, FR-037 |
| [RFC 7009](https://www.rfc-editor.org/rfc/rfc7009) | Revocación de tokens (causa «cliente» de FR-116 de `authorization`) | BR-001 |
| [RFC 7662](https://www.rfc-editor.org/rfc/rfc7662) | 2 (introspección) | FR-037 |
| [RFC 9470](https://www.rfc-editor.org/rfc/rfc9470) | 3 (`insufficient_user_authentication`, `acr_values`) | FR-008 |
| [RFC 9700](https://www.rfc-editor.org/rfc/rfc9700) | Buenas prácticas de seguridad de OAuth 2.0 | BR-004, BR-010 |
| [RFC 8417](https://www.rfc-editor.org/rfc/rfc8417) | 2.2 (claims del SET); 2.3 (tipado explícito `secevent+jwt`) | FR-049 |
| [RFC 8935](https://www.rfc-editor.org/rfc/rfc8935) | 2 (entrega push) | FR-058 a FR-060 |
| [RFC 8936](https://www.rfc-editor.org/rfc/rfc8936) | 2 (entrega poll) | FR-061, FR-062 |
| [RFC 9493](https://www.rfc-editor.org/rfc/rfc9493) | Identificadores de sujeto (`iss_sub`) | FR-050; PROP-008 |
| [RFC 7519](https://www.rfc-editor.org/rfc/rfc7519) / [RFC 7515](https://www.rfc-editor.org/rfc/rfc7515) / [RFC 7518](https://www.rfc-editor.org/rfc/rfc7518) | JWT y JWS; RFC 7518, sección 3.3 (RS256) | FR-049 |
| [RFC 6797](https://www.rfc-editor.org/rfc/rfc6797) | 6.1 (cabecera `Strict-Transport-Security`) | FR-030 |
| [RFC 6585](https://www.rfc-editor.org/rfc/rfc6585) y [RFC 9110](https://www.rfc-editor.org/rfc/rfc9110) | RFC 6585, sección 4 (429); RFC 9110, sección 10.2.3 (`Retry-After`) | FR-028 |
| [RFC 2104](https://www.rfc-editor.org/rfc/rfc2104) | HMAC | FR-019 |
| [RFC 3339](https://www.rfc-editor.org/rfc/rfc3339) | Formato de fecha y hora | FR-075 |
| [OpenID Shared Signals Framework 1.0](https://openid.net/specs/openid-sharedsignals-framework-1_0.html) | Metadatos del transmisor, streams, estado y verificación | FR-036 a FR-048 |
| [OpenID CAEP 1.0](https://openid.net/specs/openid-caep-1_0.html) | `session-revoked`, `credential-change` | FR-052, FR-053; PROP-007 |
| [OpenID RISC Profile 1.0](https://openid.net/specs/openid-risc-1_0.html) | `account-disabled`, `account-purged`, `account-enabled`, `credential-compromise` | FR-054 a FR-057; PROP-007 |
| [OpenID Connect Core 1.0](https://openid.net/specs/openid-connect-core-1_0.html) | 16 (consideraciones de seguridad) | BR-004, BR-010 |
| [W3C CSP Level 3](https://www.w3.org/TR/CSP3/) | Directiva `frame-ancestors` | FR-033, FR-034 |
| Proxy inverso | IP del cliente en las conexiones de confianza | FR-088 a FR-090; [ADR-006](../../../adr/ADR-006-serve-identity-ui-apart-from-the-oidc-engine-on-one-origin.md) |

## 16. Consideraciones de entrega

- **Migración:** no hay datos previos; es un contexto nuevo.
- **Dependencia de arquitectura:** el ADR de `EventBus` + Transactional Outbox está registrado como [ADR-004](../../../adr/ADR-004-use-transactional-outbox-with-in-process-relay-for-guaranteed-integration.md) (Aceptado, 2026-12-09).
- **Cambios exigidos en otros contextos** (aplicados el 2026-12-07 en `client-registry` v0.10.0, `identity-and-accounts` v0.9.0, `authentication` v0.10.0, `authorization` v0.8.0, `consent-and-grants` v0.3.0 y `key-management` v0.8.0; el 2026-12-08 se respondieron OQ-035 de `client-registry` (v0.10.1, FR-101 y FR-107; FR-145 de `authorization`), OQ-016 de `authentication` (v0.10.1, FR-107), OQ-018 de `authorization` (v0.8.1, FR-140) y OQ-016 de `key-management` (v0.8.1, FR-041)):
	- Los seis contextos de origen: publicar por el `EventBus` con Transactional Outbox los tipos de evento de BR-001, cada uno con un identificador del evento de origen único. — aplicado: FR-102 de `client-registry`, FR-107 de `identity-and-accounts`, FR-106 de `authentication`, FR-138 de `authorization`, FR-054 de `consent-and-grants` y FR-042 de `key-management`
	- `authorization`: incluir en sus eventos de revocación los `client_id` afectados, con su `sub` (FR-052); indicar en la causa «baja de la cuenta» el estado alcanzado: `desactivada`, `en borrado` o `borrada` (FR-054, FR-055, FR-080; BR-023). — aplicado en `authorization` v0.8.0: FR-139 y FR-140 (la causa «baja de la cuenta» originada por un cierre de sesión de `authentication` no lleva estado; OQ-018 respondida en v0.8.1)
	- `authentication`, `authorization` y `client-registry`: consultar «¿IP bloqueada?» en los endpoints de BR-009 con 2 segundos de espera, fallar abierto y responder 429 con `Retry-After` (FR-028, FR-029). — aplicado: FR-107 y FR-108 de `authentication` (endpoints y pantalla de bloqueo según su OQ-016, respondida en v0.10.1), FR-142 y FR-143 de `authorization`, FR-104 y FR-105 de `client-registry`
	- Todos los contextos: aplicar las cabeceras comunes de FR-030 a FR-035 en sus respuestas. En las pantallas que ya definen `frame-ancestors 'none'` (NFR-008 de `consent-and-grants`) no cambia el comportamiento. — aplicado: FR-106 de `client-registry`, FR-108 de `identity-and-accounts`, FR-109 de `authentication`, FR-144 de `authorization`, FR-056 de `consent-and-grants` y FR-043 de `key-management`
	- `consent-and-grants` y `authorization`: responder la consulta de pertenencia síncrona (`client_id` con concesión, `client_id` con tokens activos, por `sub`). — aplicado: FR-055 de `consent-and-grants` y FR-141 de `authorization`
	- `key-management`: firmar los SETs con RS256 (FR-049) e incluir los metadatos del transmisor SSF en el descubrimiento, publicados en `/.well-known/ssf-configuration` (FR-036; FR-029 de `key-management`). — aplicado en `key-management` v0.8.0: FR-040 y FR-041 (el caso sin metadatos sigue el criterio de su FR-038; OQ-016 respondida en v0.8.1)
	- `client-registry`: hacer llegar a `audit-and-security` los avisos de suspensión, revocación, reactivación y eliminación de clientes (FR-063 a FR-066, FR-073). — aplicado en `client-registry` v0.10.0: FR-103
	- `client-registry`: excepción en BR-021 de ese contexto (cualquier cliente confidencial activo, `propio` o `tercero`, puede pedir el scope `ssf.manage`) y en su BR-003 (puede usar `client_credentials` solo con ese scope) (BR-020). — aplicado en `client-registry` v0.10.0: BR-002, BR-003 y BR-021 modificadas, FR-021 y FR-037 modificados, FR-100 y FR-101 añadidos (OQ-035 respondida en v0.10.1: lo garantizan el registro, FR-101 y FR-107, y `authorization`, FR-145)
	- `identity-and-accounts`: añadir `audit-and-security` al actor «Contextos con API de administración» (FR-062 y FR-095 de ese contexto). — aplicado en `identity-and-accounts` v0.9.0 (sección 6)
	- `authorization`: FR-137 (introspección para contextos internos sin comprobar `aud`) debe cubrir a `audit-and-security`. — aplicado en `authorization` v0.8.0: FR-137 y BR-017 modificados
- **Despliegue:** el operador configura la URL y el secreto HMAC del webhook (FR-018). Sin esa configuración no se envían alertas por webhook.
- **Rollback:** si el servicio de seguridad deja de responder, los puntos de entrada fallan abierto (FR-029) y no hay bloqueo; los contextos de origen siguen guardando su auditoría local y su outbox reintenta la publicación hasta que el servicio vuelva.

## 17. Preguntas abiertas

| ID | Pregunta | Responsable | Bloquea | Estado |
| --- | --- | --- | --- | --- |
| OQ-001 | El scope `ssf.manage` no existe en el catálogo de `client-registry`, y BR-021 de ese contexto solo permite scopes base al nivel `tercero`; además BR-003 de `client-registry` solo admite `client_credentials` en clientes registrados con initial access token. ¿Cómo se incorpora `ssf.manage` al catálogo, cómo lo obtiene un cliente confidencial `tercero` o sin `client_credentials` y con qué credencial se autentica el cliente en el endpoint de poll (RFC 8936)? | Usuario / `client-registry` | — | respondida (2026-12-07): excepción en `client-registry`; cualquier cliente confidencial activo puede pedir `ssf.manage` y usar `client_credentials` solo con ese scope; el poll usa el mismo token. Aplicado en BR-020, FR-037, FR-038, FR-061. |
| OQ-002 | ¿La `Content-Security-Policy` común debe incluir más directivas que `frame-ancestors 'none'` (por ejemplo, una política por defecto para las respuestas JSON)? Decidido (2026-12-07): mínima con `frame-ancestors 'none'`; no se añaden directivas sin decisión. | Usuario | — | respondida (2026-12-07): la CSP común es solo `frame-ancestors 'none'`. Aplicado en BR-028. |
| OQ-003 | ¿Qué pasa con los SETs generados mientras el propio cliente tiene su stream en `paused` o `disabled`: se descartan, se acumulan (y por cuánto tiempo) o no se generan? | Usuario | — | respondida (2026-12-07): se descartan y se auditan, como con un cliente suspendido. Aplicado en BR-027, FR-070. |
| OQ-004 | ¿Puede el cliente volver a poner en `enabled` un stream que el administrador deshabilitó? | Usuario | — | respondida (2026-12-07): no puede. Aplicado en BR-027, FR-071. |
| OQ-005 | ¿Qué estado toma el stream cuando un cliente se suspende con el stream ya en `paused` o `disabled`, y cuál al reactivarse? ¿Qué pasa con el stream de un cliente eliminado en `client-registry` (hoy solo se avisan suspensión, revocación y reactivación)? | Usuario / `client-registry` | — | respondida (2026-12-07): al suspenderse se pausa recordando el estado previo y al reactivarse vuelve a él (`disabled` sigue `disabled`); cliente eliminado → stream eliminado, con aviso de `client-registry`. Aplicado en BR-027, FR-065, FR-072, FR-073. |
| OQ-006 | Formato del webhook: ¿qué valor identifica cada tipo de detección y cómo se llaman los campos del cuerpo JSON; en qué formato va `X-Yimall-Timestamp` (y el instante del cuerpo); qué respuesta cuenta como confirmación y cuánto se espera cada intento? | Usuario | — | respondida (2026-12-07): valores y campos fijados; RFC 3339 UTC; `X-Yimall-Timestamp` en segundos Unix; firma sobre `<timestamp>.<cuerpo>`; 2xx confirma; 10 s por intento; POST. Aplicado en BR-021, FR-018 a FR-021, FR-074 a FR-076. |
| OQ-007 | Señales de credencial: ¿qué eventos exactos disparan `credential-change` (inscripción de factor, generación de códigos de respaldo, recuperación de contraseña); cómo se evita enviar dos SETs cuando `identity-and-accounts` y `authentication` registran el mismo cambio; qué valores de `credential_type` y `change_type` (CAEP) y de `credential_type` en `credential-compromise` (RISC) se usan? | Usuario | — | respondida (2026-12-07): solo `identity-and-accounts` (contraseña, incluida la recuperación; alta o baja de factor); `credential_type` `password` o `totp`; `change_type` `create`, `update` o `delete`; `credential-compromise` con `password`. Aplicado en BR-022, FR-053, FR-057, FR-077 a FR-079. |
| OQ-008 | Cuentas: ¿qué señal se emite cuando la cuenta pasa a `en borrado` (BR-014 de `identity-and-accounts`); la cancelación del borrado cuenta como reactivación para `account-enabled`; a quién se envía `account-purged` si los tokens ya se revocaron al pasar a `en borrado` o a `desactivada`? | Usuario / `authorization` | — | respondida (2026-12-07): `en borrado` → `account-disabled` y se guardan los `client_id`; cancelación → `account-enabled` por consulta; `borrada` → `account-purged` a los guardados; `authorization` indica el estado alcanzado. Aplicado en BR-023, FR-054, FR-055, FR-080, FR-081. |
| OQ-009 | Bloqueos de IP: ¿el listado del administrador tiene filtros y paginación; qué pasa con el bloqueo vigente si se crea otra alerta «una IP, muchas cuentas» para la misma IP (por ejemplo, tras fallar abierto)? | Usuario | — | respondida (2026-12-07): filtros por IP y vigente o histórico, páginas de 100, más reciente primero; una nueva alerta reinicia el bloqueo a 1 hora. Aplicado en BR-024, FR-026, FR-082. |
| OQ-010 | ¿Qué hace el servicio de seguridad si `identity-and-accounts`, la introspección de `authorization` o `client-registry` no responden al validar una petición de API, si `consent-and-grants` o `authorization` no responden la consulta de pertenencia al emitir un SET, o si `key-management` no firma un SET (tiempo de espera, respuesta y reintentos)? | Usuario | — | respondida (2026-12-07): las API fallan cerrado con 503 `temporarily_unavailable` tras 2 s; la emisión reintenta 1 s… 5 min dentro de 24 h y después descarta y audita. Aplicado en BR-025, FR-083, FR-084. |
| OQ-011 | ¿El administrador puede consultar la auditoría propia de este contexto (como FR-050 de `consent-and-grants`), con qué filtros, y se auditan sus consultas? | Usuario | — | respondida (2026-12-07): sí, con filtros por tipo, `client_id`, IP y rango de fechas, páginas de 100, más reciente primero; la consulta se audita. Aplicado en BR-026, FR-085, FR-086. |

## 18. Trazabilidad

### Requisitos → historias de usuario

| Requisito | Historias de usuario | Estado |
| --- | --- | --- |
| FR-001 a FR-005, BR-001, BR-002, BR-028 | [US-001](user-stories/US-001-central-copy-ingestion.md) | cubierto |
| FR-006 a FR-008, FR-083, BR-003, BR-025 | [US-002](user-stories/US-002-unified-admin-query.md) | cubierto |
| FR-009, FR-010, FR-014, FR-023, FR-024, FR-082, BR-004, BR-005, BR-008, BR-009, BR-024 | [US-003](user-stories/US-003-one-ip-many-accounts-detection-and-block.md) | cubierto |
| FR-010, FR-011, FR-014, BR-004, BR-005 | [US-004](user-stories/US-004-many-ips-one-account-detection.md) | cubierto |
| FR-012, FR-013, FR-015, BR-004, BR-005 | [US-005](user-stories/US-005-credential-reuse-and-key-failure-detections.md) | cubierto |
| FR-016, FR-017, BR-006 | [US-006](user-stories/US-006-alert-admin-query.md) | cubierto |
| FR-018 a FR-022, FR-074 a FR-076, BR-007, BR-021 | [US-007](user-stories/US-007-alert-webhook.md) | cubierto |
| FR-025, FR-028, FR-029, BR-009 | [US-008](user-stories/US-008-blocked-ip-check-by-contexts.md) | cubierto |
| FR-026, FR-027, BR-009, BR-024 | [US-009](user-stories/US-009-admin-blocked-ip-list-and-unblock.md) | cubierto |
| FR-030 a FR-035, BR-010, BR-011, BR-028 | [US-010](user-stories/US-010-common-security-headers.md) | cubierto |
| FR-036, BR-012 | [US-011](user-stories/US-011-ssf-transmitter-metadata.md) | cubierto |
| FR-037 a FR-046, FR-070, FR-071, FR-083, BR-012, BR-013, BR-020, BR-027 | [US-012](user-stories/US-012-client-stream-management.md) | cubierto |
| FR-047, FR-048, BR-013 | [US-013](user-stories/US-013-admin-stream-management.md) | cubierto |
| FR-049 a FR-052, FR-084, BR-014, BR-015, BR-016, BR-025 | [US-014](user-stories/US-014-set-format-and-session-revoked.md) | cubierto |
| FR-053, FR-077, FR-078, BR-016, BR-022 | [US-015](user-stories/US-015-credential-change-signal.md) | cubierto |
| FR-054, FR-055, FR-080, FR-081, FR-087, BR-016, BR-023 | [US-016](user-stories/US-016-account-disabled-and-purged-signals.md) | cubierto |
| FR-056, BR-015, BR-016 | [US-017](user-stories/US-017-account-enabled-signal.md) | cubierto |
| FR-057, FR-079, BR-008, BR-016, BR-022 | [US-018](user-stories/US-018-credential-compromise-signal.md) | cubierto |
| FR-058 a FR-060, BR-017 | [US-019](user-stories/US-019-push-delivery.md) | cubierto |
| FR-061, FR-062, BR-017, BR-020 | [US-020](user-stories/US-020-poll-delivery.md) | cubierto |
| FR-063 a FR-067, FR-072, FR-073, BR-018, BR-027 | [US-021](user-stories/US-021-client-lifecycle-stream-effects.md) | cubierto |
| FR-068, FR-069, FR-085, FR-086, BR-019, BR-026 | [US-022](user-stories/US-022-own-audit-trail.md) | cubierto |
| NFR-001 a NFR-007 | [US-023](user-stories/US-023-quality-and-non-functional.md) | cubierto |
| FR-088 a FR-090, BR-029 | [US-024](user-stories/US-024-client-ip-behind-trusted-proxy.md) | cubierto |

### Índice de propuestas

| ID | Título | Estado |
| --- | --- | --- |
| [PROP-001](proposals/PROP-001-end-user-security-activity-view.md) | Vista del usuario final de su actividad y alertas de seguridad | propuesta |
| [PROP-002](proposals/PROP-002-global-rate-limits.md) | Límites globales de peticiones | propuesta |
| [PROP-003](proposals/PROP-003-admin-email-alerts.md) | Alertas por correo a administradores | propuesta |
| [PROP-004](proposals/PROP-004-manual-ip-block.md) | Bloqueo manual de IP por el administrador | propuesta |
| [PROP-005](proposals/PROP-005-automatic-session-revocation-on-detection.md) | Revocación automática de sesiones y tokens ante una detección | propuesta |
| [PROP-006](proposals/PROP-006-unconfirmed-cross-context-notices-alert.md) | Alerta por avisos entre contextos sin confirmar durante 1 hora | propuesta |
| [PROP-007](proposals/PROP-007-additional-caep-risc-events.md) | Más eventos CAEP y RISC | propuesta |
| [PROP-008](proposals/PROP-008-additional-subject-formats.md) | Otros formatos de sujeto de la RFC 9493 | propuesta |
| [PROP-009](proposals/PROP-009-multiple-streams-per-client.md) | Varios streams por cliente | propuesta |
| [PROP-010](proposals/PROP-010-siem-export.md) | Exportación a un SIEM externo | propuesta |

## 19. Registro de cambios

| Versión | Fecha | Cambio | Autor |
| --- | --- | --- | --- |
| 0.1.0 | 2026-12-07 | Borrador inicial tras la sesión de decisiones (Usuario, 2026-12-07): copia central, consulta unificada, cuatro detecciones, alertas con webhook, bloqueo global de IP, cabeceras comunes y transmisor SSF con señales CAEP y RISC. Lista los cambios exigidos en otros contextos (sección 16, pendientes) y once preguntas abiertas. | Usuario y Claude |
| 0.2.0 | 2026-12-07 | Respondidas las OQ-001 a OQ-011 (Usuario, 2026-12-07). Añadidos FR-070 a FR-086 y BR-020 a BR-028; modificados FR-018 a FR-021, FR-026, FR-037, FR-038, FR-044, FR-051, FR-053 a FR-055, FR-057, FR-061, FR-064, FR-065 y FR-068; casos límite de la sección 13 definidos; nuevos cambios pendientes en `client-registry`, `authorization` e `identity-and-accounts` (sección 16). Desbloqueadas US-007, US-009, US-012, US-015, US-016, US-018 y US-020. | Usuario y Claude |
| 0.2.1 | 2026-12-07 | Sección 16: registrados los cambios aplicados en `client-registry` v0.10.0, `identity-and-accounts` v0.9.0, `authentication` v0.10.0, `authorization` v0.8.0, `consent-and-grants` v0.3.0 y `key-management` v0.8.0, y las preguntas abiertas que quedan en esos contextos. El ADR pendiente de `EventBus` + Transactional Outbox se enlaza como [ADR-004](../../../adr/ADR-004-use-transactional-outbox-with-in-process-relay-for-guaranteed-integration.md) (Propuesto) en el encabezado y las secciones 8, 15 y 16. Sin cambios de comportamiento. | Usuario y Claude |
| 0.2.2 | 2026-12-08 | Respuesta a OQ-018 de `authorization` (Usuario, 2026-12-08): aclarados FR-054, FR-055, FR-080 y BR-023 (un evento con causa «baja de la cuenta» sin estado, originado por un cierre de sesión de `authentication`, no genera señales RISC `account-*`) y añadido el caso límite de la sección 13. Sección 16 y encabezado actualizados con `client-registry` v0.10.1, `authentication` v0.10.1, `authorization` v0.8.1 y `key-management` v0.8.1 y las cuatro preguntas respondidas. US-016 de este contexto pendiente de revisar la aclaración. | Usuario y Claude |
| 0.2.3 | 2026-12-09 | ADR-004 pasa de Propuesto a Aceptado en las citas (Usuario, 2026-12-09). Sin cambios de comportamiento. | Usuario |
| 0.2.4 | 2026-12-09 | Sección 16: ADR-004 figura como Aceptado (2026-12-09) y se retira la frase de aceptación pendiente (Usuario, 2026-12-09). Sin cambios de comportamiento. | Usuario |
| 0.3.0 | 2027-01-01 | Añadido FR-087 (`account-purged` con el evento de eliminación de `identity-and-accounts`: al eliminarse la cuenta ya no quedan tokens y `authorization` no publica nada); modificados FR-055, FR-081 (cancelar el borrado de una cuenta que vuelve a `desactivada` no emite `account-enabled`), BR-016 y BR-023. El usuario aprueba los cambios de US-016 (Usuario, 2027-01-01). | Usuario y Claude |
| 0.4.0 | 2027-01-01 | Modificados FR-054 (guarda los `client_id` también al desactivar la cuenta, para que `account-purged` les llegue si después se borra), FR-055, FR-087 y BR-023; añadido el caso límite de la sección 13. El usuario aprueba los cambios de US-016 (Usuario, 2027-01-01). | Usuario y Claude |
| 0.5.0 | 2027-01-01 | Añadidos FR-088 a FR-090, BR-029 y US-024: IP del cliente detrás de un proxy de confianza, requisito previo de [ADR-006](../../../adr/ADR-006-serve-identity-ui-apart-from-the-oidc-engine-on-one-origin.md) (Propuesto). Pendiente de aprobación. | Usuario y Claude |
| 0.5.1 | 2027-01-01 | El usuario aprueba los cambios de v0.5.0; US-024 pasa a `ready` (Usuario, 2027-01-01). Sin cambios de comportamiento. | Usuario |
