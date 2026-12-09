# US-002 — Validar grant types, response types y sus valores por defecto

| Campo | Valor |
|---|---|
| Estado | `draft` (era `ready`; FR-021 y BR-002 modificados el 2026-12-07 por el SPEC de `audit-and-security` v0.2.0, pendiente de re-aprobación) |
| SPEC | [SPEC.md](../SPEC.md) |
| Requisitos cubiertos | FR-015, FR-016, FR-017, FR-018, FR-019, FR-020, FR-021, BR-002, BR-012 |
| Depende de | US-001; US-008 solo para el escenario del cliente máquina a máquina |

## Historia

**Como** integrador
**quiero** que el registro complete los valores por defecto de `grant_types` y `response_types` y rechace las combinaciones no admitidas o incoherentes
**para** saber desde el registro, con un error estándar, qué flujos podrá usar mi cliente en lugar de descubrirlo al pedir tokens.

## Contexto

El MVP solo admite los grant types `authorization_code`, `refresh_token` y `client_credentials`, y el response type `code` (BR-012); `implicit` y `password` se rechazan y quedan en [PROP-005](../proposals/PROP-005-implicit-and-password-grants.md). Los valores por defecto vienen de la RFC 7591 (sección 2) y la coherencia entre `grant_types` y `response_types`, de su sección 2.1 (SPEC, sección 10.2).

Un registro abierto nunca puede pedir `client_credentials` (BR-002). Un caso límite importante (SPEC, sección 13): un cliente máquina a máquina que no envía `response_types` recibe `["code"]` por defecto y falla por incoherencia; debe enviar `response_types: []`.

**Cambio 2026-12-07:** FR-021 y BR-002 cambian con la excepción de `ssf.manage` (BR-020 de `audit-and-security`): un cliente confidencial puede registrar `ssf.manage` sea cual sea su nivel y, sin initial access token, `client_credentials` para usarlo solo con ese scope. Esa excepción se verifica en [US-025](US-025-ssf-manage-exception.md); los escenarios de esta historia siguen valiendo fuera de ella.

## Criterios de aceptación

```gherkin
# language: es
Característica: Grant types y response types del cliente

	Antecedentes:
		Dado un integrador con la redirect URI "https://panel.ejemplo.co/callback" y el resto de metadatos válidos

	@FR-015
	Escenario: Sin grant_types se asigna authorization_code
		Dado que la solicitud de registro no incluye "grant_types"
		Cuando el integrador envía la solicitud al endpoint de registro
		Entonces el registro responde con código 201
		Y la respuesta incluye "grant_types" igual a ["authorization_code"]

	@FR-016
	Escenario: Sin response_types se asigna code
		Dado que la solicitud de registro incluye "grant_types" igual a ["authorization_code"] y no incluye "response_types"
		Cuando el integrador envía la solicitud al endpoint de registro
		Entonces el registro responde con código 201
		Y la respuesta incluye "response_types" igual a ["code"]

	@FR-017 @BR-012
	Escenario: Una combinación admitida de grant types se registra
		Dado que la solicitud incluye "grant_types" igual a ["authorization_code", "refresh_token"] y "response_types" igual a ["code"]
		Cuando el integrador envía la solicitud al endpoint de registro
		Entonces el registro responde con código 201
		Y la respuesta incluye "grant_types" igual a ["authorization_code", "refresh_token"]

	@FR-017 @BR-012
	Esquema del escenario: Un grant type no admitido se rechaza
		Dado que la solicitud incluye "grant_types" igual a <grant_types>
		Cuando el integrador envía la solicitud al endpoint de registro
		Entonces el registro responde con código 400 y el error "invalid_client_metadata"
		Y no se crea ningún cliente

		Ejemplos:
			| grant_types                                      |
			| ["authorization_code", "implicit"]               |
			| ["password"]                                     |
			| ["urn:ietf:params:oauth:grant-type:device_code"] |

	@FR-018 @BR-012
	Esquema del escenario: Un response type distinto de code se rechaza
		Dado que la solicitud incluye "response_types" igual a <response_types>
		Cuando el integrador envía la solicitud al endpoint de registro
		Entonces el registro responde con código 400 y el error "invalid_client_metadata"

		Ejemplos:
			| response_types       |
			| ["token"]            |
			| ["id_token"]         |
			| ["code", "id_token"] |

	@FR-019
	Escenario: authorization_code sin el response type code se rechaza
		Dado que la solicitud incluye "grant_types" igual a ["authorization_code"] y "response_types" igual a []
		Cuando el integrador envía la solicitud al endpoint de registro
		Entonces el registro responde con código 400 y el error "invalid_client_metadata"

	@FR-020 @FR-016
	Escenario: El response type code sin authorization_code se rechaza
		Dado que la solicitud incluye "grant_types" igual a ["refresh_token"] y no incluye "response_types"
		Cuando el integrador envía la solicitud al endpoint de registro
		Entonces el registro asigna "response_types" igual a ["code"] por defecto
		Y responde con código 400 y el error "invalid_client_metadata"

	@FR-021 @BR-002
	Esquema del escenario: Un registro abierto no puede pedir client_credentials
		Dado que la solicitud no incluye un initial access token
		Y que incluye "grant_types" igual a <grant_types> y "token_endpoint_auth_method" igual a "client_secret_basic"
		Cuando el integrador envía la solicitud al endpoint de registro
		Entonces el registro responde con código 400 y el error "invalid_client_metadata"
		Y no se crea ningún cliente

		Ejemplos:
			| grant_types                                  |
			| ["client_credentials"]                       |
			| ["authorization_code", "client_credentials"] |

	@FR-016 @FR-020
	Escenario: Un cliente máquina a máquina sin response_types falla por incoherencia
		Dado un integrador con token que presenta un initial access token válido
		Y que la solicitud incluye "grant_types" igual a ["client_credentials"], "token_endpoint_auth_method" igual a "client_secret_basic" y no incluye "response_types"
		Cuando el integrador envía la solicitud al endpoint de registro
		Entonces el registro responde con código 400 y el error "invalid_client_metadata"

	@FR-016 @FR-020
	Escenario: Un cliente máquina a máquina con response_types vacío se registra
		Dado un integrador con token que presenta un initial access token válido
		Y que la solicitud incluye "grant_types" igual a ["client_credentials"], "response_types" igual a [] y "token_endpoint_auth_method" igual a "client_secret_basic"
		Cuando el integrador envía la solicitud al endpoint de registro
		Entonces el registro responde con código 201
```

