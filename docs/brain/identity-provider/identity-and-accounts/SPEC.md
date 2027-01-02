# SPEC: identity-and-accounts (cuentas de usuario, verificación del correo y administración)

| Campo | Valor |
| --- | --- |
| Estado | en revisión |
| Versión | 0.14.0 |
| Responsable | `briancastro-bc` |
| Última actualización | 2027-01-02 |
| Relacionado | [README del Identity Provider](../README.md), [SPEC de authentication](../authentication/SPEC.md), [SPEC de authorization](../authorization/SPEC.md), [SPEC de client-registry](../client-registry/SPEC.md), [SPEC de key-management](../key-management/SPEC.md), [RFC 6749](https://www.rfc-editor.org/rfc/rfc6749), [RFC 6750](https://www.rfc-editor.org/rfc/rfc6750), [RFC 7636](https://www.rfc-editor.org/rfc/rfc7636), [RFC 8176](https://www.rfc-editor.org/rfc/rfc8176), [RFC 8252](https://www.rfc-editor.org/rfc/rfc8252), [RFC 9068](https://www.rfc-editor.org/rfc/rfc9068), [RFC 9106](https://www.rfc-editor.org/rfc/rfc9106), [RFC 9470](https://www.rfc-editor.org/rfc/rfc9470), [RFC 9562](https://www.rfc-editor.org/rfc/rfc9562), [RFC 9700](https://www.rfc-editor.org/rfc/rfc9700), [OpenID Connect Core 1.0](https://openid.net/specs/openid-connect-core-1_0.html), [OpenID Connect RP-Initiated Logout 1.0](https://openid.net/specs/openid-connect-rpinitiated-1_0.html), [WCAG 2.2](https://www.w3.org/TR/WCAG22/), [SPEC de consent-and-grants](../consent-and-grants/SPEC.md) v0.2.0, [SPEC de audit-and-security](../audit-and-security/SPEC.md) v0.2.0, [ADR-004](../../../adr/ADR-004-use-transactional-outbox-with-in-process-relay-for-guaranteed-integration.md) |

**Convenciones del documento.**

- Los requisitos usan la sintaxis EARS en español: "Cuando…", "Mientras…", "Si…, entonces…", "Donde…", siempre con "deberá".
- "El servicio de cuentas" es el sistema que describe este documento: el bounded context `identity-and-accounts` del Identity Provider.
- Un requisito marcado **(bloqueado por OQ-xxx)** no se puede implementar ni verificar del todo hasta resolver esa pregunta abierta (sección 17).
- Los nombres de parámetros, claims y errores del protocolo (`sub`, `email_verified`, `max_age`, `acr`, etc.) se escriben tal como los definen las RFC y OpenID Connect, sin traducir.
- "Página de error" es la definida en la BR-020 de `authorization`.
- "Operación sensible" es cambiar el correo, cambiar la contraseña o pedir el borrado de la cuenta propia.
- Las pantallas las dibuja `identity-web` ([SPEC de identity-web](../../identity-web/SPEC.md), [ADR-006](../../../adr/ADR-006-serve-identity-ui-apart-from-the-oidc-engine-on-one-origin.md)). Cuando un requisito dice que este contexto muestra una pantalla, una página o un mensaje, entrega por su API el paso o el error y `identity-web` lo muestra.

## 1. Resumen

El servicio de cuentas es el contexto del Identity Provider dueño de las cuentas de usuario de Yimall. Crea cuentas por autorregistro, por alta del administrador o por invitación; verifica el correo; guarda el perfil, las contraseñas, los factores y los códigos de respaldo; permite al usuario gestionar su cuenta y borrarla; registra la aceptación de los términos y de la política de datos; y permite al administrador gestionar las cuentas y el rol `admin`. Entrega a `authentication` la verificación de credenciales, a `authorization` el `sub`, los claims y el estado de la cuenta, y a todos los contextos la comprobación de que quien llama a una API de administración es administrador.

## 2. Planteamiento del problema

Los otros contextos del Identity Provider ya están especificados y dependen de este, que no tenía contenido. Sin él:

- nadie puede tener una cuenta, así que `authentication` no tiene contra qué verificar credenciales;
- `authorization` no puede emitir `sub` ni claims (su OQ-005) ni enterarse de las bajas de cuentas (su OQ-004);
- nadie puede usar las API de administración de `client-registry`, `key-management`, `authentication` y `authorization`, que delegan aquí la autenticación del administrador;
- el usuario no puede corregir ni suprimir sus datos personales, un derecho que reconoce en Colombia la Ley 1581 de 2012.

## 3. Objetivos y métricas de éxito

| Objetivo | Métrica | Meta | Cómo se mide |
| --- | --- | --- | --- |
| Desbloquear los otros contextos | OQ-001 y OQ-004 de `authentication`, y OQ-004 (parte de cuentas) y OQ-005 de `authorization`, respondidas | 4 de 4 | Estado de esas preguntas en sus SPEC |
| Altas que se completan | Autorregistros que verifican su correo en 24 horas / autorregistros iniciados | ≥ 80 % mensual | Eventos de auditoría (FR-073) |
| Supresión cumplida | Cuentas cuya gracia terminó hace más de 24 horas y que conservan datos personales de perfil | 0 | Consulta sobre las cuentas y la auditoría |
| Cuentas no ocupadas ni expuestas | Incidentes confirmados de pre-hijacking o de credenciales expuestas | 0 en los primeros 6 meses tras el lanzamiento | Registro de incidentes |

## 4. No objetivos

- Mostrar el inicio de sesión, pedir el segundo factor, mantener sesiones o recuperar contraseñas olvidadas (contexto `authentication`).
- Validar solicitudes de autorización, emitir o revocar tokens (contexto `authorization`).
- Decidir, mostrar o guardar el consentimiento de scopes y claims a un cliente (contexto `consent-and-grants`). La aceptación de términos y política de datos (sección 10.8) es otra cosa y sí es de este contexto.
- Definir roles de negocio de las aplicaciones de Yimall: el único rol es `admin`, del Identity Provider.
- Iniciar sesión con el teléfono o con el alias.
- Traducir las pantallas y los correos a otros idiomas: solo español.

## 5. Alcance

### Dentro del alcance (MVP)

- Alta de cuentas por autorregistro, por el administrador y por invitación.
- Verificación del correo con un código.
- Perfil: nombre, apellidos, alias, foto, fecha de nacimiento y teléfono de contacto.
- Autogestión: ver y editar el perfil, cambiar el correo, el teléfono y la contraseña, y borrar la cuenta con 30 días de gracia.
- Custodia y verificación de credenciales para `authentication`.
- Aceptación de términos y política de datos, y re-aceptación de versiones nuevas.
- Datos de cuenta para `authorization` y avisos de baja.
- Rol `admin` y comprobación del administrador para todos los contextos.
- Administración de cuentas: consultar, crear, invitar, editar, quitar factores, desactivar, reactivar, borrar, y otorgar o retirar el rol `admin`.
- Registro de auditoría.

### Fuera del alcance

| Ítem | Propuesta |
| --- | --- |
| Administrador: consultar sesiones de un usuario | [PROP-001](proposals/PROP-001-admin-query-user-sessions.md) |
| Administrador: cerrar sesiones de un usuario | [PROP-002](proposals/PROP-002-admin-close-user-sessions.md) |
| Administrador: levantar el bloqueo temporal de un usuario | [PROP-003](proposals/PROP-003-admin-unlock-user.md) |
| Creación de cuentas por otras aplicaciones de Yimall | [PROP-004](proposals/PROP-004-account-creation-by-applications.md) |
| Verificación del teléfono y su uso como identificador | [PROP-005](proposals/PROP-005-phone-verification.md) |
| Verificación de identidad con documento | [PROP-006](proposals/PROP-006-document-identity-verification.md) |
| CAPTCHA en el autorregistro | [PROP-007](proposals/PROP-007-registration-captcha.md) |
| Entrega del teléfono a los clientes con el scope `phone` | [PROP-008](proposals/PROP-008-phone-scope.md) |

## 6. Usuarios y actores

| Actor | Descripción | Permisos / capacidades |
| --- | --- | --- |
| Visitante | Persona sin cuenta que usa un navegador. | Registrarse, verificar su correo, completar un alta con un enlace. |
| Usuario final | Persona con cuenta activa. Hay un único tipo (BR-002 de `authentication`). | Gestionar solo su propia cuenta y aceptar términos. Con un enlace de cancelación, cancelar el borrado que pidió. |
| Administrador | Usuario final con el rol `admin`. Opera el Identity Provider. | Gestionar las cuentas ajenas y el rol `admin`, y consultar la auditoría. No ve credenciales ni puede fijar contraseñas. |
| Operador de despliegue | Persona que despliega el Identity Provider. | Definir el primer administrador y publicar versiones de los términos y de la política de datos. |
| `authentication` (interno) | Contexto que inicia sesiones. | Verificar y guardar credenciales, y recibir avisos. |
| `authorization` (interno) | Contexto que emite tokens. | Consultar claims y estado de la cuenta, y recibir avisos. |
| `consent-and-grants` (interno) | Contexto que guarda las concesiones de los usuarios a los clientes. | Recibir avisos de baja (FR-049). |
| `audit-and-security` (interno) | Contexto que guarda la copia central de los eventos de seguridad, detecta ataques y emite señales a los clientes. | Recibir por el `EventBus` los eventos de seguridad de este contexto (FR-107). |
| Contextos con API de administración (internos) | `client-registry`, `key-management`, `authentication`, `authorization`, `consent-and-grants` (FR-034 de ese contexto) y `audit-and-security` (FR-008 de ese contexto). | Preguntar si quien llama es administrador. |

## 7. Glosario

| Término | Definición | Ejemplo |
| --- | --- | --- |
| Cuenta | Registro de una persona en el Identity Provider: identificador, perfil, credenciales, estado y rol. | — |
| `sub` | Identificador único, opaco e inmutable de la cuenta (subject). | `7d4f0c1e-3b52-4a0e-9a53-0c4b1f5f2a10` |
| Claim | Dato sobre el usuario que el Identity Provider entrega a un cliente. | `email` |
| Alias | Nombre público único de la cuenta; claim `preferred_username`. | `ana.gomez` |
| Autorregistro | Alta que hace la propia persona en una página pública. | — |
| Alta del administrador | El administrador da todos los datos obligatorios y la persona solo fija su contraseña. | — |
| Invitación | El administrador da solo el correo y la persona completa los datos. | — |
| Enlace de alta | Enlace de un solo uso enviado por correo en las dos formas anteriores. | — |
| Código de verificación | Número de 6 dígitos enviado al correo para probar que la persona lo controla. | `493027` |
| Pendiente | Estado de una cuenta que aún no completó el alta; no puede iniciar sesión. | — |
| Gracia | Los 30 días entre pedir el borrado y eliminar los datos personales. | — |
| Factor | Segundo factor de autenticación: TOTP o código por correo. | — |
| TOTP | Código de un solo uso basado en el tiempo (RFC 6238). | — |
| `acr` / `mfa` | Nivel de la autenticación; `mfa` significa contraseña y segundo factor. | `mfa` |
| `max_age` | Parámetro de OpenID Connect: segundos máximos desde la última autenticación. | `300` |
| Cliente propio | Cliente de `client-registry` con nivel de confianza propio. | Páginas de cuenta |
| Pre-hijacking | Ataque que registra el correo de otra persona para controlar después su cuenta. | — |
| Términos | Términos de uso y política de tratamiento de datos, cada uno con versión. | — |
| E.164 | Formato internacional de teléfono: `+` y hasta 15 dígitos. | `+573001234567` |
| Argon2id | Función de hash de contraseñas (RFC 9106). | — |
| MiB | Mebibyte: 1.048.576 bytes. 2 MiB son 2.097.152 bytes. | — |
| `sistema` | Valor de «quien actúa» en un evento de auditoría que origina un proceso programado y no una persona (FR-105). | — |
| Transactional Outbox | Patrón en el que el servicio de cuentas guarda el evento en su propio esquema, en la misma transacción que el cambio, y lo entrega después al menos una vez ([ADR-004](../../../adr/ADR-004-use-transactional-outbox-with-in-process-relay-for-guaranteed-integration.md), Aceptado). | — |
| Cabeceras de seguridad comunes | Cabeceras HTTP que toda respuesta del Identity Provider incluye (BR-010 de `audit-and-security`). | `X-Content-Type-Options: nosniff` |

## 8. Supuestos, restricciones y dependencias

- **Supuestos:**
	- El visitante y el usuario final usan un navegador y tienen acceso a su correo.
- **Restricciones:**
	- Lenguaje Rust y base de datos Postgres (README del Identity Provider y del proyecto).
	- Pantallas servidas por `identity-web` en el mismo origen, en español, que requieren JavaScript (misma regla que la BR-021 de `authentication`).
	- Las páginas de cuenta son un cliente OpenID Connect propio (BR-018).
	- Ley 1581 de 2012 (protección de datos personales, Colombia).
	- La versión vigente de los términos y la de la política de datos, y la URL de cada una, son configuración del despliegue que fija el operador de despliegue. No hay API para cambiarlas. Cuando la configuración cambia una versión vigente, se exige la re-aceptación (BR-015).
- **Dependencias:**
	- `authentication`: inicia sesión, aplica `max_age`, inscribe factores y cierra sesiones. **Cambios aplicados allí (v0.6.0):** el identificador es solo el correo (BR-003, FR-015 y OQ-004), una causa de cierre «cambio de contraseña» (FR-052), el paso de re-aceptación de términos, el enlace «crear cuenta» y `prompt=create`, y delegar aquí la comprobación del TOTP.
	- `authorization`: ejecuta el flujo para las páginas de cuenta y las API de administración. **Cambios aplicados allí (v0.6.0):** responder OQ-005 y la parte de cuentas de OQ-004, reconocer la causa de cierre nueva (FR-126), aceptar `prompt=create` y responder según RFC 9470 en su API de administración.
	- `consent-and-grants`: recibe los avisos de baja con reintentos (FR-049, FR-050); con `borrada` elimina las concesiones de la cuenta y con `desactivada` o `en borrado` las conserva (FR-038 y FR-039 de [SPEC de consent-and-grants](../consent-and-grants/SPEC.md) v0.2.0).
	- `client-registry`: registro del cliente propio de las páginas de cuenta.
	- `client-registry` y `key-management`: responder según RFC 9470 a un administrador sin `mfa` en sus API de administración (FR-090). Aplicado en `client-registry` v0.8.0 (FR-096) y `key-management` v0.7.0 (FR-039).
	- Servidor SMTP, API de contraseñas filtradas y su lista local (OQ-002 de `authentication`).
	- `audit-and-security` ([SPEC de audit-and-security](../audit-and-security/SPEC.md) v0.2.0): recibe por el `EventBus` con Transactional Outbox ([ADR-004](../../../adr/ADR-004-use-transactional-outbox-with-in-process-relay-for-guaranteed-integration.md), Aceptado) los eventos de seguridad de este contexto (FR-107; BR-001 de ese contexto), define las cabeceras HTTP de seguridad comunes (FR-108) y usa la comprobación de administrador con `mfa` (FR-062 y FR-095; FR-008 de ese contexto).

## 9. Visión general de la solución

1. Un visitante se registra con su correo, sus datos y su contraseña, acepta los términos y escribe el código que recibe. Solo entonces la cuenta queda activa.
2. Un administrador también puede crear o invitar. La persona recibe un enlace válido 72 horas con el que fija su contraseña y acepta los términos.
3. `authentication` pide verificar la contraseña y los factores. Si hay una versión nueva de los términos, cede el control para que el usuario la acepte.
4. `authorization` pide los claims y el estado de la cuenta en cada emisión.
5. El usuario entra a las páginas de cuenta con el flujo normal de OpenID Connect. Las operaciones sensibles exigen una autenticación de 5 minutos o menos.
6. Si pide el borrado, la cuenta se desactiva al instante. Puede cancelarlo durante 30 días con el enlace del correo; después se eliminan sus datos personales.
7. El administrador opera las API con un access token obtenido con `mfa`. Cada contexto pregunta aquí si la cuenta es administradora.

**Beneficios por actor.** El visitante obtiene una cuenta para todas las aplicaciones de Yimall. El usuario controla sus datos. El administrador atiende soporte sin ver credenciales. Los demás contextos tienen una única fuente de verdad sobre las cuentas.

### UX/UI

Pantallas de `identity-web`, en español y WCAG 2.2 AA; su comportamiento está en la [SPEC de identity-web](../../identity-web/SPEC.md). «Completar alta» y «Re-aceptación» quedan en su [PROP-003](../../identity-web/proposals/PROP-003-terms-and-invitation-screens.md). No hay interfaz de administración: es una API.

| Pantalla | Contenido |
| --- | --- |
| Autorregistro | Correo, nombre, apellidos, fecha de nacimiento, alias (opcional), teléfono (opcional), contraseña con sus reglas visibles, aceptación de términos y política de datos, y el enlace «ya tengo cuenta / iniciar sesión» (FR-100). |
| Verificación del correo | Campo del código y opción de reenviar. |
| Completar alta | Datos obligatorios que falten, alias (opcional), teléfono (opcional), contraseña y aceptación de términos y política de datos. |
| Mi cuenta | Datos del perfil, con opciones de editar, cambiar correo, teléfono y contraseña, las aplicaciones con acceso (FR-133, FR-134) y borrar la cuenta. La foto espera a OQ-017. |
| Borrar la cuenta | Consecuencias, fecha de eliminación y confirmación. |
| Cancelar el borrado | Confirmación tras abrir el enlace. |
| Re-aceptación | Enlaces a la versión nueva, aceptar y rechazar. |

## 10. Requisitos funcionales

### 10.1 Autorregistro y verificación del correo

| ID | Requisito | Justificación | Verificación |
| --- | --- | --- | --- |
| FR-001 | El servicio de cuentas deberá ofrecer una página pública de autorregistro con los campos de la sección 9. | BR-001. | inspección |
| FR-083 | Cuando `authentication` cede el control porque el visitante eligió «crear cuenta» o la solicitud pendiente incluye `prompt=create`, el servicio de cuentas deberá mostrar el autorregistro conservando el identificador de esa solicitud. | BR-027. | prueba |
| FR-002 | Cuando el visitante envía datos válidos con un correo sin cuenta, el servicio de cuentas deberá crear una cuenta `pendiente`. | BR-001, BR-003. | prueba |
| FR-003 | Cuando el servicio de cuentas crea o reemplaza una cuenta pendiente por autorregistro, deberá enviar un código de verificación a su correo. | BR-004. | prueba |
| FR-004 | Cuando el visitante envía el código válido desde el navegador que hizo el alta, el servicio de cuentas deberá pasar la cuenta a `activa` con `email_verified` verdadero. | BR-003, BR-004, BR-005. | prueba |
| FR-100 | Cuando el visitante elige el enlace «ya tengo cuenta / iniciar sesión» del autorregistro, el servicio de cuentas deberá devolver el control a `authentication` con el identificador de la solicitud pendiente que conserva, sin crear ni cambiar cuentas. | BR-027; FR-104 de `authentication`. | prueba |
| FR-106 | Si el visitante elige el enlace «ya tengo cuenta / iniciar sesión» del autorregistro y no hay solicitud pendiente vigente, entonces el servicio de cuentas deberá llevarlo a «Mi cuenta», que pide iniciar sesión con el flujo normal del cliente propio, sin crear ni cambiar cuentas. | BR-027; FR-002 de `authentication`; Usuario, 2026-12-06. | prueba |
| FR-084 | Cuando el autorregistro se verifica y la solicitud pendiente sigue vigente, el servicio de cuentas deberá redirigir a `authentication` con su identificador para que el usuario inicie sesión. | BR-027. | prueba |
| FR-085 | Cuando el autorregistro se verifica y no hay solicitud pendiente vigente, el servicio de cuentas deberá mostrar una página que confirme el alta e invite a volver a la aplicación. | BR-027. | prueba |
| FR-005 | Si el código se envía desde otro navegador, entonces el servicio de cuentas deberá rechazarlo. | BR-005; pre-hijacking. | prueba |
| FR-006 | Si el código es incorrecto, caducó, ya se usó o fue invalidado, entonces el servicio de cuentas deberá rechazarlo con un mensaje único. | BR-004. | prueba |
| FR-007 | Cuando el visitante pide reenviar el código, el servicio de cuentas deberá enviar uno nuevo e invalidar el anterior. | BR-004. | prueba |
| FR-008 | Si ya se enviaron 3 códigos de verificación a un mismo correo en 15 minutos, entonces el servicio de cuentas deberá mostrar la misma pantalla sin enviar otro. | BR-004, BR-006. | prueba |
| FR-009 | Cuando el visitante se registra con el correo de una cuenta que no está pendiente, o de una cuenta pendiente que creó o invitó el administrador, el servicio de cuentas deberá mostrar la misma pantalla que en un alta nueva, sin crear ni cambiar cuentas. | BR-006. | prueba |
| FR-010 | Cuando ocurre el caso de FR-009, el servicio de cuentas deberá avisar por correo al dueño de la cuenta. | BR-006. | prueba |
| FR-011 | Cuando el visitante se registra con el correo de una cuenta pendiente creada por autorregistro, el servicio de cuentas deberá reemplazar sus datos, contraseña, alias y aceptación de términos por los nuevos e invalidar los códigos y enlaces anteriores. | BR-005; pre-hijacking. | prueba |
| FR-012 | Si una dirección IP supera 10 envíos de autorregistro en una hora, entonces el servicio de cuentas deberá responder con código 429 y la cabecera `Retry-After`. | BR-007. | prueba |
| FR-013 | Si el visitante no acepta los términos y la política de datos, entonces el servicio de cuentas deberá rechazar el alta. | BR-015. | prueba |

### 10.2 Datos del perfil

| ID | Requisito | Justificación | Verificación |
| --- | --- | --- | --- |
| FR-014 | Si falta un dato obligatorio o un dato incumple su validación (sección 12), entonces el servicio de cuentas deberá rechazar la operación indicando cada campo inválido. | BR-002. | prueba |
| FR-015 | Si la fecha de nacimiento indica menos de 18 años cumplidos, entonces el servicio de cuentas deberá rechazar la operación. | BR-008. | prueba |
| FR-016 | Si el alias ya pertenece a otra cuenta, sin distinguir mayúsculas, entonces el servicio de cuentas deberá rechazarlo. | BR-009. | prueba |
| FR-017 | Cuando el usuario envía una foto JPEG, PNG o WebP de 2 MiB (2.097.152 bytes) o menos, el servicio de cuentas deberá guardarla y servirla en una URL pública no adivinable. **(bloqueado por OQ-017)** | BR-010. | prueba |
| FR-018 | Si el contenido de la foto no es JPEG, PNG ni WebP, o supera 2 MiB (2.097.152 bytes), entonces el servicio de cuentas deberá rechazarla sin cambiar la actual. **(bloqueado por OQ-017)** | BR-010. | prueba |
| FR-019 | Cuando se reemplaza o quita una foto, el servicio de cuentas deberá dejar de servir la anterior. **(bloqueado por OQ-017)** | BR-010; privacidad. | prueba |

### 10.3 Autogestión

| ID | Requisito | Justificación | Verificación |
| --- | --- | --- | --- |
| FR-020 | Cuando un usuario sin sesión en las páginas de cuenta abre una de ellas, el servicio de cuentas deberá iniciar el flujo de código de autorización con PKCE ante `authorization`. | BR-018. | prueba |
| FR-021 | Cuando el usuario abre «Mi cuenta», el servicio de cuentas deberá mostrar solo los datos de su cuenta. | BR-018. | prueba |
| FR-022 | Cuando el usuario guarda datos válidos del perfil, el servicio de cuentas deberá actualizarlos, incluida la fecha de nacimiento. | BR-002. | prueba |
| FR-023 | Cuando el usuario inicia una operación sensible y su `auth_time` tiene más de 300 segundos, el servicio de cuentas deberá pedir a `authorization` una autenticación nueva con `max_age=300`. | BR-011. | prueba |
| FR-131 | Cuando el usuario vuelve de `authorization` con un código válido, el servicio de cuentas deberá abrir la sesión de las páginas de cuenta con el access token obtenido, sin guardar refresh token, y comprobar en cada petición que sigue activo y que se emitió para las páginas de cuenta. | BR-018, BR-035; Usuario, 2027-01-01. | prueba |
| FR-132 | Si el access token de la sesión de las páginas de cuenta venció o dejó de estar activo, entonces el servicio de cuentas deberá iniciar de nuevo el flujo de FR-020, que no pide credenciales si la sesión de `authentication` sigue abierta. | BR-035; Usuario, 2027-01-01. | prueba |
| FR-133 | Cuando el usuario abre «Mi cuenta», el servicio de cuentas deberá mostrar las aplicaciones a las que dio acceso, con la fecha y los permisos, según la API del usuario final de `consent-and-grants`. | FR-026 de `consent-and-grants`; Usuario, 2027-01-01. | prueba |
| FR-134 | Cuando el usuario retira el acceso de una aplicación desde «Mi cuenta», el servicio de cuentas deberá pedir su revocación a `consent-and-grants`. | FR-028 de `consent-and-grants`; Usuario, 2027-01-01. | prueba |
| FR-135 | Si `consent-and-grants` no responde, entonces «Mi cuenta» deberá mostrar el resto de los datos e indicar que las aplicaciones no se pueden consultar ahora. | Usuario, 2027-01-01. | prueba |
| FR-024 | Cuando el usuario pide cambiar su correo, el servicio de cuentas deberá enviar un código de verificación al correo nuevo y conservar el actual. | BR-012. | prueba |
| FR-025 | Cuando el usuario envía el código válido del correo nuevo, el servicio de cuentas deberá reemplazar el correo con `email_verified` verdadero. | BR-012. | prueba |
| FR-086 | Cuando se aplica un cambio de correo, el servicio de cuentas deberá avisar al correo anterior, sin cerrar las sesiones de la cuenta. | BR-012. | prueba |
| FR-026 | Si el correo nuevo pertenece a otra cuenta, entonces el servicio de cuentas deberá mostrar la misma pantalla que en FR-024 sin aplicar el cambio, y avisar por correo al dueño. | BR-006, BR-012. | prueba |
| FR-101 | Si, al enviar el código válido del correo nuevo, ese correo ya pertenece a otra cuenta, entonces el servicio de cuentas deberá rechazar el cambio con el mensaje «no se pudo cambiar el correo; inténtalo con otro», conservar el correo anterior y no avisar al dueño del correo nuevo. | BR-002, BR-012. | prueba |
| FR-027 | Cuando el usuario envía una contraseña nueva válida, el servicio de cuentas deberá guardarla. | BR-013. | prueba |
| FR-028 | Cuando el usuario cambia su contraseña, el servicio de cuentas deberá pedir a `authentication` que cierre todas las sesiones de la cuenta con la causa `cambio de contraseña`. | BR-013. | prueba |
| FR-029 | Si la contraseña de un alta o de un cambio incumple la BR-010 de `authentication`, entonces el servicio de cuentas deberá rechazarla indicando las reglas incumplidas. | BR-013. | prueba |

### 10.4 Borrado de la cuenta

| ID | Requisito | Justificación | Verificación |
| --- | --- | --- | --- |
| FR-030 | Cuando el usuario confirma el borrado, el servicio de cuentas deberá pasar la cuenta a `en borrado` y fijar la eliminación 30 días después. | BR-014. | prueba |
| FR-031 | Cuando el usuario pide el borrado, el servicio de cuentas deberá enviarle un correo con la fecha de eliminación y un enlace de cancelación de un solo uso válido hasta esa fecha. | BR-014. | prueba |
| FR-032 | Cuando el usuario confirma la cancelación desde un enlace válido, el servicio de cuentas deberá devolver la cuenta a `activa`. | BR-014. | prueba |
| FR-033 | Si el enlace de cancelación caducó, ya se usó o no existe, entonces el servicio de cuentas deberá mostrar la página de error sin cambiar la cuenta. | BR-014. | prueba |
| FR-034 | Cuando termina la gracia, el servicio de cuentas deberá, en un máximo de 24 horas, eliminar el perfil (nombre, apellidos, alias, fecha de nacimiento y teléfono), la foto, el correo, la contraseña, los segundos factores, los códigos de respaldo, los códigos de verificación y los enlaces pendientes y el rol `admin`, y conservar el `sub`, el estado `borrada` y la prueba de aceptación de los términos y de la política de datos. La auditoría se conserva (BR-025). | BR-014; Ley 1581 de 2012. | prueba |
| FR-087 | Cuando se eliminan los datos de una cuenta, el servicio de cuentas deberá dejar libres su correo y su alias. | BR-028. | prueba |
| FR-035 | El servicio de cuentas no deberá asignar a una cuenta nueva el `sub` de otra cuenta, aunque esté borrada. | BR-017; OpenID Connect Core, sección 2. | prueba |

### 10.5 Credenciales para `authentication`

| ID | Requisito | Justificación | Verificación |
| --- | --- | --- | --- |
| FR-036 | Cuando `authentication` envía un correo y una contraseña, el servicio de cuentas deberá responder si la contraseña es correcta y, si lo es, el `sub` y el estado de la cuenta. | BR-001 de `authentication`. | prueba |
| FR-037 | Cuando el correo no existe o su cuenta está pendiente, el servicio de cuentas deberá responder igual que con una contraseña incorrecta. | BR-003; BR-012 de `authentication`. | prueba |
| FR-038 | Cuando `authentication` busca una cuenta por correo para la recuperación, el servicio de cuentas deberá devolver su `sub` y estado, si existe. | FR-059 de `authentication`. | prueba |
| FR-096 | Cuando `authentication` consulta una cuenta por su `sub`, el servicio de cuentas deberá devolver su correo y su estado. | FR-016, FR-030 y FR-092 de `authentication`: prellenar el identificador y enviar códigos. | prueba |
| FR-039 | Cuando `authentication` pide guardar una contraseña ya validada, el servicio de cuentas deberá reemplazar la actual y confirmarlo. | FR-066 de `authentication`. | prueba |
| FR-040 | Cuando `authentication` pide los factores de una cuenta, el servicio de cuentas deberá devolver sus tipos. | FR-026 de `authentication`. | prueba |
| FR-041 | Cuando `authentication` pide guardar un factor de correo, el servicio de cuentas deberá guardarlo. | FR-043 de `authentication`. | prueba |
| FR-127 | Cuando `authentication` pide iniciar la inscripción TOTP de una cuenta activa, el servicio de cuentas deberá generar un secreto, guardarlo cifrado como pendiente, sustituyendo cualquier pendiente anterior, y devolverlo una sola vez junto con su URI `otpauth`. | FR-041 de `authentication`; BR-029. | prueba |
| FR-128 | Cuando `authentication` envía un código válido para el factor TOTP pendiente de una cuenta, el servicio de cuentas deberá activar el factor y registrar ese código como aceptado. | FR-042 de `authentication`; BR-029. | prueba |
| FR-129 | Si la cuenta ya tiene un factor TOTP activo cuando `authentication` pide iniciar la inscripción, entonces el servicio de cuentas deberá rechazar la petición sin modificar el factor. | BR-029. | prueba |
| FR-130 | Si no hay un factor TOTP pendiente o el código de confirmación no es válido, entonces el servicio de cuentas deberá rechazar la confirmación sin activar ningún factor. | FR-042 de `authentication`; BR-029. | prueba |
| FR-088 | Cuando `authentication` envía un código TOTP de una cuenta, el servicio de cuentas deberá responder si es válido según la BR-009 de `authentication`, sin entregar el secreto. | BR-029. | prueba |
| FR-089 | Si el código TOTP ya se aceptó antes para esa cuenta, incluido el que confirmó la inscripción, entonces el servicio de cuentas deberá responder que no es válido. | BR-029; BR-009 de `authentication`. | prueba |
| FR-042 | Cuando `authentication` pide guardar 10 códigos de respaldo, el servicio de cuentas deberá reemplazar los anteriores. | FR-044 de `authentication`. | prueba |
| FR-043 | Cuando `authentication` presenta un código de respaldo sin usar, el servicio de cuentas deberá marcarlo como usado y confirmarlo. | FR-037 de `authentication`. | prueba |
| FR-044 | Si el mismo código de respaldo se presenta dos veces, aunque sea a la vez, entonces el servicio de cuentas deberá aceptarlo una sola vez. | BR-009 de `authentication`. | prueba |

### 10.6 Datos y avisos para `authorization` y `authentication`

| ID | Requisito | Justificación | Verificación |
| --- | --- | --- | --- |
| FR-045 | El servicio de cuentas deberá asignar a cada cuenta, al crearla, un `sub` UUID versión 4 que no cambia. | BR-017. | prueba |
| FR-046 | Cuando `authorization` consulta una cuenta por `sub`, el servicio de cuentas deberá devolver su estado y los claims de la sección 12 que tenga. | OQ-005 de `authorization`. | prueba |
| FR-047 | El servicio de cuentas no deberá entregar el teléfono a `authorization`. | BR-016. | prueba |
| FR-048 | Si `authorization` consulta un `sub` inexistente o de una cuenta borrada, entonces el servicio de cuentas deberá responder que no existe una cuenta activa, sin claims. | BR-014 de `authorization`. | prueba |
| FR-049 | Cuando una cuenta pasa a `desactivada`, `en borrado` o `borrada`, el servicio de cuentas deberá avisar a `authentication`, a `authorization` y a `consent-and-grants`. | BR-019; FR-058 de `authentication`; FR-107 de `authorization`; FR-038 y FR-039 de `consent-and-grants` (Usuario, 2026-12-06 (SPEC de consent-and-grants v0.2.0)). | prueba |
| FR-050 | Si un contexto no confirma un aviso, entonces el servicio de cuentas deberá reintentarlo a 1 segundo y duplicar el intervalo hasta un máximo de 5 minutos, sin límite de intentos, hasta que lo confirme. | BR-019. | prueba |

### 10.7 Alta por el administrador e invitación

| ID | Requisito | Justificación | Verificación |
| --- | --- | --- | --- |
| FR-051 | Cuando el administrador crea una cuenta con los datos obligatorios válidos, el servicio de cuentas deberá crearla `pendiente` y enviar un enlace de alta. | BR-020. | prueba |
| FR-052 | Cuando el administrador invita a un correo sin cuenta, el servicio de cuentas deberá crear una cuenta `pendiente` solo con el correo y enviar un enlace de alta. | BR-020. | prueba |
| FR-053 | Cuando la persona abre un enlace de alta válido, el servicio de cuentas deberá pedir los datos obligatorios que falten, la contraseña y la aceptación de términos y política de datos, y ofrecer alias y teléfono como datos opcionales, igual que el autorregistro. | BR-015, BR-020. | prueba |
| FR-054 | Cuando la persona envía datos válidos desde el enlace de alta, el servicio de cuentas deberá pasar la cuenta a `activa` con `email_verified` verdadero e invalidar el enlace. | BR-020. | prueba |
| FR-055 | Si el enlace de alta caducó, ya se usó o fue invalidado, entonces el servicio de cuentas deberá mostrar la página de error sin cambiar la cuenta. | BR-020. | prueba |
| FR-056 | Cuando el administrador reenvía el enlace de una cuenta pendiente, el servicio de cuentas deberá enviar uno nuevo e invalidar el anterior. | BR-003, BR-020. | prueba |
| FR-057 | Si el administrador crea o invita con un correo que ya tiene cuenta, entonces el servicio de cuentas deberá responder con código 409 y el error `conflict`. | BR-002. | prueba |

### 10.8 Re-aceptación de términos

| ID | Requisito | Justificación | Verificación |
| --- | --- | --- | --- |
| FR-058 | Cuando `authentication` consulta, en cada solicitud de autorización y también con una sesión existente, si una cuenta aceptó las versiones vigentes, el servicio de cuentas deberá responder sí o no. | BR-015. | prueba |
| FR-059 | Cuando `authentication` cede el control por una versión sin aceptar, el servicio de cuentas deberá mostrar la pantalla de re-aceptación. | BR-015. | prueba |
| FR-060 | Cuando el usuario acepta, el servicio de cuentas deberá registrar las versiones y el instante, y devolver el control a `authentication`. | BR-015. | prueba |
| FR-061 | Cuando el usuario rechaza, el servicio de cuentas deberá devolver el control a `authentication` indicando el rechazo, que cancela el inicio de sesión. | BR-015; la sesión SSO existente se conserva (BR-031 de `authentication`). | prueba |

### 10.9 Administrador

| ID | Requisito | Justificación | Verificación |
| --- | --- | --- | --- |
| FR-062 | Cuando un contexto presenta un access token, el servicio de cuentas deberá responder que es de un administrador solo si el token es válido, su `acr` es `mfa` y su cuenta está activa y tiene el rol `admin` en ese momento. | BR-021. | prueba |
| FR-090 | Si el access token es válido y su cuenta es administradora activa, pero su `acr` no es `mfa`, entonces la API de administración deberá responder con código 401 y el error `insufficient_user_authentication`, también en `WWW-Authenticate` con `acr_values="mfa"`, sin ejecutar la operación. | BR-021; RFC 9470, sección 3. | prueba |
| FR-095 | Si el access token que presenta un contexto es válido y su cuenta es administradora activa, pero su `acr` no es `mfa`, entonces el servicio de cuentas deberá responder que falta `mfa`. | BR-021; permite a cada contexto responder según RFC 9470. | prueba |
| FR-063 | Si una solicitud a la API de administración no está autenticada, entonces el servicio de cuentas deberá responder con código 401 y el error `unauthenticated`, sin ejecutarla. | FR-070 de `client-registry`. | prueba |
| FR-064 | Si la solicitud la hace alguien autenticado que no es administrador, entonces el servicio de cuentas deberá responder con código 403 y el error `forbidden`, sin ejecutarla. | FR-070 de `client-registry`. | prueba |
| FR-091 | Si la solicitud de administración tiene datos mal formados o inválidos, entonces el servicio de cuentas deberá responder con código 400 y el error `invalid_request`, sin ejecutarla. | BR-030. | prueba |
| FR-092 | Si la solicitud de administración indica una cuenta inexistente o borrada, entonces el servicio de cuentas deberá responder con código 404 y el error `not_found`. | BR-030. | prueba |
| FR-093 | Si el administrador pide un cambio que el estado de la cuenta no permite, entonces el servicio de cuentas deberá responder con código 409 y el error `invalid_state_transition`, sin cambiarla. | BR-030; FR-079 de `client-registry`. | prueba |
| FR-065 | Cuando se despliega el Identity Provider sin ningún administrador, el servicio de cuentas deberá permitir al operador de despliegue definir el primero. | BR-022. | demostración |
| FR-066 | Cuando el administrador otorga o retira el rol `admin` a otra cuenta activa, el servicio de cuentas deberá aplicarlo. | BR-022. | prueba |
| FR-103 | Si el administrador otorga el rol `admin` a una cuenta que no está activa, entonces el servicio de cuentas deberá responder con código 409 y el error `invalid_state_transition`, sin cambiarla. | BR-022, BR-030. | prueba |
| FR-104 | Mientras una cuenta con el rol `admin` está `desactivada` o `en borrado`, el servicio de cuentas deberá conservar su rol sin contarla como administrador activo, de modo que lo recupere al reactivarse o al cancelarse el borrado. | BR-023. | prueba |
| FR-067 | Si una operación dejaría al Identity Provider sin administradores activos, entonces el servicio de cuentas deberá rechazarla; en la API, con código 409 y el error `conflict`. | BR-023, BR-030. | prueba |
| FR-068 | Si un administrador intenta retirarse el rol, desactivarse o borrarse a sí mismo, también desde «Mi cuenta», entonces el servicio de cuentas deberá rechazarlo; en la API, con código 409 y el error `conflict`. | BR-023, BR-030. | prueba |
| FR-069 | Cuando el administrador consulta cuentas, el servicio de cuentas deberá devolver, filtrando por valor exacto de `sub`, correo, alias, estado o rol y en páginas de 100, sus datos, estado, rol y tipos de factor, sin credenciales. | BR-024, BR-031. | prueba |
| FR-070 | Cuando el administrador edita el perfil de una cuenta con datos válidos, el servicio de cuentas deberá actualizarlo. | BR-024. | prueba |
| FR-071 | Cuando el administrador cambia el correo de una cuenta, el servicio de cuentas deberá enviar al correo nuevo un enlace de verificación de un solo uso válido 72 horas y conservar el actual. | BR-012, BR-024. | prueba |
| FR-097 | Cuando la persona confirma desde un enlace de verificación válido, el servicio de cuentas deberá reemplazar el correo con `email_verified` verdadero, sin exigir que inicie sesión. | BR-012. | prueba |
| FR-098 | Si el enlace de verificación caducó, ya se usó o no existe, o el correo nuevo ya pertenece a otra cuenta, entonces el servicio de cuentas deberá mostrar la página de error sin cambiar el correo. | BR-002, BR-012. | prueba |
| FR-099 | Si el administrador cambia el correo a uno que ya pertenece a otra cuenta, entonces el servicio de cuentas deberá responder con código 409 y el error `conflict`, sin enviar el enlace. | BR-002, BR-030. | prueba |
| FR-072 | Cuando el administrador quita los factores de una cuenta, el servicio de cuentas deberá eliminarlos junto con sus códigos de respaldo. | BR-024. | prueba |
| FR-102 | Si el administrador edita el perfil, cambia el correo o quita los factores de una cuenta `pendiente` o `en borrado`, entonces el servicio de cuentas deberá responder con código 409 y el error `invalid_state_transition`, sin cambiarla. Estas operaciones solo se admiten en cuentas `activa` o `desactivada`; una cuenta `borrada` responde según FR-092. | BR-024, BR-030; FR-093. | prueba |
| FR-075 | Cuando el administrador desactiva una cuenta activa, el servicio de cuentas deberá pasarla a `desactivada`. | BR-024. | prueba |
| FR-076 | Cuando el administrador reactiva una cuenta desactivada, el servicio de cuentas deberá pasarla a `activa`. | BR-024. | prueba |
| FR-077 | Cuando el administrador borra una cuenta activa o desactivada, el servicio de cuentas deberá pasarla a `en borrado` con 30 días de gracia y sin enlace de cancelación para el usuario. | BR-014, BR-024. | prueba |
| FR-094 | Cuando el administrador borra una cuenta pendiente, el servicio de cuentas deberá pasarla al instante a `borrada`, conservando su `sub`, eliminar los datos que lista FR-034 y dejar libres su correo y su alias. | BR-014, BR-028. | prueba |
| FR-078 | Cuando el administrador cancela un borrado en gracia, el servicio de cuentas deberá devolver la cuenta al estado que tenía antes del borrado. | BR-014. | prueba |
| FR-079 | Cuando el administrador edita, cambia el correo, quita factores, desactiva, reactiva o borra una cuenta, el servicio de cuentas deberá avisar al usuario por correo, salvo al borrar una cuenta pendiente (FR-094), cuyo correo nunca se verificó. | BR-024. | prueba |

### 10.10 Auditoría y fallos

| ID | Requisito | Justificación | Verificación |
| --- | --- | --- | --- |
| FR-073 | Cuando ocurre un alta, verificación, cambio de datos, correo, contraseña, factor, estado o rol, una aceptación o rechazo de términos, una consulta de cuentas por el administrador o un fallo de correo, el servicio de cuentas deberá registrar un evento de auditoría. | BR-025. | prueba |
| FR-074 | El evento de auditoría deberá contener tipo, `sub` afectado, quien actúa (su `sub`, o lo que indica FR-105), IP, navegador e instante, sin datos del perfil ni credenciales. | BR-025. | inspección |
| FR-105 | Si un evento de auditoría no lo inicia una persona, entonces el servicio de cuentas deberá registrar como quien actúa `sistema`, si lo origina un proceso programado, o el nombre del contexto que llama (por ejemplo `authentication`), y dejar la IP y el navegador vacíos y marcados como ausentes. | BR-025. | prueba |
| FR-080 | Cuando el administrador consulta la auditoría, el servicio de cuentas deberá devolver los eventos filtrados por `sub`, tipo y rango de fechas, por instante descendente y en páginas de 100. | BR-025, BR-031. | prueba |
| FR-081 | Si falla el envío de un correo, entonces el servicio de cuentas deberá mantener la operación sin reintentar el envío. | BR-032. | prueba |
| FR-082 | Si la API de contraseñas filtradas no responde en 2 segundos, entonces el servicio de cuentas deberá usar la lista local. | BR-010 y BR-028 de `authentication`. | prueba |

### 10.11 Integración con `audit-and-security`

| ID | Requisito | Justificación | Verificación |
| --- | --- | --- | --- |
| FR-107 | Cuando el servicio de cuentas registre un evento de auditoría de cambio de correo, contraseña, factor, estado o rol, deberá publicarlo en el `EventBus` con Transactional Outbox, en la misma transacción que la auditoría local y con un identificador del evento de origen único. El evento de cancelación del borrado deberá indicar el estado al que volvió la cuenta: `activa` o `desactivada`. | BR-033; BR-001, BR-002 y FR-001 de `audit-and-security` (Usuario, 2026-12-07 (SPEC de audit-and-security v0.2.0)); los cambios de contraseña, factor y estado (incluidas la reactivación, la cancelación del borrado y la eliminación de los datos) originan señales en FR-053, FR-056, FR-081 y FR-087 de ese contexto (Usuario, 2027-01-01); [ADR-004](../../../adr/ADR-004-use-transactional-outbox-with-in-process-relay-for-guaranteed-integration.md) (Aceptado). | prueba |
| FR-108 | El servicio de cuentas deberá incluir en todas sus respuestas HTTP las cabeceras de seguridad comunes de FR-030 a FR-035 de `audit-and-security`. | BR-034; BR-010 de `audit-and-security` (Usuario, 2026-12-07 (SPEC de audit-and-security v0.2.0)). | prueba |

### 10.12 API de la cuenta propia para `identity-web`

| ID | Requisito | Justificación | Verificación |
| --- | --- | --- | --- |
| FR-136 | Cuando `identity-web` presente la cookie de la sesión de «Mi cuenta», el servicio de cuentas deberá ofrecer en JSON las operaciones de FR-021, FR-022, FR-024 a FR-031, FR-086, FR-101 y FR-133 a FR-135, solo sobre esa cuenta. | BR-018, BR-036; derivado de ADR-006, aprobado por el usuario el 2027-01-01. | prueba |
| FR-137 | Si una petición que cambia la cuenta propia no trae el `Origin` del emisor o un token CSRF válido de esa sesión, entonces el servicio de cuentas deberá rechazarla sin cambiar nada. | NFR-011; derivado de ADR-006, aprobado por el usuario el 2027-01-01. | prueba |
| FR-138 | Cuando el navegador abra el inicio de «Mi cuenta» con una pantalla de destino, el servicio de cuentas deberá iniciar el flujo de FR-020 y, al terminar, volver a esa pantalla solo si pertenece a la lista cerrada de pantallas de cuenta. | BR-018; evita redirecciones abiertas; derivado de ADR-006, aprobado por el usuario el 2027-01-01. | prueba |
| FR-139 | Si la sesión de «Mi cuenta» falta, venció o dejó de estar activa, entonces la API de la cuenta propia deberá responder con código 401 y el error `unauthenticated`. | BR-035; `identity-web` inicia de nuevo el flujo (FR-132); derivado de ADR-006, aprobado por el usuario el 2027-01-01. | prueba |
| FR-140 | Si una operación sensible llega con un `auth_time` de más de 300 segundos o sin el segundo factor que el usuario tiene, entonces la API de la cuenta propia deberá responder con código 401 y el error `insufficient_user_authentication`, sin ejecutarla. | BR-011; RFC 9470; derivado de ADR-006, aprobado por el usuario el 2027-01-01. | prueba |
| FR-141 | Cuando `identity-web` envíe el código del enlace de cancelación con la confirmación del usuario, el servicio de cuentas deberá aplicar FR-032 y FR-033 sin exigir sesión. | BR-014; derivado de ADR-006, aprobado por el usuario el 2027-01-01. | prueba |
| FR-142 | El servicio de cuentas deberá entregar sin sesión las versiones vigentes de los términos y de la política de datos, con sus URL. | BR-015; el registro las enlaza; derivado de ADR-006, aprobado por el usuario el 2027-01-01. | prueba |
| FR-143 | Cuando el responsable apruebe el retiro de las pantallas HTML (FR-065 de `identity-web`), el servicio de cuentas deberá dejar de servirlas y conservar sus API y el retorno del flujo. | derivado de ADR-006, aprobado por el usuario el 2027-01-01. | inspección |
| FR-144 | Cuando el navegador abra la raíz del emisor (`/`), el servicio de cuentas deberá llevarlo a «Mi cuenta» (`/account`), que muestra la cuenta si hay sesión y, si no, inicia el flujo de FR-020. | FR-139; FR-044 de `identity-web`; Usuario, 2027-01-02. | prueba |

## 11. Reglas de negocio y flujos

### Reglas de negocio

| ID | Regla | Aplica a | Fuente |
| --- | --- | --- | --- |
| BR-001 | Una cuenta nace por autorregistro, por alta del administrador o por invitación. | FR-001, FR-002, FR-051, FR-052 | Usuario, 2026-12-02 |
| BR-002 | Correo, nombre, apellidos y fecha de nacimiento son obligatorios en una cuenta activa. El correo es único. Alias, foto y teléfono son opcionales. | FR-014, FR-022, FR-057 | Usuario, 2026-12-02 |
| BR-003 | Una cuenta no puede iniciar sesión hasta verificar su correo. Las cuentas pendientes se conservan sin límite, con su correo y alias ocupados. Iniciar sesión en ellas responde «credenciales incorrectas». | FR-002, FR-004, FR-037, FR-056 | Usuario, 2026-12-02 |
| BR-004 | Código de verificación: 6 dígitos, 10 minutos, un solo uso, invalidado tras 5 fallos o al generar otro, y máximo 3 envíos cada 15 minutos por correo de destino, con un contador propio de este contexto. | FR-003 a FR-008, FR-024, FR-025 | Usuario, 2026-12-02; BR-008 de `authentication` |
| BR-005 | Un alta nueva con el correo de una cuenta pendiente creada por autorregistro la reemplaza. Si la cuenta pendiente la creó o invitó el administrador, se trata como una cuenta existente (BR-006). El código solo vale en el navegador que hizo el alta. | FR-004, FR-005, FR-009, FR-011 | Usuario, 2026-12-02 y 2026-12-06 |
| BR-006 | Las pantallas públicas no revelan si un correo tiene cuenta. El dueño recibe un aviso. | FR-009, FR-010, FR-026 | Usuario, 2026-12-02 |
| BR-007 | Máximo 10 autorregistros por hora y por IP. Sin CAPTCHA en el MVP. | FR-012 | Usuario, 2026-12-02 |
| BR-008 | El titular debe tener 18 años cumplidos. | FR-015 | Usuario, 2026-12-02 |
| BR-009 | El alias es único sin distinguir mayúsculas, de 3 a 30 letras, números, puntos o guiones bajos, y no sirve para iniciar sesión. | FR-016 | Usuario, 2026-12-02 |
| BR-010 | La foto es JPEG, PNG o WebP de hasta 2 MiB (2.097.152 bytes), servida por el Identity Provider en una URL pública no adivinable. | FR-017 a FR-019 | Usuario, 2026-12-02 |
| BR-011 | Una operación sensible exige una autenticación de 5 minutos o menos, con el segundo factor si el usuario lo tiene. | FR-023 | Usuario, 2026-12-02 |
| BR-012 | Un correo nuevo solo se aplica tras verificarlo, también si lo cambia el administrador; en ese caso se verifica con un enlace de un solo uso válido 72 horas. Se avisa al correo anterior y las sesiones se conservan. | FR-024 a FR-026, FR-071, FR-086, FR-097, FR-098, FR-101 | Usuario, 2026-12-02, 2026-12-03 (OQ-016) y 2026-12-06 |
| BR-013 | Toda contraseña cumple la BR-010 de `authentication`. Cambiarla cierra todas las sesiones de la cuenta, incluida la actual. | FR-027 a FR-029 | Usuario, 2026-12-02 |
| BR-014 | El borrado desactiva la cuenta al instante y tiene 30 días de gracia. Si lo pidió el usuario, lo cancelan él, con el enlace, o un administrador. Si lo hizo un administrador, solo lo cancela un administrador. Una cuenta pendiente borrada por el administrador pasa al instante a `borrada`, sin gracia ni aviso por correo. Al cancelar, la cuenta vuelve a su estado anterior. | FR-030 a FR-034, FR-077 a FR-079, FR-094 | Usuario, 2026-12-02 y 2026-12-06 |
| BR-015 | Se exige aceptar los términos y la política de datos en el alta, y cada versión nueva en la siguiente solicitud de autorización, también con una sesión existente (SSO). Rechazar cancela el inicio de sesión, pero la sesión SSO existente se conserva (BR-031 de `authentication`); con `prompt=none` se devuelve `interaction_required`. Se guardan versión e instante. Las versiones vigentes son configuración del despliegue (sección 8). | FR-013, FR-053, FR-058 a FR-061 | Usuario, 2026-12-02 y 2026-12-06 |
| BR-016 | El teléfono es solo un dato de contacto en E.164: no se verifica, puede repetirse, no sirve para iniciar sesión y no se entrega a los clientes. | FR-014, FR-047 | Usuario, 2026-12-02 |
| BR-017 | El `sub` es un UUID versión 4 opaco e inmutable que nunca se reutiliza. | FR-035, FR-045 | Usuario, 2026-12-02 |
| BR-018 | Las páginas de cuenta son un cliente OpenID Connect propio. | FR-020, FR-021 | Usuario, 2026-12-02 |
| BR-019 | Las bajas se avisan a `authentication`, a `authorization` y a `consent-and-grants` con reintentos hasta que confirman. Además, `authorization` consulta el estado en cada emisión. | FR-046, FR-049, FR-050 | Usuario, 2026-12-02; Usuario, 2026-12-06 (SPEC de consent-and-grants v0.2.0) |
| BR-020 | El enlace de alta es de un solo uso, vale 72 horas y verifica el correo. | FR-051 a FR-056 | Usuario, 2026-12-02 |
| BR-021 | Un administrador es una cuenta con el rol `admin`. Las API de administración exigen un access token obtenido con `acr` `mfa`; si falta `mfa`, responden según RFC 9470. | FR-062 a FR-064, FR-090, FR-095 | Usuario, 2026-12-02 |
| BR-022 | El primer administrador se define al desplegar. A los demás los nombran y retiran los administradores por la API. Solo se nombra administradora a una cuenta activa. | FR-065, FR-066, FR-103 | Usuario, 2026-12-02 |
| BR-023 | Siempre queda al menos un administrador activo; solo cuentan los administradores con la cuenta activa. Ninguno puede retirarse el rol, desactivarse ni borrarse a sí mismo. Una cuenta administradora desactivada o en borrado conserva el rol, que recupera al reactivarse o al cancelar el borrado, y lo pierde al eliminarse sus datos. | FR-034, FR-067, FR-068, FR-104 | Usuario, 2026-12-02 y 2026-12-06 |
| BR-024 | El administrador consulta, edita, desactiva, reactiva y borra cuentas, y quita factores. Editar, cambiar el correo y quitar factores solo se admiten en cuentas activas o desactivadas. El usuario recibe un aviso por correo de cada cambio, salvo al borrar una cuenta pendiente. | FR-069 a FR-072, FR-075 a FR-079, FR-102 | Usuario, 2026-12-02 |
| BR-025 | La auditoría se conserva indefinidamente con `sub`, IP y navegador, sin datos del perfil, también tras borrar la cuenta. Si el evento no lo inicia una persona, quien actúa es `sistema` o el contexto que llama, sin IP ni navegador. | FR-073, FR-074, FR-080, FR-105 | Usuario, 2026-12-02 |
| BR-026 | Las contraseñas se guardan con Argon2id (mínimo 19 MiB, 2 iteraciones, paralelismo 1), los códigos de respaldo solo como hash y el secreto TOTP cifrado con una clave fuera de la base de datos. | NFR-004 a NFR-006 | Usuario, 2026-12-02 |
| BR-027 | Se llega al autorregistro por el enlace «crear cuenta» del inicio de sesión o con `prompt=create`. Tras verificar el correo, el usuario inicia sesión; el alta no crea una sesión. El enlace «ya tengo cuenta / iniciar sesión» vuelve al inicio de sesión de la misma solicitud pendiente o, si no la hay, lleva a «Mi cuenta». | FR-083 a FR-085, FR-100, FR-106 | Usuario, 2026-12-02 (OQ-001) |
| BR-028 | El correo y el alias siguen ocupados durante la gracia y quedan libres al eliminar los datos. La aceptación de términos se conserva con `sub`, versión e instante. Las copias de seguridad caducan a los 90 días. | FR-034, FR-087, NFR-015 | Usuario, 2026-12-02 (OQ-006, OQ-008) |
| BR-029 | El servicio de cuentas comprueba el código TOTP y evita su reutilización. Genera el secreto y lo entrega una sola vez al iniciar la inscripción; después no sale de este contexto. | FR-088, FR-089, FR-127 a FR-130 | Usuario, 2026-12-02 (OQ-004) |
| BR-030 | La API de administración rechaza con el formato de la BR-019 de `authorization` y estos códigos: 400 `invalid_request`, 401 `unauthenticated` o, si un administrador se autenticó sin `mfa`, 401 `insufficient_user_authentication` (RFC 9470), 403 `forbidden`, 404 `not_found`, 409 `conflict` o `invalid_state_transition`. | FR-057, FR-063, FR-064, FR-067, FR-068, FR-090 a FR-093, FR-099, FR-102, FR-103 | Alineado con BR-019 de `authorization` y BR-022 de `client-registry` (OQ-005) |
| BR-031 | Las consultas del administrador filtran por valor exacto y paginan de 100 en 100. La auditoría se ordena por instante descendente. | FR-069, FR-080 | Usuario, 2026-12-02 (OQ-012) |
| BR-032 | Si falla un correo, la operación sigue sin reintento y se audita. Los códigos y los enlaces de alta se pueden reenviar. Si falla el correo del borrado, solo un administrador puede cancelarlo. | FR-073, FR-081 | Usuario, 2026-12-02 (OQ-013) |
| BR-033 | Los eventos de auditoría de cambio de correo, contraseña, factor, estado y rol se publican además en el `EventBus` con Transactional Outbox ([ADR-004](../../../adr/ADR-004-use-transactional-outbox-with-in-process-relay-for-guaranteed-integration.md), Aceptado): se guardan en el esquema propio en la misma transacción que la auditoría local, con un identificador del evento de origen único, y se entregan al menos una vez. La auditoría local sigue siendo la fuente de verdad. Los avisos de baja de BR-019 no cambian. | FR-107 | Usuario, 2026-12-07 (SPEC de audit-and-security v0.2.0); BR-001 y BR-002 de `audit-and-security` |
| BR-034 | Todas las respuestas HTTP del servicio de cuentas, incluidas las pantallas, incluyen las cabeceras de seguridad comunes de BR-010 de `audit-and-security`; una pantalla puede endurecer su `Content-Security-Policy`, nunca relajarla. | FR-108 | Usuario, 2026-12-07 (SPEC de audit-and-security v0.2.0); BR-010 de `audit-and-security` |
| BR-035 | La sesión de las páginas de cuenta vale lo que su access token (15 minutos, BR-004 de `authorization`) y se renueva con la sesión de `authentication`, sin sesión propia: si esa sesión se cierra, la cuenta deja de estar activa o cambia la contraseña, las páginas de cuenta dejan de aceptarla. | FR-131, FR-132 | Usuario, 2027-01-01 |
| BR-036 | Las pantallas de cuenta las sirve `identity-web` en el mismo origen y requieren JavaScript. El servicio de cuentas sigue siendo el cliente OpenID Connect: hace el intercambio y guarda el access token en una cookie `HttpOnly`. JavaScript nunca recibe un token. | FR-136 a FR-143 | Usuario, 2027-01-01 (ADR-006) |

### Flujos

Estados de la cuenta:

```mermaid
stateDiagram-v2
    [*] --> pendiente: autorregistro, alta o invitación
    pendiente --> pendiente: alta repetida o reenvío
    pendiente --> activa: correo verificado
    activa --> desactivada: administrador desactiva
    desactivada --> activa: administrador reactiva
    activa --> en_borrado: usuario o administrador borra
    desactivada --> en_borrado: administrador borra
    en_borrado --> activa: cancelación, si estaba activa
    en_borrado --> desactivada: cancelación, si estaba desactivada
    en_borrado --> borrada: 30 días
    pendiente --> borrada: administrador borra
    borrada --> [*]
```

`en_borrado` es el estado «en borrado».

Autorregistro:

```mermaid
flowchart TD
    A[Envía el formulario] --> L{¿Más de 10 por hora e IP?}
    L -->|Sí| R[429 con Retry-After]
    L -->|No| B{¿Datos válidos y términos aceptados?}
    B -->|No| A
    B -->|Sí| C{¿El correo tiene cuenta?}
    C -->|No| D[Crear pendiente]
    C -->|Pendiente por autorregistro| E[Reemplazar pendiente]
    C -->|Otro estado o pendiente del administrador| F[Avisar al dueño]
    D --> G[Enviar código]
    E --> G
    G --> H[Pantalla del código]
    F --> H
    H --> I{¿Código válido y mismo navegador?}
    I -->|No| H
    I -->|Sí| J[Cuenta activa]
    J --> K{¿Solicitud pendiente vigente?}
    K -->|Sí| M[Inicio de sesión en authentication]
    K -->|No| N[Página de confirmación]
```

Cambio de contraseña:

```mermaid
sequenceDiagram
    participant U as Usuario
    participant IA as identity-and-accounts
    participant AZ as authorization
    participant AN as authentication
    U->>IA: Cambiar contraseña
    IA->>AZ: Flujo de código con max_age=300
    AZ->>AN: Autenticar si auth_time supera 300 s
    AN-->>AZ: sub, auth_time, acr
    AZ-->>IA: ID token
    U->>IA: Contraseña nueva
    IA->>IA: Validar y guardar
    IA->>AN: Cerrar sesiones (cambio de contraseña)
    AN->>AZ: Avisar cada sid cerrado
```

### Matriz CRUD

| Entidad | Visitante | Usuario final | Administrador | `authentication` | `authorization` |
| --- | --- | --- | --- | --- | --- |
| Cuenta y perfil | C | RUD (propia) | CRUD | R (estado) | R (claims y estado) |
| Contraseña | C (alta) | U (propia) | — | U; verifica sin leer | — |
| Factores y códigos de respaldo | — | — | R (tipos), D | CRU | — |
| Rol `admin` | — | — | CRD (otras cuentas) | — | R (comprobación) |
| Aceptación de términos | C (alta) | C | — | R (vigente o no) | — |
| Evento de auditoría | — | — | R | — | — |

`client-registry` y `key-management` solo leen la comprobación de administrador.

## 12. Datos

| Entidad | Campo | Tipo | Obligatorio | Validación | Notas |
| --- | --- | --- | --- | --- | --- |
| Cuenta | `sub` | UUID v4 | sí | Inmutable y único | Claim `sub` |
| Cuenta | correo | texto | sí | Formato de correo, hasta 254 caracteres, único sin distinguir mayúsculas | Claims `email` y `email_verified` |
| Cuenta | estado | enumerado | sí | `pendiente`, `activa`, `desactivada`, `en borrado`, `borrada` | — |
| Cuenta | origen del alta | enumerado | sí | `autorregistro`, `alta del administrador`, `invitación` | FR-009, FR-011 |
| Cuenta | rol `admin` | booleano | sí | BR-022, BR-023 | No es un claim; se conserva si la cuenta está desactivada o en borrado (FR-104) |
| Cuenta | fecha de eliminación, origen y estado previo del borrado | fecha y hora UTC, enumerados | si está `en borrado` | 30 días; usuario o administrador | BR-014 |
| Perfil | nombre, apellidos | texto | sí, si está activa | De 1 a 100 caracteres Unicode cada uno | Claims `given_name`, `family_name`, `name` |
| Perfil | fecha de nacimiento | fecha | sí, si está activa | ≥ 18 años | Claim `birthdate` |
| Perfil | alias | texto | no | BR-009 | Claim `preferred_username` |
| Perfil | foto | imagen | no | BR-010 | Claim `picture` (URL) |
| Perfil | teléfono | texto | no | E.164 | No es un claim en el MVP |
| Perfil | última modificación | fecha y hora UTC | sí | — | Claim `updated_at` |
| Credencial | hash de la contraseña | texto | sí, si está activa | BR-026 | — |
| Factor | tipo, secreto TOTP cifrado, último paso TOTP aceptado | enumerado, binario, entero | no | `totp`, `correo` | BR-026, BR-029 |
| Código de respaldo | hash, usado | texto, booleano | no | 10 por cuenta | BR-026 |
| Código de verificación | hash, propósito, navegador, expira, intentos | — | sí | BR-004 | Propósito: alta o cambio de correo |
| Enlace | hash, propósito, expira, usado | — | sí | 72 horas (alta o verificación del correo) o 30 días (cancelación) | — |
| Aceptación | documento, versión, instante | — | sí | — | BR-015 |
| Evento de auditoría | FR-074 | — | sí | Sin perfil ni credenciales | Inmutable |

- **Claims por scope:** `email` entrega `email` y `email_verified`; `profile` entrega el resto de los claims de la tabla salvo `sub` (OpenID Connect Core, sección 5.4).
- **Retención y privacidad:** los datos del perfil se conservan mientras exista la cuenta y se eliminan al terminar la gracia (FR-034). La auditoría se conserva indefinidamente (BR-025). Las aceptaciones de términos se conservan y las copias de seguridad caducan a los 90 días (BR-028).

## 13. Casos límite y manejo de errores

| Categoría | Caso | Comportamiento esperado | Requisito |
| --- | --- | --- | --- |
| Nulo / vacío | Falta un dato obligatorio | Rechazo indicando el campo | FR-014 |
| Nulo / vacío | La cuenta no tiene alias ni foto | Esos claims se omiten | FR-046 |
| Duplicados | Correo con cuenta no pendiente | Misma pantalla y aviso al dueño | FR-009, FR-010 |
| Duplicados | Correo con cuenta pendiente creada por autorregistro | Se reemplaza y se envía un código nuevo | FR-011, FR-003 |
| Duplicados | Correo con cuenta pendiente creada o invitada por el administrador | Misma pantalla y aviso al dueño, sin reemplazarla | FR-009, FR-010 |
| Duplicados | Alias que solo difiere en mayúsculas | Rechazo | FR-016 |
| Concurrencia | Dos altas simultáneas con el mismo correo | Queda una sola cuenta pendiente | FR-011 |
| Concurrencia | Los dos únicos administradores activos se retiran el rol mutuamente a la vez | Solo se aplica una operación; la otra recibe 409 `conflict` | FR-067 |
| Concurrencia | El mismo código de respaldo dos veces a la vez | Se acepta una vez | FR-044 |
| Concurrencia | El correo nuevo se ocupa antes de confirmarlo | No se aplica; con el código, mensaje «no se pudo cambiar el correo; inténtalo con otro» sin aviso al nuevo dueño; con el enlace del administrador, página de error | FR-101, FR-098 |
| Permisos | Usuario sin rol llama a la API | 403 `forbidden` | FR-064 |
| Permisos | Se retira el rol con un token vigente | Deja de ser administrador en la siguiente comprobación | FR-062 |
| Permisos | Administrador con token sin `mfa` | 401 `insufficient_user_authentication` | FR-090 |
| Permisos | Administrador intenta borrarse | Rechazo | FR-068 |
| Permisos | El administrador edita una cuenta pendiente o en borrado | 409 `invalid_state_transition` | FR-102 |
| Permisos | El administrador otorga el rol `admin` a una cuenta no activa | 409 `invalid_state_transition` | FR-103 |
| Permisos | Se desactiva la cuenta de un administrador | Conserva el rol, pero no puede iniciar sesión ni cuenta como administrador activo | FR-104 |
| Límites | Cumple 18 años hoy | Se acepta | FR-015 |
| Límites | Foto de 2.097.152 bytes | Se acepta | FR-017 |
| Límites | Foto de 2.097.153 bytes o con extensión falsa | Rechazo | FR-018 |
| Límites | La solicitud pendiente caduca (10 minutos, BR-026 de `authorization`) durante el autorregistro | Al verificar, página de confirmación del alta; la persona vuelve a entrar desde la aplicación | FR-085 |
| Límites | Envío 11 en una hora desde una IP | 429 con `Retry-After` | FR-012 |
| Límites | Cancelación tras terminar la gracia | Página de error | FR-033 |
| Fallo externo | `authentication`, `authorization` o `consent-and-grants` no confirman un aviso | Reintento; `authorization` consulta el estado en cada emisión | FR-046, FR-050 |
| Fallo externo | Falla el correo | La operación sigue y se audita | FR-073, FR-081 |
| Fallo externo | No responde la API de contraseñas filtradas | Lista local | FR-082 |
| Fallo externo | El proceso termina después de confirmar la transacción y antes de entregar el evento a `audit-and-security` | El evento queda en el outbox del esquema propio y se entrega después, al menos una vez | FR-107 |

## 14. Requisitos no funcionales

| ID | Categoría | Requisito | Medida / umbral | Verificación |
| --- | --- | --- | --- | --- |
| NFR-001 | rendimiento | El servicio de cuentas deberá verificar contraseñas a tiempo. | p95 ≤ 300 ms a 50 solicitudes/s | prueba |
| NFR-002 | rendimiento | El servicio de cuentas deberá responder a las consultas internas a tiempo. | p95 ≤ 100 ms a 200 solicitudes/s | prueba |
| NFR-003 | disponibilidad | El servicio de cuentas deberá estar disponible. | 99,9 % mensual | análisis |
| NFR-004 | seguridad | Las contraseñas deberán guardarse con Argon2id. | Mínimo 19 MiB, 2 iteraciones, paralelismo 1; 100 % de las contraseñas | inspección |
| NFR-005 | seguridad | Los códigos de respaldo deberán guardarse solo como hash. | 0 códigos en claro | inspección |
| NFR-006 | seguridad | El secreto TOTP deberá guardarse cifrado con una clave fuera de la base de datos. | 0 secretos en claro | inspección |
| NFR-007 | seguridad | El servicio de cuentas deberá tardar lo mismo con un correo inexistente que con una contraseña incorrecta. | Diferencia de p95 ≤ 50 ms en 1.000 intentos de cada uno (BR-028 de `authentication`) | prueba |
| NFR-008 | privacidad | Las contraseñas, códigos, secretos y enlaces no deberán aparecer en logs ni en la auditoría. | 0 apariciones en las pruebas | inspección |
| NFR-009 | accesibilidad | removido (trasladado a NFR-001 de `identity-web`, v0.13.0) | — | — |
| NFR-010 | internacionalización | Los correos y los textos que entregue la API deberán estar en español. | 100 % de los textos | inspección |
| NFR-011 | seguridad | Las peticiones del navegador que cambien la cuenta propia deberán tener protección CSRF. | 100 % de las peticiones | prueba |
| NFR-012 | accesibilidad | removido (las pantallas requieren JavaScript: BR-036, v0.13.0) | — | — |
| NFR-013 | observabilidad | Los eventos de auditoría deberán ser inmutables y conservarse indefinidamente. | 0 eventos borrados o modificados | inspección |
| NFR-014 | seguridad | El servicio de cuentas deberá atender solo por TLS. | 0 respuestas sin TLS | prueba |
| NFR-015 | privacidad | Las copias de seguridad con datos personales deberán caducar. | 90 días como máximo desde su creación | inspección |

## 15. Interfaces y recursos externos

| Interfaz / recurso | Propósito | Enlace / contrato |
| --- | --- | --- |
| `authentication` | Credenciales, factores, términos, avisos de baja, cierre por cambio de contraseña y paso desde y hacia el autorregistro. | FR-028, FR-036 a FR-044, FR-096, FR-049, FR-058 a FR-061, FR-083, FR-084, FR-088, FR-089, FR-100, FR-127 a FR-130 |
| `authorization` | Claims, estado, avisos de baja y flujo de las páginas de cuenta. | FR-020, FR-045 a FR-050 |
| `consent-and-grants` | Avisos de baja. | FR-049, FR-050; [SPEC de consent-and-grants](../consent-and-grants/SPEC.md) v0.2.0, FR-038 y FR-039 |
| `audit-and-security` | Eventos de seguridad por el `EventBus` con Transactional Outbox y cabeceras de seguridad comunes. | FR-107, FR-108; [ADR-004](../../../adr/ADR-004-use-transactional-outbox-with-in-process-relay-for-guaranteed-integration.md) (Aceptado); BR-001 y FR-030 a FR-035 de [audit-and-security](../audit-and-security/SPEC.md) |
| Comprobación de administrador | Para todas las API de administración. | FR-062, FR-095 |
| API de administración de cuentas | Operaciones de las secciones 10.7, 10.9 y 10.10. | Rutas por definir en el diseño |
| Servidor SMTP | Códigos, enlaces y avisos. | Configuración del despliegue |
| API Have I Been Pwned (k-anonymity) | Contraseñas filtradas. | <https://haveibeenpwned.com/API/v3#PwnedPasswords> |
| OpenID Connect Core, sección 5.1 | Claims estándar. | <https://openid.net/specs/openid-connect-core-1_0.html#StandardClaims> |
| OWASP Password Storage Cheat Sheet | Parámetros de Argon2id. | <https://cheatsheetseries.owasp.org/cheatsheets/Password_Storage_Cheat_Sheet.html> |
| Initiating User Registration via OpenID Connect 1.0 | `prompt=create`. | <https://openid.net/specs/openid-connect-prompt-create-1_0.html> |
| Ley 1581 de 2012 | Protección de datos personales en Colombia. | <https://www.funcionpublica.gov.co/eva/gestornormativo/norma.php?i=49981> |
| `identity-web` (navegador) | Autorregistro y cuenta propia | FR-136 a FR-143; [SPEC de identity-web](../../identity-web/SPEC.md) |

## 16. Consideraciones de entrega

- **Migración:** no hay datos previos; es un contexto nuevo.
- **Despliegue:** requiere los cambios de la sección 8 en `authentication` y `authorization`, registrar el cliente propio, definir el primer administrador, configurar la primera versión de los términos y de la política de datos y sus URL (sección 8), y configurar SMTP y la clave de cifrado de los secretos TOTP.
- **Dependencia de arquitectura:** FR-107 depende de [ADR-004](../../../adr/ADR-004-use-transactional-outbox-with-in-process-relay-for-guaranteed-integration.md) (Aceptado).
- **Reversión:** las cuentas se conservan. Los borrados ya ejecutados no se pueden deshacer. Perder la clave de cifrado inutiliza los factores TOTP.

## 17. Preguntas abiertas

| ID | Pregunta | Responsable | Bloquea | Estado |
| --- | --- | --- | --- | --- |
| OQ-001 | ¿Cómo se llega al autorregistro (enlace en el inicio de sesión, `prompt=create`) y qué pasa al verificar el correo? | Usuario / `authentication` | FR-001, FR-004 | respondida (2026-12-02): enlace «crear cuenta» y `prompt=create`; después inicia sesión. BR-027. |
| OQ-002 | Al cambiar el correo, ¿se avisa al correo anterior y se cierran las sesiones? | Usuario | FR-025 | respondida (2026-12-02): se avisa al correo anterior y se conservan las sesiones. BR-012, FR-086. |
| OQ-003 | ¿El límite de 3 códigos en 15 minutos se comparte con los códigos de `authentication`? | Usuario / `authentication` | FR-008 | respondida (2026-12-02): contador propio por correo de destino. BR-004, FR-008. |
| OQ-004 | ¿Quién comprueba el código TOTP y evita su reutilización: este contexto o `authentication`? | Usuario / `authentication` | FR-041 | respondida (2026-12-02): este contexto. BR-029, FR-088, FR-089. |
| OQ-005 | ¿Qué formato tienen los errores de la API y qué se responde a un administrador cuyo token no tiene `mfa`? | Usuario | FR-057, FR-062 | respondida (2026-12-02): formato de BR-019 de `authorization`; sin `mfa`, 401 según RFC 9470. BR-030, FR-090. |
| OQ-006 | Al borrar una cuenta, ¿cuándo quedan libres su correo y su alias? | Usuario | FR-016, FR-034 | respondida (2026-12-02): ambos al terminar la gracia. BR-028, FR-087. |
| OQ-007 | ¿Puede el usuario cambiar su fecha de nacimiento tras el alta? | Usuario | FR-022 | respondida (2026-12-02): sí, con 18 años o más. FR-022. |
| OQ-008 | Tras la eliminación, ¿se conserva la prueba de aceptación de términos y cuánto duran los datos en copias de seguridad? | Usuario | FR-034 | respondida (2026-12-02): se conserva la aceptación; las copias caducan a los 90 días. BR-028, NFR-015. |
| OQ-009 | ¿Qué se muestra si alguien inicia sesión con la contraseña correcta de una cuenta pendiente? | Usuario / `authentication` | FR-036 | respondida (2026-12-02): «credenciales incorrectas». BR-003, FR-037. |
| OQ-010 | ¿Cada cuánto se reintenta un aviso de baja? | Usuario | FR-050 | respondida (2026-12-02): intervalo creciente desde 1 segundo hasta 5 minutos, sin límite. FR-050. |
| OQ-011 | ¿La re-aceptación se exige también con una sesión existente (SSO)? | Usuario / `authentication` | FR-058 | respondida (2026-12-02): sí. BR-015, FR-058. |
| OQ-012 | ¿Qué filtros y paginación tienen las consultas de cuentas y de auditoría? | Usuario | FR-069, FR-080 | respondida (2026-12-02): filtros exactos y páginas de 100. BR-031. |
| OQ-013 | ¿Qué se hace si falla el envío de un correo? | Usuario | FR-081 | respondida (2026-12-02): continuar sin reintento y auditar. BR-032, FR-081. |
| OQ-014 | ¿Puede el administrador borrar cuentas pendientes o desactivadas, y a qué estado vuelven si se cancela? | Usuario | FR-077, FR-078 | respondida (2026-12-02): sí: pendiente, al instante; desactivada, con gracia y vuelta a desactivada. BR-014, FR-078, FR-094. |
| OQ-015 | ¿Qué longitud tienen nombre y apellidos, y el correo distingue mayúsculas? | Usuario | FR-014 | respondida (2026-12-02): 1 a 100 caracteres; correo sin distinguir mayúsculas. Sección 12. |
| OQ-016 | Cuando el administrador cambia el correo de una cuenta, ¿cómo verifica la persona el correo nuevo (código o enlace, en qué pantalla y con qué vigencia)? | Usuario | FR-071, US-020 | respondida (2026-12-03): enlace de un solo uso válido 72 horas, sin iniciar sesión. BR-012, FR-071, FR-097 a FR-099 |
| OQ-017 | ¿En qué almacenamiento de objetos se guardan las fotos de perfil y cómo se garantiza su eliminación? | Usuario | FR-017 a FR-019, US-005 | abierta: se usará un almacenamiento de objetos sin proveedor definido; el MVP inicial no guarda fotos (Usuario, 2027-01-01). [IDP-ADR-001](../../../adr/identity-provider/IDP-ADR-001-store-profile-pictures-in-an-object-store.md), en Propuesto. |

## 18. Trazabilidad

### Requisitos → historias de usuario

| Requisito | Historias de usuario | Estado |
| --- | --- | --- |
| FR-001 | [US-001](user-stories/US-001-self-registration.md) | cubierto |
| FR-002 | [US-001](user-stories/US-001-self-registration.md) | cubierto |
| FR-003 | [US-001](user-stories/US-001-self-registration.md) | cubierto |
| FR-004 | [US-002](user-stories/US-002-email-verification.md) | cubierto |
| FR-005 | [US-002](user-stories/US-002-email-verification.md) | cubierto |
| FR-006 | [US-002](user-stories/US-002-email-verification.md) | cubierto |
| FR-007 | [US-002](user-stories/US-002-email-verification.md) | cubierto |
| FR-008 | [US-002](user-stories/US-002-email-verification.md), [US-007](user-stories/US-007-change-email.md) | cubierto |
| FR-009 | [US-003](user-stories/US-003-repeated-registration-and-rate-limit.md) | cubierto |
| FR-010 | [US-003](user-stories/US-003-repeated-registration-and-rate-limit.md) | cubierto |
| FR-011 | [US-003](user-stories/US-003-repeated-registration-and-rate-limit.md) | cubierto |
| FR-012 | [US-003](user-stories/US-003-repeated-registration-and-rate-limit.md) | cubierto |
| FR-013 | [US-001](user-stories/US-001-self-registration.md) | cubierto |
| FR-014 | [US-004](user-stories/US-004-profile-and-password-validation.md) | cubierto |
| FR-015 | [US-004](user-stories/US-004-profile-and-password-validation.md) | cubierto |
| FR-016 | [US-004](user-stories/US-004-profile-and-password-validation.md) | cubierto |
| FR-017 | [US-005](user-stories/US-005-profile-picture.md) | cubierto |
| FR-018 | [US-005](user-stories/US-005-profile-picture.md) | cubierto |
| FR-019 | [US-005](user-stories/US-005-profile-picture.md) | cubierto |
| FR-020 | [US-006](user-stories/US-006-view-and-edit-profile.md) | cubierto |
| FR-021 | [US-006](user-stories/US-006-view-and-edit-profile.md) | cubierto |
| FR-022 | [US-006](user-stories/US-006-view-and-edit-profile.md) | cubierto |
| FR-023 | [US-007](user-stories/US-007-change-email.md), [US-008](user-stories/US-008-change-password.md), [US-009](user-stories/US-009-delete-and-restore-own-account.md) | cubierto |
| FR-024 | [US-007](user-stories/US-007-change-email.md) | cubierto |
| FR-025 | [US-007](user-stories/US-007-change-email.md) | cubierto |
| FR-026 | [US-007](user-stories/US-007-change-email.md) | cubierto |
| FR-027 | [US-008](user-stories/US-008-change-password.md) | cubierto |
| FR-028 | [US-008](user-stories/US-008-change-password.md) | cubierto |
| FR-029 | [US-004](user-stories/US-004-profile-and-password-validation.md), [US-008](user-stories/US-008-change-password.md) | cubierto |
| FR-030 | [US-009](user-stories/US-009-delete-and-restore-own-account.md) | cubierto |
| FR-031 | [US-009](user-stories/US-009-delete-and-restore-own-account.md) | cubierto |
| FR-032 | [US-009](user-stories/US-009-delete-and-restore-own-account.md) | cubierto |
| FR-033 | [US-009](user-stories/US-009-delete-and-restore-own-account.md) | cubierto |
| FR-034 | [US-010](user-stories/US-010-personal-data-erasure.md) | cubierto |
| FR-035 | [US-010](user-stories/US-010-personal-data-erasure.md) | cubierto |
| FR-036 | [US-011](user-stories/US-011-password-verification-for-authentication.md) | cubierto |
| FR-037 | [US-011](user-stories/US-011-password-verification-for-authentication.md) | cubierto |
| FR-038 | [US-011](user-stories/US-011-password-verification-for-authentication.md) | cubierto |
| FR-039 | [US-011](user-stories/US-011-password-verification-for-authentication.md) | cubierto |
| FR-040 | [US-012](user-stories/US-012-second-factors-and-backup-codes.md) | cubierto |
| FR-041 | [US-012](user-stories/US-012-second-factors-and-backup-codes.md) | cubierto |
| FR-127 | [US-012](user-stories/US-012-second-factors-and-backup-codes.md) | cubierto |
| FR-128 | [US-012](user-stories/US-012-second-factors-and-backup-codes.md) | cubierto |
| FR-129 | [US-012](user-stories/US-012-second-factors-and-backup-codes.md) | cubierto |
| FR-130 | [US-012](user-stories/US-012-second-factors-and-backup-codes.md) | cubierto |
| FR-131 | [US-006](user-stories/US-006-view-and-edit-profile.md) | cubierto |
| FR-132 | [US-006](user-stories/US-006-view-and-edit-profile.md) | cubierto |
| FR-133 | [US-006](user-stories/US-006-view-and-edit-profile.md) | cubierto |
| FR-134 | [US-006](user-stories/US-006-view-and-edit-profile.md) | cubierto |
| FR-135 | [US-006](user-stories/US-006-view-and-edit-profile.md) | cubierto |
| FR-042 | [US-012](user-stories/US-012-second-factors-and-backup-codes.md) | cubierto |
| FR-043 | [US-012](user-stories/US-012-second-factors-and-backup-codes.md) | cubierto |
| FR-044 | [US-012](user-stories/US-012-second-factors-and-backup-codes.md) | cubierto |
| FR-045 | [US-001](user-stories/US-001-self-registration.md), [US-013](user-stories/US-013-account-data-for-authorization.md) | cubierto |
| FR-046 | [US-013](user-stories/US-013-account-data-for-authorization.md) | cubierto |
| FR-047 | [US-013](user-stories/US-013-account-data-for-authorization.md) | cubierto |
| FR-048 | [US-013](user-stories/US-013-account-data-for-authorization.md) | cubierto |
| FR-049 | [US-014](user-stories/US-014-account-deactivation-notices.md) | cubierto |
| FR-050 | [US-014](user-stories/US-014-account-deactivation-notices.md) | cubierto |
| FR-051 | [US-015](user-stories/US-015-admin-creation-and-invitation.md) | cubierto |
| FR-052 | [US-015](user-stories/US-015-admin-creation-and-invitation.md) | cubierto |
| FR-053 | [US-015](user-stories/US-015-admin-creation-and-invitation.md) | cubierto |
| FR-054 | [US-015](user-stories/US-015-admin-creation-and-invitation.md) | cubierto |
| FR-055 | [US-015](user-stories/US-015-admin-creation-and-invitation.md) | cubierto |
| FR-056 | [US-015](user-stories/US-015-admin-creation-and-invitation.md) | cubierto |
| FR-057 | [US-015](user-stories/US-015-admin-creation-and-invitation.md) | cubierto |
| FR-058 | [US-016](user-stories/US-016-terms-re-acceptance.md) | cubierto |
| FR-059 | [US-016](user-stories/US-016-terms-re-acceptance.md) | cubierto |
| FR-060 | [US-016](user-stories/US-016-terms-re-acceptance.md) | cubierto |
| FR-061 | [US-016](user-stories/US-016-terms-re-acceptance.md) | cubierto |
| FR-062 | [US-017](user-stories/US-017-administrator-check.md) | cubierto |
| FR-063 | [US-017](user-stories/US-017-administrator-check.md) | cubierto |
| FR-064 | [US-017](user-stories/US-017-administrator-check.md) | cubierto |
| FR-065 | [US-018](user-stories/US-018-administrator-role-management.md) | cubierto |
| FR-066 | [US-018](user-stories/US-018-administrator-role-management.md) | cubierto |
| FR-067 | [US-018](user-stories/US-018-administrator-role-management.md) | cubierto |
| FR-068 | [US-018](user-stories/US-018-administrator-role-management.md) | cubierto |
| FR-069 | [US-019](user-stories/US-019-admin-account-queries.md) | cubierto |
| FR-070 | [US-020](user-stories/US-020-admin-edit-account-and-factors.md) | cubierto |
| FR-071 | [US-020](user-stories/US-020-admin-edit-account-and-factors.md) | cubierto |
| FR-072 | [US-020](user-stories/US-020-admin-edit-account-and-factors.md) | cubierto |
| FR-073 | [US-022](user-stories/US-022-audit-trail-and-admin-query.md) | cubierto |
| FR-074 | [US-022](user-stories/US-022-audit-trail-and-admin-query.md) | cubierto |
| FR-075 | [US-021](user-stories/US-021-admin-account-lifecycle.md) | cubierto |
| FR-076 | [US-021](user-stories/US-021-admin-account-lifecycle.md) | cubierto |
| FR-077 | [US-021](user-stories/US-021-admin-account-lifecycle.md) | cubierto |
| FR-078 | [US-021](user-stories/US-021-admin-account-lifecycle.md) | cubierto |
| FR-079 | [US-020](user-stories/US-020-admin-edit-account-and-factors.md), [US-021](user-stories/US-021-admin-account-lifecycle.md) | cubierto |
| FR-080 | [US-022](user-stories/US-022-audit-trail-and-admin-query.md) | cubierto |
| FR-081 | [US-023](user-stories/US-023-email-delivery-failures.md) | cubierto |
| FR-082 | [US-004](user-stories/US-004-profile-and-password-validation.md) | cubierto |
| FR-083 | [US-001](user-stories/US-001-self-registration.md) | cubierto |
| FR-084 | [US-002](user-stories/US-002-email-verification.md) | cubierto |
| FR-085 | [US-002](user-stories/US-002-email-verification.md) | cubierto |
| FR-086 | [US-007](user-stories/US-007-change-email.md), [US-020](user-stories/US-020-admin-edit-account-and-factors.md) | cubierto |
| FR-087 | [US-010](user-stories/US-010-personal-data-erasure.md) | cubierto |
| FR-088 | [US-012](user-stories/US-012-second-factors-and-backup-codes.md) | cubierto |
| FR-089 | [US-012](user-stories/US-012-second-factors-and-backup-codes.md) | cubierto |
| FR-090 | [US-017](user-stories/US-017-administrator-check.md) | cubierto |
| FR-091 | [US-015](user-stories/US-015-admin-creation-and-invitation.md), [US-019](user-stories/US-019-admin-account-queries.md), [US-020](user-stories/US-020-admin-edit-account-and-factors.md) | cubierto |
| FR-092 | [US-020](user-stories/US-020-admin-edit-account-and-factors.md), [US-021](user-stories/US-021-admin-account-lifecycle.md) | cubierto |
| FR-093 | [US-020](user-stories/US-020-admin-edit-account-and-factors.md), [US-021](user-stories/US-021-admin-account-lifecycle.md) | cubierto |
| FR-094 | [US-021](user-stories/US-021-admin-account-lifecycle.md) | cubierto |
| FR-095 | [US-017](user-stories/US-017-administrator-check.md) | cubierto |
| FR-096 | [US-011](user-stories/US-011-password-verification-for-authentication.md) | cubierto |
| FR-097 | [US-020](user-stories/US-020-admin-edit-account-and-factors.md) | cubierto |
| FR-098 | [US-020](user-stories/US-020-admin-edit-account-and-factors.md) | cubierto |
| FR-099 | [US-020](user-stories/US-020-admin-edit-account-and-factors.md) | cubierto |
| FR-100 | [US-001](user-stories/US-001-self-registration.md) | cubierto |
| FR-101 | [US-007](user-stories/US-007-change-email.md) | cubierto |
| FR-102 | [US-020](user-stories/US-020-admin-edit-account-and-factors.md) | cubierto |
| FR-103 | [US-018](user-stories/US-018-administrator-role-management.md) | cubierto |
| FR-104 | [US-018](user-stories/US-018-administrator-role-management.md) | cubierto |
| FR-105 | [US-022](user-stories/US-022-audit-trail-and-admin-query.md) | cubierto |
| FR-106 | [US-001](user-stories/US-001-self-registration.md) | cubierto |
| FR-107 | [US-025](user-stories/US-025-audit-and-security-integration.md) | cubierto |
| FR-108 | [US-025](user-stories/US-025-audit-and-security-integration.md) | cubierto |
| BR-001 | [US-001](user-stories/US-001-self-registration.md), [US-015](user-stories/US-015-admin-creation-and-invitation.md) | cubierto |
| BR-002 | [US-004](user-stories/US-004-profile-and-password-validation.md), [US-006](user-stories/US-006-view-and-edit-profile.md), [US-007](user-stories/US-007-change-email.md), [US-015](user-stories/US-015-admin-creation-and-invitation.md), [US-020](user-stories/US-020-admin-edit-account-and-factors.md) | cubierto |
| BR-003 | [US-001](user-stories/US-001-self-registration.md), [US-002](user-stories/US-002-email-verification.md), [US-011](user-stories/US-011-password-verification-for-authentication.md), [US-015](user-stories/US-015-admin-creation-and-invitation.md) | cubierto |
| BR-004 | [US-002](user-stories/US-002-email-verification.md), [US-007](user-stories/US-007-change-email.md) | cubierto |
| BR-005 | [US-002](user-stories/US-002-email-verification.md), [US-003](user-stories/US-003-repeated-registration-and-rate-limit.md) | cubierto |
| BR-006 | [US-003](user-stories/US-003-repeated-registration-and-rate-limit.md), [US-007](user-stories/US-007-change-email.md) | cubierto |
| BR-007 | [US-003](user-stories/US-003-repeated-registration-and-rate-limit.md) | cubierto |
| BR-008 | [US-004](user-stories/US-004-profile-and-password-validation.md) | cubierto |
| BR-009 | [US-004](user-stories/US-004-profile-and-password-validation.md) | cubierto |
| BR-010 | [US-005](user-stories/US-005-profile-picture.md) | cubierto |
| BR-011 | [US-007](user-stories/US-007-change-email.md), [US-008](user-stories/US-008-change-password.md), [US-009](user-stories/US-009-delete-and-restore-own-account.md) | cubierto |
| BR-012 | [US-007](user-stories/US-007-change-email.md), [US-020](user-stories/US-020-admin-edit-account-and-factors.md) | cubierto |
| BR-013 | [US-004](user-stories/US-004-profile-and-password-validation.md), [US-008](user-stories/US-008-change-password.md) | cubierto |
| BR-014 | [US-009](user-stories/US-009-delete-and-restore-own-account.md), [US-010](user-stories/US-010-personal-data-erasure.md), [US-021](user-stories/US-021-admin-account-lifecycle.md) | cubierto |
| BR-015 | [US-001](user-stories/US-001-self-registration.md), [US-015](user-stories/US-015-admin-creation-and-invitation.md), [US-016](user-stories/US-016-terms-re-acceptance.md) | cubierto |
| BR-016 | [US-004](user-stories/US-004-profile-and-password-validation.md), [US-006](user-stories/US-006-view-and-edit-profile.md), [US-013](user-stories/US-013-account-data-for-authorization.md) | cubierto |
| BR-017 | [US-001](user-stories/US-001-self-registration.md), [US-010](user-stories/US-010-personal-data-erasure.md), [US-013](user-stories/US-013-account-data-for-authorization.md) | cubierto |
| BR-018 | [US-006](user-stories/US-006-view-and-edit-profile.md) | cubierto |
| BR-019 | [US-013](user-stories/US-013-account-data-for-authorization.md), [US-014](user-stories/US-014-account-deactivation-notices.md) | cubierto |
| BR-020 | [US-015](user-stories/US-015-admin-creation-and-invitation.md) | cubierto |
| BR-021 | [US-017](user-stories/US-017-administrator-check.md) | cubierto |
| BR-022 | [US-018](user-stories/US-018-administrator-role-management.md) | cubierto |
| BR-023 | [US-010](user-stories/US-010-personal-data-erasure.md), [US-018](user-stories/US-018-administrator-role-management.md) | cubierto |
| BR-024 | [US-019](user-stories/US-019-admin-account-queries.md), [US-020](user-stories/US-020-admin-edit-account-and-factors.md), [US-021](user-stories/US-021-admin-account-lifecycle.md) | cubierto |
| BR-025 | [US-022](user-stories/US-022-audit-trail-and-admin-query.md), [US-024](user-stories/US-024-quality-and-non-functional.md) | cubierto |
| BR-026 | [US-024](user-stories/US-024-quality-and-non-functional.md) | cubierto |
| BR-027 | [US-001](user-stories/US-001-self-registration.md), [US-002](user-stories/US-002-email-verification.md) | cubierto |
| BR-028 | [US-010](user-stories/US-010-personal-data-erasure.md), [US-021](user-stories/US-021-admin-account-lifecycle.md) | cubierto |
| BR-029 | [US-012](user-stories/US-012-second-factors-and-backup-codes.md) | cubierto |
| BR-030 | [US-015](user-stories/US-015-admin-creation-and-invitation.md), [US-017](user-stories/US-017-administrator-check.md), [US-018](user-stories/US-018-administrator-role-management.md), [US-019](user-stories/US-019-admin-account-queries.md), [US-020](user-stories/US-020-admin-edit-account-and-factors.md), [US-021](user-stories/US-021-admin-account-lifecycle.md) | cubierto |
| BR-031 | [US-019](user-stories/US-019-admin-account-queries.md), [US-022](user-stories/US-022-audit-trail-and-admin-query.md) | cubierto |
| BR-032 | [US-023](user-stories/US-023-email-delivery-failures.md) | cubierto |
| BR-033 | [US-025](user-stories/US-025-audit-and-security-integration.md) | cubierto |
| BR-034 | [US-025](user-stories/US-025-audit-and-security-integration.md) | cubierto |
| BR-035 | [US-006](user-stories/US-006-view-and-edit-profile.md) | cubierto |
| NFR-001 | [US-024](user-stories/US-024-quality-and-non-functional.md) | cubierto |
| NFR-002 | [US-024](user-stories/US-024-quality-and-non-functional.md) | cubierto |
| NFR-003 | [US-024](user-stories/US-024-quality-and-non-functional.md) | cubierto |
| NFR-004 | [US-024](user-stories/US-024-quality-and-non-functional.md) | cubierto |
| NFR-005 | [US-024](user-stories/US-024-quality-and-non-functional.md) | cubierto |
| NFR-006 | [US-024](user-stories/US-024-quality-and-non-functional.md) | cubierto |
| NFR-007 | [US-024](user-stories/US-024-quality-and-non-functional.md) | cubierto |
| NFR-008 | [US-024](user-stories/US-024-quality-and-non-functional.md) | cubierto |
| NFR-009 | — | removido (trasladado a `identity-web`) |
| NFR-010 | [US-024](user-stories/US-024-quality-and-non-functional.md) | cubierto |
| NFR-011 | [US-024](user-stories/US-024-quality-and-non-functional.md) | cubierto |
| NFR-012 | — | removido (v0.13.0) |
| NFR-013 | [US-024](user-stories/US-024-quality-and-non-functional.md) | cubierto |
| NFR-014 | [US-024](user-stories/US-024-quality-and-non-functional.md) | cubierto |
| NFR-015 | [US-010](user-stories/US-010-personal-data-erasure.md) | cubierto |
| FR-136 | [US-026](user-stories/US-026-own-account-api-for-identity-web.md) | cubierto |
| FR-137 | [US-026](user-stories/US-026-own-account-api-for-identity-web.md) | cubierto |
| FR-138 | [US-026](user-stories/US-026-own-account-api-for-identity-web.md) | cubierto |
| FR-139 | [US-026](user-stories/US-026-own-account-api-for-identity-web.md) | cubierto |
| FR-140 | [US-026](user-stories/US-026-own-account-api-for-identity-web.md) | cubierto |
| FR-141 | [US-026](user-stories/US-026-own-account-api-for-identity-web.md) | cubierto |
| FR-142 | [US-026](user-stories/US-026-own-account-api-for-identity-web.md) | cubierto |
| FR-143 | [US-026](user-stories/US-026-own-account-api-for-identity-web.md) | cubierto |
| FR-144 | [US-026](user-stories/US-026-own-account-api-for-identity-web.md) | cubierto |
| BR-036 | [US-026](user-stories/US-026-own-account-api-for-identity-web.md) | cubierto |

### Índice de propuestas

| ID | Título | Estado |
| --- | --- | --- |
| [PROP-001](proposals/PROP-001-admin-query-user-sessions.md) | El administrador consulta las sesiones activas de un usuario | propuesta |
| [PROP-002](proposals/PROP-002-admin-close-user-sessions.md) | El administrador cierra una o todas las sesiones de un usuario | propuesta |
| [PROP-003](proposals/PROP-003-admin-unlock-user.md) | El administrador levanta el bloqueo temporal de un usuario | propuesta |
| [PROP-004](proposals/PROP-004-account-creation-by-applications.md) | Creación de cuentas por otras aplicaciones de Yimall | propuesta |
| [PROP-005](proposals/PROP-005-phone-verification.md) | Verificación del teléfono y su uso como identificador | propuesta |
| [PROP-006](proposals/PROP-006-document-identity-verification.md) | Verificación de identidad con documento | propuesta |
| [PROP-007](proposals/PROP-007-registration-captcha.md) | CAPTCHA en el autorregistro | propuesta |
| [PROP-008](proposals/PROP-008-phone-scope.md) | Entrega del teléfono a los clientes con el scope `phone` | propuesta |

## 19. Registro de cambios

| Versión | Fecha | Cambio | Autor |
| --- | --- | --- | --- |
| 0.1.0 | 2026-11-26 | Encabezado inicial | `briancastro-bc` |
| 0.2.0 | 2026-12-02 | Primer borrador completo tras 10 rondas de entrevista: 82 FR, 26 BR, 14 NFR y 15 preguntas abiertas. Corregidos el título y el enlace de RFC 9700 | Usuario y Claude |
| 0.3.0 | 2026-12-02 | Respondidas OQ-001 a OQ-015 y aprobada la división MVP / fuera del alcance. Añadidos FR-083 a FR-094, BR-027 a BR-032 y NFR-015; modificados FR-001, FR-004, FR-008, FR-016, FR-022, FR-025, FR-034, FR-036, FR-037, FR-041, FR-050, FR-057, FR-058, FR-062, FR-067 a FR-069, FR-077, FR-078, FR-080, FR-081, BR-003, BR-004, BR-012, BR-014, BR-015 y BR-021 | Usuario y Claude |
| 0.4.0 | 2026-12-03 | Escritas 24 historias y PROP-004 a PROP-008; trazabilidad completa. Añadidos FR-095 (la comprobación distingue la falta de `mfa`), FR-096 (consulta por `sub`, que `authentication` ya necesitaba) y OQ-016; aclarados FR-026 (aviso al dueño, según BR-006), FR-071 y FR-090 | Usuario y Claude |
| 0.5.0 | 2026-12-03 | Alineado el 401 de RFC 9470 (FR-090, BR-030) con los otros cuatro contextos y registrados los cambios ya aplicados en ellos | Usuario y Claude |
| 0.6.0 | 2026-12-03 | Respondida OQ-016: añadidos FR-097 a FR-099; modificados FR-071 y BR-012. Confirmados por el usuario FR-095 y FR-096 | Usuario y Claude |
| 0.7.0 | 2026-12-06 | Revisión interactiva de las historias (Usuario, 2026-12-06). Añadidos FR-100 (enlace «ya tengo cuenta / iniciar sesión»), FR-101 (correo nuevo ocupado al confirmar el código), FR-102 (el administrador solo edita, cambia el correo o quita factores en cuentas activas o desactivadas), FR-103 (rol `admin` solo a cuentas activas), FR-104 (el rol se conserva en cuentas desactivadas o en borrado) y FR-105 (eventos de auditoría sin persona: `sistema` o el contexto, sin IP ni navegador). Modificados FR-009 y FR-011 (solo se reemplaza la pendiente creada por autorregistro), FR-017 y FR-018 (2 MiB = 2.097.152 bytes), FR-034 (lista de lo que se elimina y lo que se conserva), FR-053 (alias y teléfono opcionales al completar el alta), FR-061 (referencia a la BR-031 de `authentication`), FR-074, FR-079 y FR-094 (la cuenta pendiente borrada pasa a `borrada`, conserva su `sub` y no se avisa), y BR-005, BR-010, BR-012, BR-014, BR-015, BR-022 a BR-025, BR-027 y BR-030. Añadidos el dato «origen del alta», los términos MiB y `sistema`, la restricción de los términos como configuración del despliegue y casos límite. Las 24 historias aprobadas (pasan a `ready`) Añadido FR-106 (enlace «ya tengo cuenta» sin solicitud pendiente lleva a «Mi cuenta»; Usuario, 2026-12-06). | Usuario y Claude |
| 0.8.0 | 2026-12-06 | Cambio exigido por el SPEC de `consent-and-grants` v0.2.0 (sección 16 de ese contexto; Usuario, 2026-12-06 (SPEC de consent-and-grants v0.2.0)): modificados FR-049 y BR-019 para avisar las bajas también a `consent-and-grants` (FR-038 y FR-039 de ese contexto); los reintentos de FR-050 también le aplican. Actualizados actores, dependencias, casos límite e interfaces. US-014 actualizada y pendiente de re-aprobación | Usuario y Claude |
| 0.8.0 | 2026-12-06 | `consent-and-grants` añadido al actor «Contextos con API de administración» (usa FR-062 y FR-095; FR-034 de `consent-and-grants`; Usuario, 2026-12-06). Sin cambio de requisitos | Usuario y Claude |
| 0.9.0 | 2026-12-07 | Cambios exigidos por el SPEC de `audit-and-security` v0.2.0 (sección 16 de ese contexto; Usuario, 2026-12-07 (SPEC de audit-and-security v0.2.0)): añadidos FR-107 (publicación de los eventos de cambio de correo, contraseña, factor, estado y rol por el `EventBus` con Transactional Outbox, [ADR-004](../../../adr/ADR-004-use-transactional-outbox-with-in-process-relay-for-guaranteed-integration.md), Propuesto), FR-108 (cabeceras de seguridad comunes), BR-033 y BR-034. `audit-and-security` añadido al actor «Contextos con API de administración» (FR-062 y FR-095; FR-008 de ese contexto) y como actor interno. Actualizados glosario, dependencias, casos límite, interfaces, entrega y trazabilidad; añadida US-025; US-017 cita a `audit-and-security` sin cambio de requisitos | Usuario y Claude |
| 0.9.1 | 2026-12-09 | ADR-004 pasa de Propuesto a Aceptado en las citas (Usuario, 2026-12-09). Sin cambios de comportamiento. | Usuario |
| 0.10.0 | 2026-12-16 | La inscripción TOTP pasa a este contexto: genera y guarda el secreto pendiente y confirma el primer código (Usuario, 2026-12-16; alinea con `authentication` v0.11.0). Añadidos FR-127 a FR-130; modificados FR-041 y BR-029. US-012 re-aprobada el 2026-12-16 | Usuario y Claude |
| 0.11.0 | 2027-01-01 | Modificado FR-107: el evento de cancelación del borrado indica el estado al que volvió la cuenta, para FR-081 de `audit-and-security` v0.3.0. El usuario aprueba US-014, ya implementada (pasa a `ready`; Usuario, 2027-01-01). | Usuario y Claude |
| 0.12.0 | 2027-01-01 | Definiciones previas a «Mi cuenta» (Usuario, 2027-01-01): añadidos FR-131 a FR-135 y BR-035 (sesión atada a la de `authentication`; sección «Aplicaciones con acceso»). Añadida OQ-017: las fotos irán a un almacenamiento de objetos por definir ([IDP-ADR-001](../../../adr/identity-provider/IDP-ADR-001-store-profile-pictures-in-an-object-store.md), Propuesto); bloquea FR-017 a FR-019 y US-005, que pasa a `draft`. | Usuario y Claude |
| 0.13.0 | 2027-01-01 | Las pantallas pasan a `identity-web` ([ADR-006](../../../adr/ADR-006-serve-identity-ui-apart-from-the-oidc-engine-on-one-origin.md), Propuesto): añadidos FR-136 a FR-143, BR-036 y US-026 (API de la cuenta propia); modificadas NFR-010 y NFR-011; NFR-009 se traslada y NFR-012 se retira. US-024 vuelve a `draft` hasta su re-aprobación. Pendiente de aprobación. | Usuario y Claude |
| 0.13.1 | 2027-01-01 | El usuario aprueba los cambios de v0.13.0; US-026 y US-024 pasan a `ready` (Usuario, 2027-01-01). Sin cambios de comportamiento. | Usuario |
| 0.14.0 | 2027-01-02 | Pedido del usuario: añadido FR-144 (la raíz del emisor lleva a «Mi cuenta») y su escenario en US-026 | Usuario y Claude |
