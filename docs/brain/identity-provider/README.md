# Identity Provider / OpenID Provider

| Campo | Valor |
| --- | --- |
| **Estado:** | Borrador (en construcción) |
| **Versión:** | 0.3.0 |
| **Responsable:** | `briancastro-bc` |

El ámbito actual define la documentación específica para el desarrollo de un servidor de autorización basado en el marco de trabajo OAuth2.0 y autenticación basada en el prótocolo OpenID Connect (IEFT RFC 6749 and 6750). Dicho servidor es propio y no consume un proveedor de autorización y autenticación externo.

> Referencias de estándar:
>
> - [OAuth2.0 Playground](https://www.oauth.com/playground/)
> - [RFC 6749: The OAuth 2.0 Authorization FrameworkOAuth2.0 RFC](https://www.rfc-editor.org/info/rfc6749)
> - [RFC 6750: The OAuth 2.0 Authorization Framework: Bearer Token Usage](https://www.rfc-editor.org/info/rfc6750/)

## Flujo del protocolo

```plain
 +--------+                               +---------------+
 |        |--(A)- Authorization Request ->|   Resource    |
 |        |                               |     Owner     |
 |        |<-(B)-- Authorization Grant ---|               |
 |        |                               +---------------+
 |        |
 |        |                               +---------------+
 |        |--(C)-- Authorization Grant -->| Authorization |
 | Client |                               |     Server    |
 |        |<-(D)----- Access Token -------|               |
 |        |                               +---------------+
 |        |
 |        |                               +---------------+
 |        |--(E)----- Access Token ------>|    Resource   |
 |        |                               |     Server    |
 |        |<-(F)--- Protected Resource ---|               |
 +--------+                               +---------------+
```

## Stack

El ***identity-provider*** adopta el stack backend transversal del ecosistema gobernado por las [ADR globales](../../adr/README.md). Sus decisiones propias (`IDP-ADR-NNN`) se registran en [`docs/adr/identity-provider/`](../../adr/identity-provider/README.md).

| Componente | Valor | Fuente |
| --- | --- | --- |
| Lenguaje de programación | Rust | [ADR-001](../../adr/ADR-001-use-rust-for-backend-services.md) |
| Manejador de paquetes | Cargo | [ADR-001](../../adr/ADR-001-use-rust-for-backend-services.md) |
| Base de datos | PostgreSQL LTS (esquemas `idp_<contexto>`) | [ADR-002](../../adr/ADR-002-use-shared-postgresql-with-schema-isolation-and-cqrs-evolution.md) |
| Object Relational Mapper (ORM) y migraciones | SeaORM (`sea-orm` + `sea-orm-migration`) | [ADR-003](../../adr/ADR-003-use-seaorm-in-rust-backend-services.md) · [Documentación](https://www.sea-ql.org/SeaORM/docs) |

## Contextos delimitados (Bounded Contexts)

| Contexto | Descripción | Esquema PostgreSQL (ADR-002) | Fuente |
| --- | --- | --- | --- |
| **Dynamic Client Registration** | Documentación asociada al registro dinámico de nuevos clientes para asociar al flujo de OAuth2.0 | `idp_client_registry` | `./client-registry` |
| **Identity and Accounts** | Identidad y cuentas de los usuarios (o resource owners), son la fuente y dueños de la información persistida en el ***resource-server*** | `idp_identity_and_accounts` | `./identity-and-accounts` |
| **Authentication** | Proceso de autenticación de usuarios finales | `idp_authentication` | `./authentication` |
| **Authorization** | Proceso de autorización de clientes por medio de los usuarios finales | `idp_authorization` | `./authorization` |
| **Consent and grants** | Proceso de consentimiento de usuarios y permisos | `idp_consent_and_grants` | `./consent-and-grants/` |
| **Key Management** | Generación, custodia, rotación y publicación (JWKS y descubrimiento) de las claves del Identity Provider. Firma RS256, ES256 y EdDSA; cifrado RSA-OAEP y RSA-OAEP-256 | `idp_key_management` | `./key-management` |
| **Audit and Security** | Copia central de los eventos de seguridad de los demás contextos con consulta unificada, detección de ataques con alertas, bloqueo global de IP, cabeceras HTTP de seguridad comunes y transmisor de señales CAEP y RISC (OpenID Shared Signals Framework) a los clientes | `idp_audit_and_security` | `./audit-and-security` |

## Reglas generales de la aplicación

- **Frontera estricta OAuth 2.0 / OpenID Connect**: el servicio opera exclusivamente como servidor de autorización y proveedor OIDC propietario de sus tablas dentro de los esquemas `idp_*`; ningún otro proyecto o contexto vecino puede declarar `FOREIGN KEY`, vistas compartidas ni consultas `JOIN` contra sus esquemas, integrándose únicamente mediante identificadores estándar (`sub`, `client_id`), puertos ACL o eventos en el `EventBus` ([ADR-002](../../adr/ADR-002-use-shared-postgresql-with-schema-isolation-and-cqrs-evolution.md)).
- **Confinamiento del ORM en infraestructura**: el uso de `sea_orm` y `sea-orm-migration` se restringe exclusivamente a la capa `infrastructure`, quedando prohibida su importación en `shared_kernel`, `domain` o `application` ([ADR-003](../../adr/ADR-003-use-seaorm-in-rust-backend-services.md)).
- **Separación CQRS-lite sin contención en lecturas**: las escrituras transaccionales y las consultas proyectadas a DTOs se separan en código; las lecturas y verificaciones sin mutación no deben adquirir bloqueos `SELECT ... FOR UPDATE` ([ADR-002](../../adr/ADR-002-use-shared-postgresql-with-schema-isolation-and-cqrs-evolution.md)).
- **Calidad y seguridad estática en Rust**: el código de producción prohíbe bloques `unsafe` y debe cumplir `rustfmt` y `clippy` sin advertencias ([ADR-001](../../adr/ADR-001-use-rust-for-backend-services.md)).
- **Pantallas en `identity-web`**: las pantallas de identidad las sirve [`identity-web`](../identity-web/README.md) en el mismo origen y este servicio las alimenta por API ([ADR-006](../../adr/ADR-006-serve-identity-ui-apart-from-the-oidc-engine-on-one-origin.md)). Mientras no se complete el paso, conviven con las pantallas HTML actuales.

## Convenciones

- **Aislamiento de persistencia por contexto**: cada *Bounded Context* emplea su esquema PostgreSQL `idp_<contexto_snake_case>` fuera de `public`, con rol SQL dedicado de privilegios mínimos, `search_path` restringido a su propio esquema y su propia tabla de control de migraciones gestionada con `sea-orm-migration` ([ADR-002](../../adr/ADR-002-use-shared-postgresql-with-schema-isolation-and-cqrs-evolution.md), [ADR-003](../../adr/ADR-003-use-seaorm-in-rust-backend-services.md)).

## Operación

Requisitos transversales del proceso, comunes a todos los contextos. Variables y procedimiento: [README de la aplicación](../../../apps/identity-provider/README.md).

| ID | Requisito | Verificación |
| --- | --- | --- |
| OP-001 | Si falta la base de datos o el servidor de correo, entonces el Identity Provider no deberá arrancar, salvo que el operador active de forma explícita el modo de desarrollo. | prueba |
| OP-002 | Cuando el proceso reciba la señal de terminación, el Identity Provider deberá dejar de aceptar conexiones, terminar las peticiones en curso durante un máximo de 20 segundos y detener después sus tareas periódicas durante un máximo de 5 segundos. | prueba |
| OP-003 | Mientras el proceso atienda peticiones, `GET /health/live` deberá responder 200 sin consultar dependencias. | prueba |
| OP-004 | Cuando se consulte `GET /health/ready`, el Identity Provider deberá responder 200 si la base de datos contesta en 2 segundos o menos, y 503 en otro caso, sin detallar la causa en la respuesta. | prueba |
| OP-005 | Si una conexión a la base de datos no exige TLS, entonces el Identity Provider no deberá arrancar, salvo en el modo de desarrollo. | prueba |
| OP-006 | El Identity Provider deberá emitir cada log como una línea JSON en la salida estándar, con instante, nivel, origen y mensaje, salvo que el operador elija el formato de texto. | prueba |
| OP-007 | Cuando responda una petición, el Identity Provider deberá registrar su método, la plantilla de la ruta, el estado y la duración, y devolver en `X-Request-Id` el identificador que llevan todos los logs de esa petición. | prueba |
| OP-008 | El Identity Provider deberá generar el identificador de la petición e ignorar el que envíe el cliente. | prueba |
| OP-009 | Los logs no deberán contener la ruta recibida, sus parámetros, la IP, secretos, tokens, códigos, cookies ni correos. | prueba e inspección |