## Reglas de negocio aplicadas

- BR-002: un cliente de registro abierto no puede usar `client_credentials`, ni al registrarse ni después.
- BR-012: grant types admitidos `authorization_code`, `refresh_token` y `client_credentials`; response type admitido `code`.

## Notas de UX/UI

N/A — API sin interfaz gráfica.

## Datos e interfaces

| Campo / endpoint / mensaje | Validación / formato | Notas |
|---|---|---|
| `grant_types` | Lista con valores de BR-012; por defecto `["authorization_code"]` | FR-015, FR-017 |
| `response_types` | Lista con `code` como único valor posible; por defecto `["code"]` | FR-016, FR-018 |
| Coherencia | `authorization_code` ⇔ `code` | FR-019, FR-020 |
| Error | 400 `invalid_client_metadata` | Para todos los rechazos de esta historia |

## Fuera del alcance de esta historia

- Registro con initial access token y autorización de `client_credentials` → [US-008](US-008-token-registration.md)
- `client_credentials` con método `none` → [US-004](US-004-client-authentication-methods.md)
- `client_credentials` pedido en una actualización de un cliente de origen abierto → [US-012](US-012-update-client-registration.md)
- Exigencia de `redirect_uris` con `authorization_code` → [US-003](US-003-redirect-uri-validation.md)
- Grant types `implicit` y `password` → [PROP-005](../proposals/PROP-005-implicit-and-password-grants.md)

## Preguntas abiertas

- ninguna

## Verificación INVEST

- [x] **Independiente** — solo necesita el endpoint de registro de US-001; el escenario máquina a máquina se verifica cuando exista US-008.
- [x] **Negociable** — describe reglas, no implementación.
- [x] **Valiosa** — el integrador recibe errores claros sobre flujos no admitidos.
- [x] **Estimable** — las reglas son explícitas en el SPEC.
- [x] **Pequeña** — un conjunto acotado de validaciones.
- [x] **Comprobable** — cada regla tiene un escenario con valores concretos.

## Definición de listo

- [x] Traza a ≥1 requisito del SPEC y todos existen en el SPEC.
- [x] Los criterios de aceptación cubren el camino feliz, las alternativas y los errores o casos límite.
- [x] Ninguna pregunta abierta bloquea esta historia.
- [x] Las dependencias están identificadas.
- [ ] Aprobada por el usuario o responsable de producto.

## Definición de terminado

- [ ] Todos los criterios de aceptación verificados.
- [ ] Pruebas automatizadas cubren los criterios de aceptación donde aplica.
- [ ] Matriz de trazabilidad del SPEC actualizada.
