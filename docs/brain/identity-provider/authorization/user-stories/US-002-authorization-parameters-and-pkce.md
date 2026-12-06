# US-002 — Validar los parámetros de la solicitud de autorización y PKCE

| Campo | Valor |
|---|---|
| Estado | `ready` (aprobada el 2026-12-06) |
| SPEC | [SPEC.md](../SPEC.md) |
| Requisitos cubiertos | FR-007, FR-008, FR-009, FR-010, FR-011, FR-012, FR-013, FR-014, FR-015, FR-016, FR-123, BR-001, BR-002, BR-028, BR-030 |
| Depende de | US-001 |

## Historia

**Como** cliente
**quiero** que el servidor de autorización rechace con un error estándar, redirigiendo a mi `redirect_uri`, cualquier solicitud mal formada o sin PKCE `S256`
**para** saber qué corregir y tener la garantía de que ningún código se emite sin protección PKCE.

## Contexto

Una vez validados el cliente y la `redirect_uri` (US-001), los errores se informan con "redirigir con error" (convenciones del SPEC): `error`, `error_description` y, si venía, `state` en la query de la `redirect_uri`. Solo se admite `response_type=code` respondido en la query (BR-001) y PKCE es obligatorio con `S256` para todos los clientes, públicos o confidenciales (BR-002). `state` y `nonce` tienen un límite de 512 caracteres (BR-028).

## Criterios de aceptación

```gherkin
# language: es
Característica: Validación de parámetros y PKCE

	Antecedentes:
		Dado el cliente "app-web" activo con "redirect_uri" registrada "https://app.yimall.co/callback"
		Y "app-web" tiene "authorization_code" en sus "grant_types"
		Y una solicitud base con "response_type=code", "state=xyz", "code_challenge" de 43 caracteres base64url y "code_challenge_method=S256"

	@FR-007 @FR-008 @FR-010 @FR-011 @FR-012 @FR-013 @BR-001 @BR-002
	Escenario: Una solicitud correcta pasa la validación
		Cuando llega la solicitud base
		Entonces la solicitud pasa la validación de parámetros

	@FR-007
	Escenario: Sin response_type se redirige con invalid_request
		Cuando llega la solicitud base sin "response_type"
		Entonces el navegador se redirige a "https://app.yimall.co/callback" con "error=invalid_request" y "state=xyz"

	@FR-007
	Escenario: Un parámetro repetido se redirige con invalid_request
		Cuando llega la solicitud base con "scope" dos veces
		Entonces el navegador se redirige a "https://app.yimall.co/callback" con "error=invalid_request" y "state=xyz"

	@FR-008 @BR-001
	Esquema del escenario: Solo se admite response_type=code
		Cuando llega la solicitud base con "response_type" igual a "<response_type>"
		Entonces el navegador se redirige con "error=unsupported_response_type"

		Ejemplos:
			| response_type  |
			| token          |
			| id_token       |
			| code id_token  |

	@FR-009
	Escenario: Cliente sin el grant authorization_code
		Dado que "svc-batch" tiene "redirect_uri" registrada "https://batch.yimall.co/cb" y solo "client_credentials" en sus "grant_types"
		Cuando llega la solicitud base de "svc-batch" con "redirect_uri" igual a "https://batch.yimall.co/cb"
		Entonces el navegador se redirige a "https://batch.yimall.co/cb" con "error=unauthorized_client"

	@FR-010 @BR-001
	Esquema del escenario: response_mode distinto de query
		Cuando llega la solicitud base con "response_mode" igual a "<response_mode>"
		Entonces el navegador se redirige con "<resultado>"

		Ejemplos:
			| response_mode | resultado                         |
			| fragment      | error=invalid_request             |
			| form_post     | error=invalid_request             |
			| query         | la solicitud sigue sin error      |

	@FR-011 @BR-002
	Escenario: Sin code_challenge se rechaza, también para clientes confidenciales
		Dado que "app-web" es un cliente confidencial con "client_secret_basic"
		Cuando llega la solicitud base sin "code_challenge"
		Entonces el navegador se redirige con "error=invalid_request"

	@FR-012 @BR-002
	Esquema del escenario: Solo se admite el método S256
		Cuando llega la solicitud base con "code_challenge_method" "<método>"
		Entonces el navegador se redirige con "error=invalid_request"

		Ejemplos:
			| método         |
			| ausente        |
			| igual a plain  |
			| igual a S512   |

	@FR-013
	Esquema del escenario: code_challenge con formato inválido
		Cuando llega la solicitud base con un "code_challenge" "<valor>"
		Entonces el navegador se redirige con "error=invalid_request"

		Ejemplos:
			| valor                                          |
			| de 42 caracteres base64url                     |
			| de 44 caracteres base64url                     |
			| de 43 caracteres que incluye "+"               |
			| de 43 caracteres que termina en relleno "="    |

	@FR-014
	Esquema del escenario: Validación de max_age
		Cuando llega la solicitud base con "max_age" igual a "<max_age>"
		Entonces "<resultado>"

		Ejemplos:
			| max_age | resultado                                               |
			| -1      | el navegador se redirige con "error=invalid_request"    |
			| abc     | el navegador se redirige con "error=invalid_request"    |
			| 1.5     | el navegador se redirige con "error=invalid_request"    |
			| 0       | la solicitud pasa la validación de parámetros           |
			| 300     | la solicitud pasa la validación de parámetros           |

	@FR-015
	Esquema del escenario: Validación de prompt
		Cuando llega la solicitud base con "prompt" igual a "<prompt>"
		Entonces "<resultado>"

		Ejemplos:
			| prompt               | resultado                                            |
			| forzar               | el navegador se redirige con "error=invalid_request" |
			| none login           | el navegador se redirige con "error=invalid_request" |
			| none create          | el navegador se redirige con "error=invalid_request" |
			| create               | la solicitud pasa la validación de parámetros        |
			| none consent         | el navegador se redirige con "error=invalid_request" |
			| login consent        | la solicitud pasa la validación de parámetros        |
			| select_account       | la solicitud pasa la validación de parámetros        |
			| none                 | la solicitud pasa la validación de parámetros        |

	@FR-016
	Esquema del escenario: claims debe ser un objeto JSON válido
		Cuando llega la solicitud base con "claims" igual a '<claims>'
		Entonces "<resultado>"

		Ejemplos:
			| claims                                           | resultado                                            |
			| {"userinfo":                                     | el navegador se redirige con "error=invalid_request" |
			| [1, 2]                                           | el navegador se redirige con "error=invalid_request" |
			| {"id_token": {"acr": {"essential": true}}}       | la solicitud pasa la validación de parámetros        |

	@FR-123 @BR-028
	Esquema del escenario: Límite de 512 caracteres para state y nonce
		Cuando llega la solicitud base con "<parámetro>" de <longitud> caracteres
		Entonces "<resultado>"

		Ejemplos:
			| parámetro | longitud | resultado                                            |
			| state     | 513      | el navegador se redirige con "error=invalid_request" |
			| nonce     | 513      | el navegador se redirige con "error=invalid_request" |
			| state     | 512      | la solicitud pasa la validación de parámetros        |
			| nonce     | 512      | la solicitud pasa la validación de parámetros        |
```

