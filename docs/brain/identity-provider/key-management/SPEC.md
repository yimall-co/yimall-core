# SPEC: key-management (manejo de claves y algoritmos para OAuth 2.0 y OpenID Connect)

| Campo | Valor |
| --- | --- |
| Estado | borrador |
| Versión | 0.9.1 |
| Responsable | `briancastro-bc` |
| Última actualización | 2027-01-01 |
| Relacionado | [README del Identity Provider](../README.md), [SPEC de client-registry](../client-registry/SPEC.md), [README del resource-server](../../resource-server/README.md), [RFC 7515](https://www.rfc-editor.org/rfc/rfc7515), [RFC 7516](https://www.rfc-editor.org/rfc/rfc7516), [RFC 7517](https://www.rfc-editor.org/rfc/rfc7517), [RFC 7518](https://www.rfc-editor.org/rfc/rfc7518), [RFC 7519](https://www.rfc-editor.org/rfc/rfc7519), [RFC 8037](https://www.rfc-editor.org/rfc/rfc8037), [OpenID Connect Discovery 1.0](https://openid.net/specs/openid-connect-discovery-1_0.html), [RFC 9470](https://www.rfc-editor.org/rfc/rfc9470), [SPEC de identity-and-accounts](../identity-and-accounts/SPEC.md), [SPEC de audit-and-security](../audit-and-security/SPEC.md) v0.2.0, [ADR-004](../../../adr/ADR-004-use-transactional-outbox-with-in-process-relay-for-guaranteed-integration.md), [OpenID Shared Signals Framework 1.0](https://openid.net/specs/openid-sharedsignals-framework-1_0.html), [RFC 8417](https://www.rfc-editor.org/rfc/rfc8417) |

**Convenciones del documento.**

- Los requisitos usan la sintaxis EARS en español: "Cuando…", "Mientras…", "Si…, entonces…", "Donde…", siempre con "deberá".
- "El gestor de claves" es el sistema que describe este documento: el bounded context `key-management` del Identity Provider.
- Un requisito marcado **(bloqueado por OQ-xxx)** no se puede implementar ni verificar hasta resolver esa pregunta abierta (sección 17).
- Los nombres de parámetros y valores de los estándares (`kid`, `alg`, `use`, `jwks_uri`, `RS256`, etc.) se escriben tal como los definen las RFC, sin traducir.
- Las duraciones se cuentan desde el instante en que la clave entra en el estado indicado ("90 días como activa" = 90 × 24 horas desde su activación).

## 1. Resumen

El gestor de claves genera, custodia, publica y rota las claves criptográficas propias del Identity Provider de Yimall. Firma los tokens que emite el contexto `authorization` (ID tokens y access tokens JWT) y descifra los request objects que los clientes cifran con las claves públicas del Identity Provider. Publica las claves públicas en un JWKS y el documento de descubrimiento de OpenID Connect, para que el `resource-server` y los clientes verifiquen los tokens. Además, le indica a `client-registry` qué algoritmos admite el Identity Provider. Las claves rotan de forma automática cada 90 días, el administrador puede rotarlas a mano o revocarlas si se ven comprometidas, y cada cambio queda en un historial auditable.

## 2. Planteamiento del problema

Un Identity Provider de OpenID Connect firma sus ID tokens (OpenID Connect Core 1.0, sección 2) y publica sus claves públicas en un `jwks_uri` para que cualquiera las verifique (OpenID Connect Discovery 1.0, sección 3). El Identity Provider de Yimall es propio y no depende de un proveedor externo, así que también debe gestionar sus propias claves. Sin este contexto:

- `authorization` no tendría con qué firmar los tokens, y el `resource-server` no podría verificarlos;
- una clave que nunca rota amplía, sin límite de tiempo, el daño que causa una filtración;
- una rotación mal coordinada invalida tokens legítimos, porque los verificadores aún no conocen la clave nueva o ya no encuentran la anterior;
- `client-registry` no puede validar los metadatos de firma y cifrado de los clientes (sus preguntas OQ-003 y OQ-004 dependen de este contexto);
- sin custodia cifrada ni revocación, una clave privada filtrada no se puede contener.

**Objetivos de este trabajo:**

1. Firmar con RS256, ES256 y EdDSA, y descifrar con RSA-OAEP y RSA-OAEP-256 (con A128CBC-HS256 o A256GCM).
2. Rotar las claves cada 90 días sin que ningún token válido deje de verificarse.
3. Permitir que el administrador rote las claves a mano o las revoque de inmediato si se ven comprometidas.
4. Custodiar las claves privadas cifradas y no exponerlas nunca.
5. Publicar el JWKS y el documento de descubrimiento conforme a OpenID Connect.

## 3. Objetivos y métricas de éxito

| Objetivo | Métrica | Meta | Cómo se mide |
|---|---|---|---|
| Rotaciones sin interrupción | Tokens válidos que dejan de verificarse a causa de una rotación normal (automática o manual) | 0 | Pruebas de rotación con verificadores que cachean el JWKS 1 hora (NFR-006) |
| Rotaciones a tiempo | Porcentaje de claves activas que se rotan al cumplir 90 días como activas | 100 % | Eventos de activación y retirada de la auditoría |
| Custodia segura | Claves privadas en claro en el almacenamiento, en los registros o en las respuestas | 0 | Inspección y pruebas (NFR-001) |
| Conformidad con OpenID Connect | Porcentaje de pruebas de conformidad de la OpenID Foundation sobre firma, JWKS y descubrimiento que pasan | 100 % | Suite de conformidad de la OpenID Foundation, planes «Basic OP» y «Config OP» (NFR-005) |

## 4. No objetivos

Estos temas no los resuelve este bounded context, ni ahora ni después; los resuelven otros contextos del Identity Provider:

- Emitir, validar o revocar tokens, y decidir sus contenidos o su vida útil (contexto `authorization`). El gestor de claves solo firma y descifra lo que le pide `authorization`.
- Cifrar ID tokens y respuestas de userinfo con las claves públicas del cliente (contexto `authorization`; las claves del cliente las valida `client-registry`).
- Registrar y validar las claves de los clientes (`jwks`, `jwks_uri`) (contexto `client-registry`).
- Autenticar y autorizar al administrador (contexto `identity-and-accounts`).

## 5. Alcance

### Dentro del alcance (MVP)

- Claves de firma del Identity Provider para RS256, ES256 y EdDSA (Ed25519), con una clave activa por algoritmo.
- Claves de cifrado del Identity Provider para RSA-OAEP y RSA-OAEP-256, con una clave activa por algoritmo y el mismo ciclo de vida que las de firma.
- Ciclo de vida de las claves: siguiente (publicada 24 horas antes de firmar), activa, retirada, expirada y revocada.
- Rotación automática cada 90 días, con reintentos y un límite de 7 días adicionales si falla.
- Rotación manual y revocación por compromiso a cargo del administrador.
- Firma de contenidos y descifrado de request objects para el contexto `authorization`.
- Publicación del JWKS (cacheable 1 hora) y del documento de descubrimiento de OpenID Connect.
- Catálogo de algoritmos admitidos para el contexto `client-registry`.
- Custodia de las claves privadas en Postgres, cifradas con una clave maestra fija que llega con la configuración del despliegue.
- API de administración para consultar las claves y sus eventos de auditoría.
- Auditoría de los eventos del ciclo de vida, conservada indefinidamente.

### Fuera del alcance

| Ítem | Propuesta |
|---|---|
| Custodia de las claves privadas en un KMS o HSM externo | [PROP-001](proposals/PROP-001-external-kms-hsm-custody.md) |
| Rotación de la clave maestra | [PROP-002](proposals/PROP-002-master-key-rotation.md) |

## 6. Usuarios y actores

| Actor | Descripción | Permisos y capacidades |
|---|---|---|
| Administrador | Persona que opera el Identity Provider. Se autentica mediante el contexto `identity-and-accounts`, fuera del alcance de este documento. | Consultar claves (sin material privado) y eventos de auditoría, rotar a mano un algoritmo y revocar una clave. No puede leer, importar ni exportar material privado. |
| Programador de rotación | Proceso del propio gestor de claves que, sin intervención humana, genera, activa, retira y expira claves según los plazos de la sección 11. | Ejecutar la rotación automática y sus reintentos. |
| Contexto `authorization` | Bounded context del Identity Provider que emite tokens. | Pedir la firma de un contenido con un algoritmo admitido y pedir el descifrado de un request object. |
| Contexto `client-registry` | Bounded context del Identity Provider que registra clientes. | Consultar el catálogo de algoritmos admitidos. |
| Contexto `audit-and-security` | Bounded context del Identity Provider que emite señales de seguridad (Security Event Tokens) a los clientes. | Pedir la firma RS256 de un SET (FR-040); aportar los metadatos del transmisor SSF (FR-041); recibir por el `EventBus` los eventos de seguridad de este contexto (FR-042). |
| Verificador | Cualquier sistema que verifica tokens del Identity Provider: el `resource-server` y los clientes. No se autentica. | Leer el JWKS y el documento de descubrimiento. |

## 7. Glosario

| Término | Definición | Ejemplo |
|---|---|---|
| Clave | Par de clave pública y clave privada que el Identity Provider usa para firmar o para descifrar. | |
| Material privado | Parte secreta de una clave (por ejemplo, los parámetros `d`, `p`, `q` de una clave RSA). Nunca sale del gestor de claves. | |
| Clave de firma | Clave con `use: sig`. Su parte privada firma tokens; su parte pública los verifica. | |
| Clave de cifrado | Clave con `use: enc`. Su parte pública la usan los clientes para cifrar request objects; su parte privada los descifra. | |
| JWS | JSON Web Signature (RFC 7515): contenido firmado digitalmente. Un JWT firmado es un JWS. | |
| JWE | JSON Web Encryption (RFC 7516): contenido cifrado. | |
| JWT | JSON Web Token (RFC 7519): estructura firmada (y opcionalmente cifrada) con datos en formato JSON. | ID token |
| JWK | JSON Web Key (RFC 7517): representación en JSON de una clave pública. | |
| JWKS | JSON Web Key Set: documento con una lista de JWK. El del Identity Provider se publica en su `jwks_uri`. | |
| `kid` | Identificador de una clave dentro del JWKS. Va en la cabecera de cada JWS o JWE para indicar qué clave usar. | |
| `alg` | Algoritmo de una clave o de una firma o cifrado. | `ES256` |
| `enc` | Algoritmo de cifrado del contenido de un JWE. | `A256GCM` |
| `use` | Uso de una clave publicada: `sig` (firma) o `enc` (cifrado). | |
| RS256 | Firma RSA PKCS#1 v1.5 con SHA-256 (RFC 7518). | |
| ES256 | Firma ECDSA con la curva P-256 y SHA-256 (RFC 7518). | |
| EdDSA | Firma Edwards-curve con la curva Ed25519 (RFC 8037). | |
| RSA-OAEP / RSA-OAEP-256 | Cifrado de la clave de contenido con RSA OAEP, con SHA-1 o con SHA-256 (RFC 7518). | |
| A128CBC-HS256 / A256GCM | Algoritmos `enc` de cifrado del contenido (RFC 7518). | |
| `none` | Valor que indica que un contenido no está firmado. Solo se admite para userinfo y request objects (BR-011). | |
| ID token | Token de OpenID Connect que describe la autenticación del usuario. | |
| Request object | JWT con los parámetros de una solicitud de autorización (OpenID Connect Core, sección 6). | |
| Verificador | Sistema que comprueba la firma de un token con el JWKS. | El `resource-server` |
| Documento de descubrimiento | Documento JSON publicado en `/.well-known/openid-configuration` que describe el Identity Provider (OpenID Connect Discovery 1.0). | |
| Clave siguiente | Clave generada y publicada en el JWKS que todavía no firma ni es la clave de cifrado activa. | |
| Clave activa | Clave con la que se firma (o la clave de cifrado anunciada como vigente) para un algoritmo. Hay exactamente una por algoritmo. | |
| Clave retirada | Clave que dejó de ser activa pero sigue publicada para verificar los tokens ya emitidos. | |
| Clave expirada | Clave que cumplió su periodo de retirada: sale del JWKS y su material privado se destruye. | |
| Clave revocada | Clave invalidada por el administrador, por ejemplo por compromiso: sale del JWKS de inmediato y su material privado se destruye. | |
| Clave descartada | Clave siguiente eliminada al revocar la clave activa de su algoritmo (BR-008). | |
| Rotar | Reemplazar la clave activa de un algoritmo por una nueva. | |
| Rotación normal | Rotación con pre-publicación de 24 horas y retirada de la clave anterior: la automática y la manual. | |
| Revocación por compromiso | Revocación de una clave sospechosa de estar filtrada. | |
| Clave maestra | Clave simétrica, recibida con la configuración del despliegue, que cifra el material privado guardado en Postgres. | |
| Vida máxima de token | Mayor tiempo de validez de cualquier token que firma el Identity Provider: 15 minutos (access token e ID token; el refresh token es opaco y no se firma). La define `authorization` (BR-008 de ese contexto; respuesta a OQ-001). | 15 min |
| Catálogo de algoritmos | Lista de algoritmos de firma y cifrado que admite el Identity Provider (BR-001, BR-002, BR-011). | |
| Evento de auditoría | Registro inmutable de un cambio en el ciclo de vida de una clave. | |
| SET (Security Event Token) | JWT firmado que transporta eventos de seguridad (RFC 8417); lo genera `audit-and-security` y lo firma el gestor de claves. | — |
| Metadatos del transmisor SSF | Configuración del transmisor del OpenID Shared Signals Framework 1.0 que aporta `audit-and-security` y se publica en `/.well-known/ssf-configuration`. | — |
| Transactional Outbox | Patrón en el que el gestor de claves guarda el evento en su propio esquema, en la misma transacción que el cambio, y lo entrega después al menos una vez ([ADR-004](../../../adr/ADR-004-use-transactional-outbox-with-in-process-relay-for-guaranteed-integration.md), Aceptado). | — |
| Cabeceras de seguridad comunes | Cabeceras HTTP que toda respuesta del Identity Provider incluye (BR-010 de `audit-and-security`). | `X-Content-Type-Options: nosniff` |

## 8. Supuestos, restricciones y dependencias

- **Supuestos:** N/A — no hay supuestos sin confirmar; lo no confirmado está en la sección 17.
- **Restricciones:**
	- El Identity Provider se construye en Rust con Cargo ([README](../README.md)).
	- Base de datos: Postgres ([AGENTS.md](../../../../AGENTS.md)).
	- Conformidad con las RFC 7515, 7516, 7517, 7518, 7519 y 8037, y con OpenID Connect Discovery 1.0.
	- El JWKS y el documento de descubrimiento se sirven solo por TLS (OpenID Connect Discovery 1.0, secciones 3 y 4).
	- La clave maestra es fija en el MVP y llega con la configuración del despliegue.
- **Dependencias:**
	- `authorization`: define la vida máxima de los tokens (15 minutos, BR-008 de ese contexto; respuesta a OQ-001), pide firmas y descifrados, y aporta sus campos al documento de descubrimiento (OQ-009).
	- `client-registry`: consulta el catálogo de algoritmos (resuelve sus OQ-003 y OQ-004) y aporta sus campos al documento de descubrimiento (OQ-009).
	- `identity-and-accounts`: autentica y autoriza al administrador.
	- `resource-server`: verifica los access tokens con el JWKS.
	- `audit-and-security` ([SPEC de audit-and-security](../audit-and-security/SPEC.md) v0.2.0): pide la firma RS256 de los SETs (FR-040; FR-049 y BR-014 de ese contexto), aporta los metadatos del transmisor SSF para `/.well-known/ssf-configuration` (FR-041; FR-036 de ese contexto), recibe por el `EventBus` con Transactional Outbox ([ADR-004](../../../adr/ADR-004-use-transactional-outbox-with-in-process-relay-for-guaranteed-integration.md), Aceptado) los eventos de seguridad de este contexto (FR-042; BR-001 de ese contexto) y define las cabeceras HTTP de seguridad comunes (FR-043).

## 9. Visión general de la solución

El gestor de claves ofrece cuatro interfaces:

1. **Publicación (pública).** El JWKS, en el `jwks_uri`, con la parte pública de toda clave siguiente, activa o retirada, y el documento de descubrimiento en `/.well-known/openid-configuration`. Los verificadores pueden cachear el JWKS 1 hora.
2. **Interna, para `authorization`.** Firmar un contenido con un algoritmo (se usa la clave activa de ese algoritmo y su `kid` va en la cabecera) y descifrar un request object (se usa la clave de cifrado que indica su `kid`).
3. **Interna, para `client-registry`.** Consultar el catálogo de algoritmos admitidos.
4. **Administración.** Consultar las claves y su auditoría, rotar a mano un algoritmo y revocar una clave.

**Cómo funciona una rotación normal.** Cuando a la clave activa de un algoritmo le faltan 24 horas para cumplir 90 días, el gestor genera la clave siguiente y la publica en el JWKS. Como los verificadores cachean el JWKS como máximo 1 hora, al cabo de 24 horas todos la conocen. Entonces la clave siguiente pasa a ser la activa y la anterior queda retirada: sigue publicada hasta que expira el último token que pudo firmar (vida máxima de token + 24 horas, es decir, 24 horas y 15 minutos). Después expira, sale del JWKS y su material privado se destruye.

**Cuando algo falla.** Si la rotación automática no se completa, la clave actual sigue firmando y el gestor reintenta. Si al cumplir 97 días como activa (90 + 7) todavía no se ha podido rotar, el gestor deja de firmar con ella.

**Cuando una clave se ve comprometida.** El administrador la revoca: sale del JWKS de inmediato, su material privado se destruye y el gestor genera una clave nueva que firma de inmediato. Los tokens firmados con la clave revocada dejan de verificarse en cuanto los verificadores refrescan el JWKS (como máximo 1 hora).

**Beneficios por actor.** `authorization` firma sin conocer claves; los verificadores siempre encuentran la clave correcta por su `kid`; el administrador contiene una filtración en una sola operación; `client-registry` valida los metadatos de los clientes contra una única fuente.

### UX/UI

N/A — el contexto no tiene interfaz gráfica. La administración es por API (una consola web para `client-registry` ya es la propuesta PROP-002 de ese contexto).

## 10. Requisitos funcionales

### Inventario y generación de claves

| ID | Requisito | Justificación | Verificación |
|---|---|---|---|
| FR-001 | Mientras el Identity Provider esté en operación, el gestor de claves deberá mantener exactamente una clave de firma activa por cada algoritmo de firma de BR-001, salvo en el caso de FR-013. | BR-004. | prueba |
| FR-002 | Mientras el Identity Provider esté en operación, el gestor de claves deberá mantener exactamente una clave de cifrado activa por cada algoritmo de cifrado `alg` de BR-002, salvo en el caso de FR-013. | BR-004, BR-013. | prueba |
| FR-003 | Cuando el Identity Provider arranque sin ninguna clave generada para un algoritmo de BR-001 o BR-002, el gestor de claves deberá generar una clave para ese algoritmo y activarla de inmediato, sin pre-publicación. | No hay tokens previos que verificar; sin clave activa no se puede firmar (BR-004). | prueba |
| FR-004 | Cuando el gestor de claves genere una clave, deberá usar RSA de 2048 bits para RS256, RSA-OAEP y RSA-OAEP-256, la curva P-256 para ES256 y la curva Ed25519 para EdDSA. | BR-003. | prueba e inspección |
| FR-005 | Cuando el gestor de claves genere una clave, deberá asignarle un `kid` distinto del de cualquier otra clave que haya generado, incluidas las expiradas, revocadas y descartadas. | Un `kid` repetido haría que un verificador eligiera una clave equivocada (RFC 7517, sección 4.5). | prueba |

### Rotación automática

| ID | Requisito | Justificación | Verificación |
|---|---|---|---|
| FR-006 | Cuando a una clave activa le falten 24 horas para cumplir 90 días como activa, el gestor de claves deberá generar la clave siguiente del mismo algoritmo y publicarla en el JWKS. | Pre-publicación (BR-005): los verificadores la conocen antes de que firme. | prueba |
| FR-007 | Cuando una clave activa cumpla 90 días como activa y exista una clave siguiente del mismo algoritmo publicada hace al menos 24 horas, el gestor de claves deberá activar la clave siguiente y pasar la anterior a retirada. | BR-005. | prueba |
| FR-008 | Mientras una clave de firma esté retirada, el gestor de claves deberá mantenerla publicada en el JWKS y no deberá firmar con ella. | Los tokens ya emitidos se siguen verificando (BR-006). | prueba |
| FR-009 | Cuando una clave de firma cumpla, como retirada, la vida máxima de token más 24 horas, el gestor de claves deberá pasarla a expirada, quitarla del JWKS y destruir su material privado. | BR-006, BR-010. | prueba |
| FR-010 | Mientras una clave de cifrado esté retirada, el gestor de claves deberá mantenerla publicada en el JWKS y seguir descifrando con ella; cuando cumpla, como retirada, la vida máxima de token más 24 horas, deberá pasarla a expirada, quitarla del JWKS y destruir su material privado. | Un cliente pudo cifrar con ella antes de refrescar el JWKS. Mismo periodo que las de firma (BR-006, BR-013; respuesta a OQ-002). | prueba |

### Fallo de la rotación automática

| ID | Requisito | Justificación | Verificación |
|---|---|---|---|
| FR-011 | Si la generación de la clave siguiente o la activación de FR-007 falla, entonces el gestor de claves deberá mantener activa la clave actual, guardar un evento de fallo de rotación y reintentar con espera exponencial, desde 1 minuto hasta un máximo de 1 hora entre intentos. | BR-007 (respuesta a OQ-003). | prueba |
| FR-012 | Si una clave activa cumple 97 días como activa sin que se haya completado su rotación, entonces el gestor de claves deberá pasarla a retirada y guardar un evento de deshabilitación por límite. | BR-007: 90 días más 7 de límite. | prueba |
| FR-013 | Mientras no exista una clave de firma activa para un algoritmo, el gestor de claves deberá rechazar las solicitudes de firma con ese algoritmo. | Consecuencia de FR-012; no se firma con una clave vencida. | prueba |
| FR-014 | Cuando se complete la rotación de un algoritmo que quedó sin clave activa por FR-012, el gestor de claves deberá activar la clave nueva de inmediato, sin pre-publicación. | Restablecer la firma cuanto antes (respuesta a OQ-004). | prueba |

### Rotación manual y revocación

| ID | Requisito | Justificación | Verificación |
|---|---|---|---|
| FR-015 | Cuando el administrador pida rotar un algoritmo admitido, el gestor de claves deberá generar la clave siguiente de ese algoritmo, publicarla en el JWKS y, 24 horas después, activarla y pasar la anterior a retirada. | Rotación normal (BR-005). | prueba |
| FR-016 | Si el administrador pide rotar un algoritmo que ya tiene una clave siguiente, entonces el gestor de claves deberá responder con código 409 y el error `rotation_in_progress`, sin cambiar ninguna clave. | Hay una rotación en curso; la clave siguiente se activa cuando le toca (BR-014; respuesta a OQ-005). | prueba |
| FR-017 | Cuando el administrador revoque la clave activa de un algoritmo, el gestor de claves deberá quitarla del JWKS, destruir su material privado, descartar la clave siguiente de ese algoritmo si existe, y generar una clave nueva y activarla de inmediato, sin pre-publicación. | BR-008. | prueba |
| FR-018 | Cuando el administrador revoque una clave retirada, el gestor de claves deberá quitarla del JWKS y destruir su material privado. | BR-008. | prueba |
| FR-019 | Cuando el administrador revoque una clave siguiente, el gestor de claves deberá quitarla del JWKS, destruir su material privado, y generar y publicar de inmediato otra clave siguiente del mismo algoritmo, que se activará 24 horas después de publicada, sin esperar a que la clave activa cumpla 90 días como activa. | BR-008 (respuesta a OQ-006); activación a las 24 horas: Usuario, 2026-12-09. | prueba |
| FR-020 | Si el administrador pide rotar un algoritmo no admitido, entonces el gestor de claves deberá responder con código 400 y el error `unsupported_algorithm`; si pide revocar un `kid` inexistente, con código 404 y el error `not_found`; y si pide revocar una clave expirada, revocada o descartada, con código 409 y el error `key_not_revocable`. En todos los casos, sin cambiar ninguna clave. | Integridad del ciclo de vida (BR-014; respuesta a OQ-007). | prueba |

### Firma y descifrado para `authorization`

| ID | Requisito | Justificación | Verificación |
|---|---|---|---|
| FR-021 | Cuando `authorization` pida firmar un contenido con un algoritmo de BR-001, el gestor de claves deberá firmarlo con la clave activa de ese algoritmo y devolver un JWS cuya cabecera incluya `alg` y el `kid` de esa clave. | El verificador elige la clave por su `kid`. | prueba |
| FR-022 | Si `authorization` pide firmar con un algoritmo que no está en BR-001, entonces el gestor de claves deberá rechazar la solicitud. | `none` no es una firma: si `authorization` no firma, no llama al gestor (BR-011). | prueba |
| FR-023 | Cuando `authorization` pida descifrar un JWE cuyo `kid` corresponda a una clave de cifrado siguiente, activa o retirada y cuyos `alg` y `enc` estén en BR-002, el gestor de claves deberá descifrarlo y devolver su contenido. | Un cliente puede cifrar con cualquier clave publicada (BR-013). | prueba |
| FR-024 | Si el JWE que pide descifrar `authorization` indica un `kid` desconocido, expirado, revocado o descartado, un `alg` o `enc` fuera de BR-002, o no se puede descifrar, entonces el gestor de claves deberá rechazar la solicitud. | No se descifra con claves no vigentes. | prueba |
| FR-025 | Si el JWE que pide descifrar `authorization` no incluye `kid`, entonces el gestor de claves deberá rechazar la solicitud. | El `kid` es opcional en un JWE (RFC 7516, sección 4.1.6), pero el Identity Provider lo exige para elegir la clave de forma determinista (BR-013; respuesta a OQ-008). | prueba |

### Publicación

| ID | Requisito | Justificación | Verificación |
|---|---|---|---|
| FR-026 | Cuando un verificador pida el JWKS, el gestor de claves deberá devolver la parte pública de cada clave siguiente, activa y retirada, de firma y de cifrado, con `kid`, `kty`, `use`, `alg` y, en las claves de curva elíptica, `crv`. | RFC 7517; OpenID Connect Discovery 1.0, sección 3. | prueba |
| FR-027 | Cuando el gestor de claves devuelva el JWKS, deberá incluir la cabecera `Cache-Control` con `max-age=3600`. | BR-012. | prueba |
| FR-028 | Cuando un verificador pida `/.well-known/openid-configuration`, el gestor de claves deberá devolver el documento de descubrimiento con `jwks_uri`; `id_token_signing_alg_values_supported` y `token_endpoint_auth_signing_alg_values_supported` con RS256, ES256 y EdDSA; `userinfo_signing_alg_values_supported` y `request_object_signing_alg_values_supported` con `none`, RS256, ES256 y EdDSA; los `*_encryption_alg_values_supported` con RSA-OAEP y RSA-OAEP-256; y los `*_encryption_enc_values_supported` con A128CBC-HS256 y A256GCM. | OpenID Connect Discovery 1.0, sección 3; BR-001, BR-002, BR-011. | prueba |
| FR-029 | Cuando el gestor de claves devuelva el documento de descubrimiento, deberá incluir los campos que expone cada uno de los demás contextos del Identity Provider (por ejemplo, `issuer` y los endpoints de `authorization`, o `registration_endpoint` de `client-registry`). | Cada contexto es dueño de sus campos (respuesta a OQ-009). Si un contexto no los entrega: FR-038. | prueba |
| FR-038 | Si al componer el documento de descubrimiento un contexto no entrega sus campos, entonces el gestor de claves deberá usar los últimos campos que ese contexto entregó y, si nunca los entregó, responder con código 503. | No se publica un documento sin los campos de un contexto (respuesta a OQ-014). | prueba |

### Catálogo para `client-registry`

| ID | Requisito | Justificación | Verificación |
|---|---|---|---|
| FR-030 | Cuando `client-registry` consulte el catálogo de algoritmos, el gestor de claves deberá devolver: firma de ID token y de `private_key_jwt` RS256, ES256 y EdDSA; firma de userinfo y de request objects `none`, RS256, ES256 y EdDSA; cifrado `alg` RSA-OAEP y RSA-OAEP-256; cifrado `enc` A128CBC-HS256 y A256GCM. | Fuente única de algoritmos (resuelve OQ-003 y OQ-004 de `client-registry`). | prueba |

### Custodia

| ID | Requisito | Justificación | Verificación |
|---|---|---|---|
| FR-031 | Cuando el gestor de claves guarde el material privado de una clave, deberá cifrarlo con la clave maestra de la configuración del despliegue. | BR-009. | prueba e inspección |
| FR-032 | El gestor de claves no deberá devolver material privado por ninguna interfaz: JWKS, documento de descubrimiento, API de administración ni interfaces internas. | Las claves privadas solo se usan dentro del gestor. | prueba e inspección |
| FR-033 | Si al arrancar falta la clave maestra o esta no descifra el material privado guardado, entonces el gestor de claves deberá arrancar, servir el JWKS y el documento de descubrimiento con las claves públicas guardadas, rechazar las solicitudes de firma y de descifrado, y no generar, activar ni rotar claves. | Sin clave maestra no se puede usar ni guardar material privado (FR-031); respuesta a OQ-010. | prueba |

### Administración y auditoría

| ID | Requisito | Justificación | Verificación |
|---|---|---|---|
| FR-034 | Cuando el administrador consulte las claves, el gestor de claves deberá devolver, por cada clave, su `kid`, `alg`, `use`, estado y las fechas de generación, publicación, activación, retirada y expiración, revocación o descarte que tenga, sin material privado. | Supervisión del ciclo de vida. | prueba |
| FR-035 | Cuando el administrador consulte los eventos de auditoría, el gestor de claves deberá devolverlos con su tipo, `kid`, `alg`, fecha y actor. | Trazabilidad. | prueba |
| FR-036 | Si una solicitud a la API de administración no está autenticada, entonces el gestor de claves deberá responder con código 401 y el error `unauthenticated`; si la hace alguien autenticado por `identity-and-accounts` que no es administrador, con código 403 y el error `forbidden`. En ambos casos, sin cambiar ninguna clave. El administrador sin `mfa` se rige por FR-039. | Solo el administrador opera las claves (BR-014; respuesta a OQ-007). | prueba |
| FR-039 | Si el access token es válido y su cuenta es administradora activa, pero su `acr` no es `mfa`, entonces el gestor de claves deberá responder con código 401 y el error `insufficient_user_authentication`, también en `WWW-Authenticate` con `acr_values="mfa"`, sin ejecutar la operación. | BR-014; RFC 9470, sección 3; FR-095 de `identity-and-accounts` (Usuario, 2026-12-03). Desviación provisional en la entrega: ver sección 16 (Usuario, 2026-12-09). | prueba |
| FR-037 | Cuando ocurra una generación, publicación, activación, retirada, expiración, revocación o descarte de una clave, un fallo de rotación o una deshabilitación por límite, el gestor de claves deberá guardar un evento de auditoría con el tipo, el `kid`, el `alg`, la fecha y el actor (el programador de rotación o el administrador). | Trazabilidad del ciclo de vida (BR-010). | prueba |

### Firma, metadatos y eventos para `audit-and-security`

| ID | Requisito | Justificación | Verificación |
|---|---|---|---|
| FR-040 | Cuando `audit-and-security` pida firmar un SET, el gestor de claves deberá firmarlo con la clave activa de RS256 y devolver un JWS cuya cabecera incluya `alg`, el `kid` de esa clave y el `typ` `secevent+jwt` que pide `audit-and-security`. | BR-015; FR-049 y BR-014 de `audit-and-security` (Usuario, 2026-12-07 (SPEC de audit-and-security v0.2.0)); RFC 8417, sección 2.3; Usuario, 2026-12-08 (cabecera `typ`). | prueba |
| FR-041 | Cuando un verificador pida `/.well-known/ssf-configuration`, el gestor de claves deberá devolver los metadatos del transmisor SSF que aporta `audit-and-security`, con el mismo criterio de FR-029: cada contexto es dueño de sus campos. Si `audit-and-security` no los entrega, deberá usar los últimos metadatos que entregó y, si nunca los entregó, responder con código 503, como en FR-038. | BR-015; FR-036 de `audit-and-security` (Usuario, 2026-12-07 (SPEC de audit-and-security v0.2.0)); OpenID Shared Signals Framework 1.0; Usuario, 2026-12-08 (respuesta a OQ-016). | prueba |
| FR-042 | Cuando el gestor de claves guarde un evento de auditoría de revocación de una clave, de fallo de rotación o de deshabilitación por límite, deberá publicarlo en el `EventBus` con Transactional Outbox, en la misma transacción que la auditoría local y con un identificador del evento de origen único. | BR-016; BR-001, BR-002 y FR-013 de `audit-and-security` (Usuario, 2026-12-07 (SPEC de audit-and-security v0.2.0)); [ADR-004](../../../adr/ADR-004-use-transactional-outbox-with-in-process-relay-for-guaranteed-integration.md) (Aceptado). | prueba |
| FR-043 | El gestor de claves deberá incluir en todas sus respuestas HTTP las cabeceras de seguridad comunes de FR-030 a FR-035 de `audit-and-security`. | BR-017; BR-010 de `audit-and-security` (Usuario, 2026-12-07 (SPEC de audit-and-security v0.2.0)). FR-027 (`Cache-Control: max-age=3600` del JWKS) no cambia: el JWKS no contiene tokens, códigos ni datos personales (Usuario, 2026-12-08). | prueba |

## 11. Reglas de negocio y flujos

### Reglas de negocio

| ID | Regla | Aplica a | Fuente |
|---|---|---|---|
| BR-001 | Algoritmos de firma admitidos: RS256, ES256 y EdDSA (Ed25519). Son los mismos para el ID token y para `private_key_jwt` (BR-014 de `client-registry`). | FR-001, FR-021, FR-022, FR-028, FR-030 | Usuario, 2026-11-24 |
| BR-002 | Algoritmos de cifrado admitidos: `alg` RSA-OAEP y RSA-OAEP-256; `enc` A128CBC-HS256 y A256GCM. Resuelve la OQ-003 de `client-registry`. | FR-002, FR-023, FR-024, FR-028, FR-030 | Usuario, 2026-11-24 |
| BR-003 | Tamaños y curvas: RSA de 2048 bits (firma y cifrado), P-256 para ES256, Ed25519 para EdDSA. | FR-004 | Usuario, 2026-11-24 |
| BR-004 | Hay exactamente una clave activa por algoritmo, de firma y de cifrado. Se firma con la clave activa del algoritmo que pida `authorization`. | FR-001, FR-002, FR-003, FR-021 | Usuario, 2026-11-24 |
| BR-005 | Rotación normal: cada clave activa rota al cumplir 90 días como activa; la clave siguiente se publica 24 horas antes de activarse. Aplica a la rotación automática y a la manual. | FR-006, FR-007, FR-015 | Usuario, 2026-11-24 |
| BR-006 | Una clave retirada, de firma o de cifrado, sigue publicada (y, si es de cifrado, descifrando) durante la vida máxima de token (15 minutos, BR-008 de `authorization`) más 24 horas. | FR-008, FR-009, FR-010 | Usuario, 2026-11-24 (OQ-001) |
| BR-007 | Si la rotación automática falla, se reintenta con espera exponencial (de 1 minuto a 1 hora como máximo) y la clave actual sigue firmando, como máximo hasta cumplir 97 días como activa (90 + 7). Si después se completa la rotación, la clave nueva se activa de inmediato. | FR-011, FR-012, FR-013, FR-014 | Usuario, 2026-11-24 |
| BR-008 | Revocación por compromiso: la clave sale del JWKS de inmediato y su material privado se destruye. Si era la activa, se descarta también la clave siguiente de su algoritmo y se genera una clave nueva que se activa sin pre-publicación. | FR-017, FR-018, FR-019 | Usuario, 2026-11-24 |
| BR-009 | El material privado se guarda en Postgres, cifrado con una clave maestra fija que llega con la configuración del despliegue. La custodia en KMS o HSM externo es la propuesta PROP-001 y la rotación de la clave maestra es la PROP-002. | FR-031 | Usuario, 2026-11-24 |
| BR-010 | El material privado se destruye al expirar, revocar o descartar la clave. La parte pública, los metadatos de la clave y los eventos de auditoría se conservan indefinidamente. | FR-009, FR-017, FR-018, FR-019, FR-037 | Usuario, 2026-11-24 |
| BR-011 | `none` se admite solo para la firma de userinfo y de request objects, nunca para el ID token ni para `private_key_jwt`. | FR-022, FR-028, FR-030 | Usuario, 2026-11-23 (OQ-004 de `client-registry`) |
| BR-012 | Los verificadores pueden cachear el JWKS como máximo 1 hora. | FR-027 | Usuario, 2026-11-24 |
| BR-013 | Las claves de cifrado del Identity Provider tienen el mismo ciclo de vida que las de firma (rotación de 90 días, pre-publicación de 24 horas, retirada, revocación). Los clientes cifran los request objects con ellas, y todo JWE debe indicar su `kid`. | FR-002, FR-010, FR-023, FR-025 | Usuario, 2026-11-24 |
| BR-014 | La API de administración rechaza con un cuerpo JSON `{error, error_description}` y estos códigos y errores, comunes con la API de administración de `client-registry` (BR-022 de ese contexto): 401 `unauthenticated` o, si un administrador se autenticó sin `mfa`, 401 `insufficient_user_authentication` (RFC 9470); 403 `forbidden`; 400 `unsupported_algorithm`; 404 `not_found`; 409 `rotation_in_progress` o `key_not_revocable`. | FR-016, FR-020, FR-036, FR-039 | Usuario, 2026-11-24 (OQ-007, OQ-015); Usuario, 2026-12-03 |
| BR-015 | `audit-and-security` pide la firma de sus SETs con RS256 y aporta los metadatos del transmisor SSF, que el gestor de claves publica en `/.well-known/ssf-configuration` junto con el documento de descubrimiento, con el mismo criterio de FR-029 y, si no los entrega, el de FR-038. | FR-040, FR-041 | Usuario, 2026-12-07 (SPEC de audit-and-security v0.2.0); BR-014 y FR-036 de `audit-and-security`; Usuario, 2026-12-08 (OQ-016) |
| BR-016 | Los eventos de auditoría de revocación de una clave, de fallo de rotación y de deshabilitación por límite se publican además en el `EventBus` con Transactional Outbox ([ADR-004](../../../adr/ADR-004-use-transactional-outbox-with-in-process-relay-for-guaranteed-integration.md), Aceptado): se guardan en el esquema propio en la misma transacción que la auditoría local, con un identificador del evento de origen único, y se entregan al menos una vez. La auditoría local sigue siendo la fuente de verdad. | FR-042 | Usuario, 2026-12-07 (SPEC de audit-and-security v0.2.0); BR-001 y BR-002 de `audit-and-security` |
| BR-017 | Todas las respuestas HTTP del gestor de claves incluyen las cabeceras de seguridad comunes de BR-010 de `audit-and-security`. | FR-043 | Usuario, 2026-12-07 (SPEC de audit-and-security v0.2.0); BR-010 de `audit-and-security` |

### Flujos

**Ciclo de vida de una clave.**

```mermaid
stateDiagram-v2
	[*] --> Siguiente: FR-006 (faltan 24 h) / FR-015 (rotación manual)
	[*] --> Activa: FR-003 (primer arranque) / FR-017 (clave nueva tras revocación)
	Siguiente --> Activa: FR-007 (90 días de la anterior y 24 h publicada) / FR-015, FR-019 (24 h publicada)
	Siguiente --> Descartada: FR-017 (se revoca la activa)
	Siguiente --> Revocada: FR-019 (se genera otra siguiente)
	Activa --> Retirada: FR-007 (rotación) / FR-012 (97 días sin rotar)
	Activa --> Revocada: FR-017
	Retirada --> Expirada: FR-009 (vida máx. de token + 24 h)
	Retirada --> Revocada: FR-018
	Expirada --> [*]
	Revocada --> [*]
	Descartada --> [*]
```

| Estado | ¿En el JWKS? | ¿Firma? | ¿Descifra? (cifrado) | ¿Material privado? |
|---|---|---|---|---|
| Siguiente | Sí | No | Sí (FR-023) | Sí |
| Activa | Sí | Sí | Sí | Sí |
| Retirada | Sí | No | Sí | Sí |
| Expirada | No | No | No | Destruido |
| Revocada | No | No | No | Destruido |
| Descartada | No | No | No | Destruido |

**Rotación automática de un algoritmo.**

```mermaid
sequenceDiagram
	participant P as Programador de rotación
	participant G as Gestor de claves
	participant V as Verificador (caché 1 h)
	Note over G: Clave A activa (día 0)
	P->>G: Día 89: faltan 24 h (FR-006)
	G->>G: Genera clave B (siguiente), la publica
	V->>G: Refresca JWKS: conoce A y B
	P->>G: Día 90 (FR-007)
	G->>G: B pasa a activa, A pasa a retirada
	Note over V: Tokens con kid B se verifican (B ya en caché)
	P->>G: Vida máx. de token + 24 h después (FR-009)
	G->>G: A expira: sale del JWKS, material privado destruido
	alt La rotación falla (FR-011)
		G->>G: A sigue activa, evento de fallo, reintentos (1 min … 1 h)
		G->>G: Día 97 sin rotar: A pasa a retirada (FR-012), firma rechazada (FR-013)
		G->>G: Rotación completada: la clave nueva se activa de inmediato (FR-014)
	end
```

**Revocación por compromiso de la clave activa.**

```mermaid
flowchart TD
	A[Administrador revoca la clave activa X] --> B[X sale del JWKS y se destruye su material privado]
	B --> C{¿Hay clave siguiente del mismo algoritmo?}
	C -->|Sí| D[Se descarta: sale del JWKS]
	C -->|No| E[Se genera clave nueva]
	D --> E
	E --> F[La clave nueva se activa de inmediato]
	F --> G[Eventos de auditoría: revocación, descarte, generación, activación]
```

### Matriz CRUD

| Entidad | Administrador | Programador de rotación | `authorization` | `client-registry` | Verificador |
|---|---|---|---|---|---|
| Clave (parte pública y metadatos) | R; U (rotar, revocar) | C, U (activar, retirar, expirar) | — | — | R (vía JWKS) |
| Material privado | — | C, D | Uso (firmar, descifrar), sin lectura | — | — |
| Catálogo de algoritmos | — | — | — | R | R (vía descubrimiento) |
| Evento de auditoría | R | C | — | — | — |

## 12. Datos

| Entidad | Campo | Tipo | Obligatorio | Validación | Notas |
|---|---|---|---|---|---|
| Clave | `kid` | texto | sí | único entre todas las claves generadas (FR-005) | El formato no está definido. |
| Clave | `alg` | texto | sí | uno de BR-001 o BR-002 | |
| Clave | `use` | `sig` \| `enc` | sí | `sig` para BR-001, `enc` para BR-002 | |
| Clave | `kty` / `crv` | texto | sí / según tipo | `RSA`; `EC` con `P-256`; `OKP` con `Ed25519` (FR-004) | |
| Clave | parte pública | JWK | sí | RFC 7517 | Se conserva indefinidamente (BR-010). |
| Clave | material privado | bytes cifrados | mientras no esté expirada, revocada ni descartada | cifrado con la clave maestra (FR-031) | Se destruye según BR-010. |
| Clave | estado | siguiente \| activa \| retirada \| expirada \| revocada \| descartada | sí | transiciones de la sección 11 | |
| Clave | fechas de generación, publicación, activación, retirada, expiración, revocación y descarte | fecha y hora UTC | según el estado | coherentes con las transiciones | |
| Evento de auditoría | tipo | generación \| publicación \| activación \| retirada \| expiración \| revocación \| descarte \| fallo de rotación \| deshabilitación por límite | sí | | Inmutable. |
| Evento de auditoría | `kid`, `alg` | texto | sí | | |
| Evento de auditoría | fecha | fecha y hora UTC | sí | | |
| Evento de auditoría | actor | programador de rotación \| identificador del administrador | sí | | |
| Configuración | clave maestra | secreto del despliegue | sí | | Fija en el MVP (BR-009). Si falta o no descifra: FR-033. |

- **Retención y privacidad:** no hay datos personales, salvo el identificador del administrador en los eventos. El material privado se destruye al expirar, revocar o descartar la clave; la parte pública, los metadatos y los eventos se conservan indefinidamente (BR-010).

## 13. Casos límite y manejo de errores

| Categoría | Caso | Comportamiento esperado | Requisito |
|---|---|---|---|
| Nulo / vacío | Primer arranque, sin claves | Genera y activa una clave por algoritmo, sin pre-publicación | FR-003 |
| Nulo / vacío | JWE sin `kid` | Se rechaza | FR-025 |
| Nulo / vacío | Falta la clave maestra al arrancar, o no descifra | Arranca, publica el JWKS y el descubrimiento, rechaza firmas y descifrados, no genera ni rota claves | FR-033 |
| Duplicados / idempotencia | Rotación manual con una clave siguiente ya publicada | Se rechaza con 409 sin cambios | FR-016 |
| Duplicados / idempotencia | Revocar una clave ya revocada, expirada o descartada | Se rechaza con 409 sin cambios | FR-020 |
| Duplicados / idempotencia | Se revoca una clave siguiente | Se publica otra clave siguiente de inmediato | FR-019 |
| Duplicados / idempotencia | `kid` generado que coincide con uno anterior | No ocurre: el `kid` es único | FR-005 |
| Concurrencia | Varias instancias del Identity Provider ejecutan la rotación a la vez | Sigue habiendo exactamente una clave activa y, como mucho, una siguiente por algoritmo | FR-001, FR-002, NFR-007 |
| Concurrencia | Una firma se pide justo mientras la clave rota | Se firma con la clave activa en ese instante; el `kid` del JWS es el de la clave que firmó | FR-021 |
| Concurrencia | Un verificador con el JWKS en caché recibe un token firmado con la clave recién activada | Lo verifica: la clave estuvo publicada 24 horas antes y la caché dura 1 hora | FR-006, FR-007, FR-027, NFR-006 |
| Permisos / visibilidad | Solicitud a la API de administración sin autenticar, o de alguien que no es administrador | 401 o 403, sin cambios | FR-036 |
| Permisos / visibilidad | Administrador autenticado con un token sin `mfa` | 401 `insufficient_user_authentication`, sin ejecutar la operación | FR-039 |
| Permisos / visibilidad | Revocar un `kid` inexistente, o rotar un algoritmo no admitido | 404 o 400, sin cambios | FR-020 |
| Permisos / visibilidad | Alguien pide el material privado | Ninguna interfaz lo devuelve | FR-032 |
| Límites | La clave activa cumple 97 días sin rotar | Pasa a retirada; se rechaza la firma con ese algoritmo hasta que la rotación se completa y la clave nueva se activa de inmediato | FR-012, FR-013, FR-014 |
| Límites | Firma con un algoritmo fuera de BR-001 (incluido `none`) | Se rechaza | FR-022 |
| Límites | JWE con `alg` o `enc` fuera de BR-002, o `kid` no vigente | Se rechaza | FR-024 |
| Límites | Token firmado con una clave revocada | Deja de verificarse cuando el verificador refresca el JWKS (como máximo 1 hora) | FR-017, FR-027 |
| Fallo externo | Postgres no responde durante una rotación | La clave actual sigue activa, se guarda el evento y se reintenta con espera exponencial (1 minuto a 1 hora) | FR-011 |
| Fallo externo | Un contexto no entrega sus campos al componer el documento de descubrimiento | Se usan los últimos campos que entregó; si nunca los entregó, 503 | FR-038 |
| Fallo externo | `audit-and-security` pide firmar un SET sin clave activa de RS256 o sin clave maestra | Se rechaza la solicitud de firma, como cualquier otra (FR-013, FR-033) | FR-040 |
| Fallo externo | `audit-and-security` no entrega los metadatos del transmisor SSF | Se usan los últimos metadatos que entregó; si nunca los entregó, 503 | FR-041 |
| Fallo externo | El proceso termina después de confirmar la transacción y antes de entregar el evento a `audit-and-security` | El evento queda en el outbox del esquema propio y se entrega después, al menos una vez | FR-042 |

## 14. Requisitos no funcionales

| ID | Categoría | Requisito | Medida / umbral | Verificación |
|---|---|---|---|---|
| NFR-001 | seguridad | El gestor de claves no deberá guardar, registrar ni devolver material privado en claro. | 0 claves privadas en claro en Postgres, en los registros (logs) y en las respuestas | inspección y prueba |
| NFR-002 | seguridad | El gestor de claves deberá servir el JWKS, el documento de descubrimiento y la API de administración solo por TLS. | 0 respuestas por conexiones sin TLS | prueba |
| NFR-003 | rendimiento | El gestor de claves deberá firmar y servir el JWKS con la latencia indicada. | p95 ≤ 50 ms con una carga sostenida de 100 solicitudes por segundo, para la firma y para el JWKS por separado | prueba |
| NFR-004 | disponibilidad | El JWKS y el documento de descubrimiento deberán estar disponibles para los verificadores. | ≥ 99,9 % de disponibilidad mensual | análisis |
| NFR-005 | cumplimiento | El gestor de claves deberá pasar las pruebas de conformidad de la OpenID Foundation sobre firma, JWKS y descubrimiento. | 100 % de las pruebas de los planes de OpenID Connect «Basic OP» y «Config OP» | prueba |
| NFR-006 | fiabilidad | Una rotación normal no deberá hacer que un token válido deje de verificarse en un verificador que cachea el JWKS durante 1 hora. | 0 fallos de verificación en pruebas de rotación automática y manual | prueba |
| NFR-007 | fiabilidad | Con varias instancias del Identity Provider en ejecución, el gestor de claves deberá mantener exactamente una clave activa y, como mucho, una clave siguiente por algoritmo. | 0 algoritmos con 2 o más claves activas o siguientes en pruebas con 2 o más instancias concurrentes | prueba |
| NFR-008 | fiabilidad | El gestor de claves deberá rotar cada clave activa al cumplir 90 días como activa cuando no haya fallos de rotación. | 100 % de las claves rotadas a los 90 días, según la auditoría | prueba y análisis |

## 15. Interfaces externas y recursos

| Interfaz / recurso | Propósito | Enlace / contrato |
|---|---|---|
| JWKS (`jwks_uri`) | Publicar las claves públicas del Identity Provider | [RFC 7517](https://www.rfc-editor.org/rfc/rfc7517), FR-026, FR-027 |
| `/.well-known/openid-configuration` | Documento de descubrimiento | [OpenID Connect Discovery 1.0](https://openid.net/specs/openid-connect-discovery-1_0.html), FR-028, FR-029 |
| Interfaz interna de firma y descifrado | Uso por `authorization` | FR-021 a FR-025 |
| Interfaz interna del catálogo | Uso por `client-registry` | FR-030 |
| API de administración | Consultar, rotar y revocar | FR-015 a FR-020, FR-034 a FR-036, FR-039 |
| Algoritmos JWS y JWE | Firma y cifrado | [RFC 7515](https://www.rfc-editor.org/rfc/rfc7515), [RFC 7516](https://www.rfc-editor.org/rfc/rfc7516), [RFC 7518](https://www.rfc-editor.org/rfc/rfc7518), [RFC 8037](https://www.rfc-editor.org/rfc/rfc8037) |
| Suite de conformidad | Medir NFR-005 | [OpenID Foundation Conformance Suite](https://openid.net/certification/), planes «Basic OP» y «Config OP» |
| Firma de SETs para `audit-and-security` | Firmar con RS256 los Security Event Tokens | FR-040; FR-049 de [audit-and-security](../audit-and-security/SPEC.md); [RFC 8417](https://www.rfc-editor.org/rfc/rfc8417) |
| `/.well-known/ssf-configuration` | Publicar los metadatos del transmisor SSF que aporta `audit-and-security` | FR-041; FR-036 de `audit-and-security`; [OpenID Shared Signals Framework 1.0](https://openid.net/specs/openid-sharedsignals-framework-1_0.html) |
| `EventBus` (salida, Transactional Outbox) | Eventos de seguridad para `audit-and-security` | FR-042; [ADR-004](../../../adr/ADR-004-use-transactional-outbox-with-in-process-relay-for-guaranteed-integration.md) (Aceptado); BR-001 de `audit-and-security` |
| Cabeceras de seguridad comunes | Cabeceras de toda respuesta HTTP | FR-043; FR-030 a FR-035 de `audit-and-security` |

## 16. Consideraciones de entrega

- **Migración:** hoy `client-registry` tiene su propia política de algoritmos (en el código, `AlgorithmPolicy`). Cuando este contexto exista, `client-registry` deberá consultar el catálogo de FR-030 en lugar de la suya. Ver la versión 0.4.0 de su [SPEC](../client-registry/SPEC.md).
- **Despliegue:** la clave maestra llega con la configuración del despliegue. En el primer arranque se genera una clave por algoritmo (FR-003).
- **Dependencia de arquitectura:** FR-042 depende de [ADR-004](../../../adr/ADR-004-use-transactional-outbox-with-in-process-relay-for-guaranteed-integration.md) (Aceptado).
- **Desviación provisional de FR-039 (autenticación de la API de administración):** hasta que exista `identity-and-accounts`, la API de administración se autentica con un token estático de administración configurado en el despliegue (el mismo mecanismo que la API de administración de `client-registry`), sin `acr` ni MFA real. Mientras dure, el gestor de claves no responde 401 `insufficient_user_authentication` ni 403 `forbidden`; FR-036 se cumple solo en su parte de 401 `unauthenticated`. Al existir `identity-and-accounts`, FR-036 y FR-039 se aplican íntegros (Usuario, 2026-12-09).
- **Reversión:** como las claves y los eventos se conservan y los `kid` no se reutilizan, revertir una versión no pierde claves. Una clave cuyo material privado ya se destruyó no se puede recuperar.

## 17. Preguntas abiertas

| ID | Pregunta | Responsable | Bloquea | Estado | Respuesta |
|---|---|---|---|---|---|
| OQ-001 | ¿Cuál es la vida máxima de los tokens que firma el Identity Provider? | Usuario / `authorization` | FR-009, FR-010, US-006 | respondida (2026-11-24) | 15 minutos: el access token y el ID token viven 15 minutos y el refresh token es opaco (BR-004, BR-005, BR-006 y BR-008 de `authorization`). Aplicado en BR-006, FR-009, FR-010 y el glosario; US-006 pasa a `ready`. |
| OQ-002 | ¿Durante cuánto tiempo sigue descifrando una clave de cifrado retirada, y sigue publicada en el JWKS mientras tanto? | Usuario | FR-010, FR-026 (claves de cifrado retiradas), US-006 | respondida (2026-11-24) | Igual que las de firma: publicada y descifrando durante la vida máxima de token + 24 h. Aplicado en FR-010, FR-026 y BR-006. |
| OQ-003 | ¿Con qué frecuencia se reintenta una rotación automática fallida? | Usuario | FR-011, US-007 | respondida (2026-11-24) | Espera exponencial, de 1 minuto a 1 hora como máximo entre intentos. Aplicado en FR-011 y BR-007. |
| OQ-004 | Si un algoritmo quedó sin clave activa (FR-012), al completarse por fin la rotación, ¿la clave nueva firma de inmediato o espera la pre-publicación de 24 horas? | Usuario | FR-014, US-007 | respondida (2026-11-24) | De inmediato, sin pre-publicación. Aplicado en FR-014 y BR-007. |
| OQ-005 | Si el administrador pide rotar un algoritmo con una rotación en curso (ya hay clave siguiente), ¿se rechaza, se ignora o se reemplaza la clave siguiente? | Usuario | FR-016, US-008 | respondida (2026-11-24) | Se rechaza (409). Aplicado en FR-016. |
| OQ-006 | Si el administrador revoca una clave siguiente, ¿se genera de inmediato otra siguiente o la rotación pendiente sigue el camino de fallo (FR-011)? | Usuario | FR-019, US-009 | respondida (2026-11-24) | Se genera y publica otra clave siguiente de inmediato. Aplicado en FR-019. |
| OQ-007 | ¿Qué código y error devuelve la API de administración al rechazar una solicitud (no autenticada, algoritmo no admitido, `kid` inexistente o no revocable)? | Usuario | FR-020, FR-036, US-008, US-009, US-010 | respondida (2026-11-24) | 401, 403, 404, 409 y 400, con cuerpo JSON `error` / `error_description`. Aplicado en BR-014, FR-016, FR-020 y FR-036. Los valores exactos de `error` son la OQ-015. |
| OQ-008 | ¿Qué hace el gestor con un JWE sin `kid`: lo rechaza o prueba las claves de cifrado vigentes del `alg` indicado? | Usuario | FR-025, US-005 | respondida (2026-11-24) | Se rechaza. Aplicado en FR-025 y BR-013. |
| OQ-009 | ¿Qué campos del documento de descubrimiento aporta cada contexto (`issuer`, endpoints, `scopes_supported`, `grant_types_supported`, `registration_endpoint`…) y cómo se los entrega al gestor de claves? | Usuario / `authorization` / `client-registry` | FR-029, US-003 | respondida (2026-11-24) | Cada contexto aporta sus campos y el gestor de claves los compone. Aplicado en FR-029. |
| OQ-010 | Si al arrancar falta la clave maestra o no descifra el material guardado, ¿el Identity Provider no arranca, o arranca sin firmar? | Usuario | FR-033, US-012 | respondida (2026-11-24) | Arranca sin firmar. Aplicado en FR-033. |
| OQ-011 | ¿Qué latencia (por ejemplo, p95) y bajo qué carga deben cumplir la firma, el descifrado y el JWKS? | Usuario | NFR-003, US-014 | respondida (2026-11-24) | p95 ≤ 50 ms a 100 solicitudes/s para la firma y el JWKS. Aplicado en NFR-003. |
| OQ-012 | ¿Qué disponibilidad deben tener el JWKS y el documento de descubrimiento? | Usuario | NFR-004, US-014 | respondida (2026-11-24) | 99,9 % mensual. Aplicado en NFR-004. |
| OQ-013 | ¿Qué plan de prueba de la suite de conformidad de la OpenID Foundation se usa? (Relacionada con la OQ-019 de `client-registry`.) | Usuario | NFR-005, US-014 | respondida (2026-11-24) | Planes «Basic OP» y «Config OP». Aplicado en NFR-005. |
| OQ-014 | Si al componer el documento de descubrimiento un contexto no entrega sus campos, ¿se responde con error, se omiten esos campos o se usa la última versión conocida? | Usuario | Caso límite de FR-029 | respondida (2026-11-24) | Se usa la última versión conocida de los campos de ese contexto; si nunca los entregó, 503. Aplicado en FR-038. |
| OQ-015 | ¿Qué valores exactos lleva el campo `error` en cada rechazo de la API de administración (BR-014)? | Usuario | Valor exacto de `error` en FR-016, FR-020 y FR-036 | respondida (2026-11-24) | Alineado con la OQ-026 de `client-registry`: `unauthenticated`, `forbidden`, `unsupported_algorithm`, `not_found`, `rotation_in_progress`, `key_not_revocable`. Aplicado en BR-014, FR-016, FR-020 y FR-036. |
| OQ-016 | Si al servir `/.well-known/ssf-configuration` `audit-and-security` no entrega sus metadatos del transmisor SSF, ¿se aplica el mismo criterio de FR-038 (últimos metadatos entregados y, si nunca los entregó, 503) u otro? | Usuario / `audit-and-security` | FR-041 (caso sin metadatos), US-015 | respondida (2026-12-08) | Mismo criterio que FR-038: últimos metadatos entregados y, si nunca los entregó, 503. Aplicado en FR-041 y BR-015. |

## 18. Trazabilidad

### Requisitos → historias de usuario

| Requisito | Historias | Estado |
|---|---|---|
| FR-001, FR-002, FR-003, FR-004, FR-005 | [US-001](user-stories/US-001-key-inventory-and-bootstrap.md) | cubierto |
| FR-026, FR-027 | [US-002](user-stories/US-002-publish-jwks.md) | cubierto |
| FR-028, FR-029, FR-038 | [US-003](user-stories/US-003-publish-discovery-document.md) | cubierto |
| FR-021, FR-022 | [US-004](user-stories/US-004-sign-for-authorization.md) | cubierto |
| FR-023, FR-024, FR-025 | [US-005](user-stories/US-005-decrypt-request-objects.md) | cubierto |
| FR-006, FR-007, FR-008, FR-009, FR-010 | [US-006](user-stories/US-006-automatic-rotation.md) | cubierto |
| FR-011, FR-012, FR-013, FR-014 | [US-007](user-stories/US-007-rotation-failure-handling.md); FR-013 también en [US-004](user-stories/US-004-sign-for-authorization.md) | cubierto |
| FR-015, FR-016, FR-020 | [US-008](user-stories/US-008-admin-manual-rotation.md) | cubierto |
| FR-017, FR-018, FR-019, FR-020 | [US-009](user-stories/US-009-admin-compromise-revocation.md) | cubierto |
| FR-034, FR-035, FR-036 | [US-010](user-stories/US-010-admin-key-and-audit-queries.md) | cubierto |
| FR-030 | [US-011](user-stories/US-011-algorithm-catalog-for-client-registry.md) | cubierto |
| FR-031, FR-032, FR-033 | [US-012](user-stories/US-012-encrypted-private-key-custody.md) | cubierto |
| FR-037 | [US-013](user-stories/US-013-key-lifecycle-audit-trail.md) | cubierto |
| FR-039 | [US-008](user-stories/US-008-admin-manual-rotation.md), [US-009](user-stories/US-009-admin-compromise-revocation.md), [US-010](user-stories/US-010-admin-key-and-audit-queries.md) | cubierto |
| NFR-001, NFR-002 | [US-012](user-stories/US-012-encrypted-private-key-custody.md), [US-014](user-stories/US-014-quality-and-conformance.md) | cubierto |
| NFR-003, NFR-004, NFR-005 | [US-014](user-stories/US-014-quality-and-conformance.md) | cubierto |
| NFR-006, NFR-008 | [US-006](user-stories/US-006-automatic-rotation.md), [US-008](user-stories/US-008-admin-manual-rotation.md) | cubierto |
| NFR-007 | [US-001](user-stories/US-001-key-inventory-and-bootstrap.md), [US-006](user-stories/US-006-automatic-rotation.md) | cubierto |
| FR-040, FR-041, FR-042, FR-043, BR-015, BR-016, BR-017 | [US-015](user-stories/US-015-audit-and-security-integration.md) | cubierto |

### Índice de propuestas

| ID | Título | Estado |
|---|---|---|
| [PROP-001](proposals/PROP-001-external-kms-hsm-custody.md) | Custodia de claves privadas en KMS o HSM externo | propuesta |
| [PROP-002](proposals/PROP-002-master-key-rotation.md) | Rotación de la clave maestra | propuesta |

## 19. Registro de cambios

| Versión | Fecha | Cambio | Autor |
|---|---|---|---|
| 0.1.0 | 2026-11-23 | Cabecera inicial del SPEC | `briancastro-bc` |
| 0.2.0 | 2026-11-24 | Borrador completo a partir de la entrevista: 37 FR, 8 NFR, 13 BR, 13 OQ, 14 historias y 2 propuestas | Usuario y Claude |
| 0.3.0 | 2026-11-24 | División MVP / fuera de alcance aprobada. Respuestas a OQ-002…OQ-013; OQ-001 delegada a `authorization`. Modificados FR-010, FR-011, FR-014, FR-016, FR-019, FR-020, FR-025, FR-026, FR-029, FR-033, FR-036, BR-006, BR-007, BR-013, NFR-003, NFR-004 y NFR-005; añadidos BR-014, OQ-014 y OQ-015 | Usuario y Claude |
| 0.3.1 | 2026-11-24 | El usuario aprueba las 14 historias. US-001, US-002, US-004, US-005, US-007, US-011, US-012, US-013 y US-014 pasan a `ready`; US-003, US-006, US-008, US-009 y US-010 quedan aprobadas pero en `draft` hasta resolver OQ-014, OQ-001 y OQ-015 | Usuario y Claude |
| 0.4.0 | 2026-11-24 | Respuesta a OQ-014: añadido FR-038 y actualizada US-003, que pasa a `ready`. OQ-015 queda pendiente de la OQ-026 de `client-registry`; OQ-001 sigue delegada a `authorization` | Usuario y Claude |
| 0.5.0 | 2026-11-24 | Respuesta a OQ-015 (alineada con la OQ-026 de `client-registry`): valores de `error` en BR-014, FR-016, FR-020 y FR-036; US-008, US-009 y US-010 pasan a `ready` | Usuario y Claude |
| 0.6.0 | 2026-11-24 | Respuesta a OQ-001 desde `authorization` (BR-008 de ese contexto): vida máxima de token de 15 minutos. Modificados BR-006, el glosario y las dependencias; FR-009 y FR-010 desbloqueados; US-006 pasa a `ready` | Usuario y Claude |
| 0.7.0 | 2026-12-03 | RFC 9470 en la API de administración (Usuario, 2026-12-03; BR-021 de `identity-and-accounts`): añadido FR-039; modificados FR-036 y BR-014. US-008, US-009, US-010 pendientes de re-aprobación | Usuario y Claude |
| 0.7.1 | 2026-12-06 | El usuario aprueba de nuevo US-008, US-009 y US-010 (pasan a `ready`); en sus escenarios de RFC 9470, `acr_values="mfa"` va entre comillas como en FR-039 | Usuario y Claude |
| 0.8.0 | 2026-12-07 | Cambios exigidos por el SPEC de `audit-and-security` v0.2.0 (sección 16 de ese contexto; Usuario, 2026-12-07 (SPEC de audit-and-security v0.2.0)): añadidos FR-040 (firma RS256 de los SETs), FR-041 (metadatos del transmisor SSF en `/.well-known/ssf-configuration`, con el criterio de FR-029; caso sin metadatos bloqueado por la nueva OQ-016), FR-042 (publicación de los eventos de revocación de clave, fallo de rotación y deshabilitación por límite por el `EventBus` con Transactional Outbox, [ADR-004](../../../adr/ADR-004-use-transactional-outbox-with-in-process-relay-for-guaranteed-integration.md), Propuesto), FR-043 (cabeceras de seguridad comunes), BR-015 a BR-017 y OQ-016. `audit-and-security` añadido como actor y dependencia. Actualizados glosario, casos límite, interfaces, entrega y trazabilidad; añadida US-015 | Usuario y Claude |
| 0.8.1 | 2026-12-08 | Respuesta a OQ-016 (Usuario, 2026-12-08): FR-041 desbloqueado y modificado con el criterio de FR-038 (últimos metadatos entregados; 503 si nunca se entregaron); BR-015 aclarada. El usuario aprueba las inferencias de FR-040 (cabecera `typ` `secevent+jwt`) y FR-043 (el JWKS conserva `Cache-Control: max-age=3600`): fuente añadida, sin cambio de comportamiento. US-015 actualizada y pasa a `ready` | Usuario y Claude |
| 0.9.0 | 2026-12-09 | Aceptación de [ADR-004](../../../adr/ADR-004-use-transactional-outbox-with-in-process-relay-for-guaranteed-integration.md) (Usuario, 2026-12-09): donde el documento lo citaba como «Propuesto» pasa a «Aceptado» (glosario, dependencias, FR-042, BR-016, interfaces y entrega). Modificado FR-019: la clave siguiente de reemplazo se activa 24 horas después de publicada, sin esperar los 90 días de la activa (Usuario, 2026-12-09; se retira «lo que ocurra más tarde»); alineada la transición de la clave siguiente a activa del diagrama de ciclo de vida. Documentada la desviación provisional de FR-039 en la sección 16 (autenticación con token estático hasta `identity-and-accounts`, sin `acr`/MFA real) y referenciada desde FR-039. US-015 actualizada en la cita de ADR-004 | Usuario y Claude |
| 0.9.1 | 2027-01-01 | El usuario aprueba US-015, ya implementada (pasa a `ready`; Usuario, 2027-01-01). Sin cambios de comportamiento. | Usuario |
