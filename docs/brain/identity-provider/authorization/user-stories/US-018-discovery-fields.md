# US-018 — Campos del documento de descubrimiento

| Campo | Valor |
|---|---|
| Estado | `ready` (aprobada el 2026-12-06) |
| SPEC | [SPEC.md](../SPEC.md) |
| Requisitos cubiertos | FR-108, BR-001, BR-002, BR-016, BR-024, BR-030 |
| Depende de | Ninguna |

## Historia

**Como** cliente
**quiero** que el documento de descubrimiento del Identity Provider anuncie los endpoints y capacidades reales del servidor de autorización
**para** configurar mi librería OpenID Connect de forma automática, sin valores escritos a mano.

## Contexto

`key-management` sirve el documento de descubrimiento (FR-029 de ese contexto); este contexto le entrega sus campos (FR-108). Los valores reflejan las decisiones del SPEC: solo `code` en la query (BR-001), PKCE solo `S256` (BR-002), ACR `pwd` y `mfa` (BR-016), `request` sí y `request_uri` no (BR-024), y subject type `public`.

## Criterios de aceptación

```gherkin
# language: es
Característica: Campos de descubrimiento

	Antecedentes:
		Dado el issuer "https://idp.yimall.co"

	@FR-108
	Escenario: Se entregan todos los campos de este contexto
		Cuando "key-management" arma el documento de descubrimiento
		Entonces recibe del servidor de autorización "issuer", "authorization_endpoint", "token_endpoint", "userinfo_endpoint", "revocation_endpoint", "introspection_endpoint", "end_session_endpoint", "scopes_supported", "response_types_supported", "response_modes_supported", "grant_types_supported", "code_challenge_methods_supported", "token_endpoint_auth_methods_supported", "revocation_endpoint_auth_methods_supported", "introspection_endpoint_auth_methods_supported", "subject_types_supported", "claims_supported", "claims_parameter_supported", "request_parameter_supported", "request_uri_parameter_supported", "acr_values_supported" y "prompt_values_supported"

	@FR-108 @BR-001 @BR-002 @BR-016 @BR-024
	Esquema del escenario: Valores fijados por el SPEC
		Cuando un cliente lee el documento de descubrimiento
		Entonces "<campo>" vale <valor>

		Ejemplos:
			| campo                            | valor            |
			| issuer                           | "https://idp.yimall.co" |
			| response_types_supported         | ["code"]         |
			| response_modes_supported         | ["query"]        |
			| code_challenge_methods_supported | ["S256"]         |
			| subject_types_supported          | ["public"]       |
			| claims_parameter_supported       | true             |
			| request_parameter_supported      | true             |
			| request_uri_parameter_supported  | false            |
			| acr_values_supported             | ["pwd", "mfa"]   |

	@FR-108 @BR-001
	Escenario: Grant types y métodos de autenticación anunciados
		Cuando un cliente lee el documento de descubrimiento
		Entonces "grant_types_supported" contiene "authorization_code", "refresh_token" y "client_credentials"
		Y "token_endpoint_auth_methods_supported" contiene "none", "client_secret_basic", "client_secret_post" y "private_key_jwt"

	@FR-108 @BR-030
	Escenario: Valores de prompt publicados
		Cuando un cliente lee el documento de descubrimiento
		Entonces "prompt_values_supported" contiene "none", "login", "consent", "select_account" y "create"
```

## Reglas de negocio aplicadas

- BR-001: `response_type=code` en la query; grant types admitidos.
- BR-002: PKCE solo con `S256`.
- BR-016: ACR `pwd` y `mfa`.
- BR-024: request objects solo por valor.
- BR-030: `create` es un valor admitido de `prompt`.

## Notas de UX/UI

N/A — es un documento JSON servido por `key-management`.

## Datos e interfaces

| Campo / endpoint / mensaje | Validación / formato | Notas |
|---|---|---|
| Campos de descubrimiento | lista de FR-108 | OpenID Connect Discovery 1.0, sección 3; RFC 8414 |
| Publicación | documento de descubrimiento servido por `key-management` | FR-029 de `key-management` |

## Fuera del alcance de esta historia

- Servir el documento y el JWKS → contexto `key-management`

## Preguntas abiertas

- Ninguna.

## Verificación INVEST

- [x] **Independiente** — no depende de otras historias.
- [x] **Negociable** — describe la necesidad, no la implementación.
- [x] **Valiosa** — los clientes se configuran solos.
- [x] **Estimable** — las reglas y los valores están definidos en el SPEC.
- [x] **Pequeña** — cabe en una iteración.
- [x] **Comprobable** — cada criterio tiene valores concretos.

## Definición de listo

- [x] Traza a ≥1 requisito del SPEC y todos existen en el SPEC.
- [x] Los criterios de aceptación cubren el camino feliz, las alternativas y los errores o casos límite.
- [x] Ninguna pregunta abierta bloquea esta historia.
- [x] Las dependencias están identificadas.
- [x] Aprobada por el usuario o responsable de producto (2026-12-06).

## Definición de terminado

- [ ] Todos los criterios de aceptación verificados.
- [ ] Pruebas automatizadas cubren los criterios de aceptación donde aplica.
- [ ] Matriz de trazabilidad del SPEC actualizada.
