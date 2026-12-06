# Identity Provider / OpenID Provider

| Campo | Valor |
| --- | --- |
| **Estado:** | Borrador (en construcción) |
| **Versión:** | 0.2.0 |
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

El stack tecnológico definido en la tabla a continuación únicamente hace parte del ámbito del ***identity-provider***. Cada aplicación o módulo perteneciente al proyecto general tiene definido su propio stack tecnológico (es decir, no hay stack global).

| Componente | Valor | Fuente |
| -------- | ---- | --- |
| Lenguaje de programación | Rust | ... |
| Manejador de paquetes | Cargo | ... |
| Object Relational Mapper (ORM) | SeaORM (Rust) | [Documentación](https://www.sea-ql.org/SeaORM/docs) |

## Contextos delimitados (Bounded Contexts)

| Contexto | Descripción | Fuente |
| -------- | ----------- | ------ |
| **Dynamic Client Registration** | Documentación asociada al registro dinámico de nuevos clientes para asociar al flujo de OAuth2.0 | `./client-registry` |
| **Identity and Accounts** | Identidad y cuentas de los usuarios (o resource owners), son la fuente y dueños de la información persistida en el ***resource-server*** | `./identity-and-accounts` |
| **Authentication** | Proceso de autenticación de usuarios finales | `./authentication` |
| **Authorization** | Proceso de autorización de clientes por medio de los usuarios finales | `./authorization` |
| **Consent and grants** | Proceso de consentimiento de usuarios y permisos | `./consent-and-grants/` |
| **Key Management** | Generación, custodia, rotación y publicación (JWKS y descubrimiento) de las claves del Identity Provider. Firma RS256, ES256 y EdDSA; cifrado RSA-OAEP y RSA-OAEP-256 | `./key-management` |

## Reglas generales de la aplicación

...

## Convenciones

...