## Reglas de negocio aplicadas

- BR-001: solo `response_type=code`, respondido en la query.
- BR-002: PKCE obligatorio para todo cliente, solo con `S256`.
- BR-028: `state` y `nonce` de 512 caracteres como máximo.
- BR-030: `prompt=create` abre el autorregistro.

## Notas de UX/UI

N/A — los errores se entregan al cliente por redirección; no hay pantalla.

## Datos e interfaces

| Campo / endpoint / mensaje | Validación / formato | Notas |
|---|---|---|
| `response_type` | obligatorio; solo `code` | FR-007, FR-008 |
| `response_mode` | opcional; solo `query` | FR-010 |
| `code_challenge` | obligatorio; 43 caracteres base64url sin relleno | FR-011, FR-013 |
| `code_challenge_method` | obligatorio; solo `S256` | FR-012 |
| `max_age` | opcional; entero ≥ 0 | FR-014 |
| `prompt` | opcional; `none`, `login`, `consent`, `select_account`, `create`; `none` va solo | FR-015 |
| `claims` | opcional; objeto JSON (OpenID Connect Core, sección 5.5) | FR-016 |
| `state`, `nonce` | opcionales; ≤ 512 caracteres | FR-123 |
| Respuesta de error | redirección a la `redirect_uri` con `error`, `error_description` y `state` | Convenciones del SPEC |

## Fuera del alcance de esta historia

- Scopes y `resource` → [US-003](US-003-scopes-and-resource-indicators.md)
- `request` y `request_uri` → [US-004](US-004-request-objects.md)
- `id_token_hint` y `acr_values` → [US-005](US-005-id-token-hint-and-acr-values.md)
- Comprobación del `code_verifier` en el canje → [US-009](US-009-authorization-code-exchange.md)

## Preguntas abiertas

- Ninguna.

## Verificación INVEST

- [x] **Independiente** — sus dependencias están listadas.
- [x] **Negociable** — describe la necesidad, no la implementación.
- [x] **Valiosa** — el cliente recibe errores estándar y PKCE queda garantizado.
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
