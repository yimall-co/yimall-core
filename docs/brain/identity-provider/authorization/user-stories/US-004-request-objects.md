# US-004 — Request objects por valor

| Campo | Valor |
|---|---|
| Estado | `ready` |
| SPEC | [SPEC.md](../SPEC.md) |
| Requisitos cubiertos | FR-024, FR-025, FR-026, FR-027, FR-028, FR-029, FR-122, BR-024, BR-028 |
| Depende de | US-001, US-002 |

## Historia

**Como** cliente
**quiero** enviar los parámetros de mi solicitud de autorización dentro de un request object firmado y/o cifrado en el parámetro `request`
**para** que nadie pueda leer ni alterar esos parámetros en el navegador del usuario.

## Contexto

Un request object es un JWT con los parámetros de la solicitud (OpenID Connect Core, sección 6). Si está cifrado (JWE), el servidor pide a `key-management` que lo descifre (FR-024). Si está firmado, la firma se verifica con las claves registradas del cliente (`jwks` o `jwks_uri`) y con su `request_object_signing_alg` si lo registró. Un request object válido sustituye a los parámetros de la query. Solo se admite por valor (`request`), nunca por referencia (`request_uri`, BR-024 y [PROP-002](../proposals/PROP-002-request-objects-by-reference.md)). El parámetro `request` tiene un máximo de 64 KB (BR-028). Todos los errores se informan con "redirigir con error".

## Criterios de aceptación

```gherkin
# language: es
Característica: Request objects por valor

	Antecedentes:
		Dado el cliente "app-web" activo con "redirect_uri" registrada "https://app.trucker.co/callback"
		Y "app-web" tiene registradas sus claves en "jwks" y "request_object_signing_alg" igual a "RS256"
		Y la query trae "client_id=app-web", "response_type=code" y "scope=openid profile"

	@FR-024
	Escenario: Request object cifrado que key-management descifra
		Dado un request object firmado con RS256 por "app-web" y cifrado con la clave pública de cifrado del Identity Provider
		Cuando llega la solicitud con ese "request"
		Entonces el servidor pide a "key-management" que lo descifre
		Y la solicitud continúa con los parámetros del request object

	@FR-024
	Escenario: Request object cifrado que no se puede descifrar
		Dado un request object cifrado con una clave que el Identity Provider no tiene
		Cuando llega la solicitud con ese "request"
		Entonces el navegador se redirige con "error=invalid_request_object"

	@FR-025
	Escenario: Firma que no se verifica con las claves del cliente
		Dado un request object firmado con RS256 por una clave que no está en el "jwks" de "app-web"
		Cuando llega la solicitud con ese "request"
		Entonces el navegador se redirige con "error=invalid_request_object"

	@FR-026
	Escenario: Algoritmo distinto del registrado
		Dado un request object firmado con ES256 por una clave registrada de "app-web"
		Cuando llega la solicitud con ese "request"
		Entonces el navegador se redirige con "error=invalid_request_object"

	@FR-027
	Esquema del escenario: Request object inconsistente o mal formado
		Dado un request object "<defecto>"
		Cuando llega la solicitud con ese "request"
		Entonces el navegador se redirige con "error=invalid_request_object"

		Ejemplos:
			| defecto                                            |
			| con "client_id" igual a "otra-app"                 |
			| con "response_type" igual a "token"                |
			| que no tiene la estructura de un JWT ("abc.def")   |

	@FR-028
	Escenario: Los parámetros del request object sustituyen a los de la query
		Dado un request object válido de "app-web" con "scope=openid email" y "state=ro-1"
		Cuando llega la solicitud con ese "request" y la query con "scope=openid profile" y "state=q-1"
		Entonces la solicitud usa "scope=openid email" y "state=ro-1"

	@FR-029 @BR-024
	Escenario: request_uri no se admite
		Cuando llega la solicitud con "request_uri=https://app.trucker.co/ro/123"
		Entonces el navegador se redirige con "error=request_uri_not_supported"

	@FR-122 @BR-028
	Esquema del escenario: Límite de 64 KB para request
		Dado un request object válido de "app-web" de "<tamaño>"
		Cuando llega la solicitud con ese "request"
		Entonces "<resultado>"

		Ejemplos:
			| tamaño           | resultado                                                     |
			| 64 KB            | la solicitud continúa con los parámetros del request object   |
			| 64 KB más 1 byte | el navegador se redirige con "error=invalid_request_object"   |
```

## Reglas de negocio aplicadas

- BR-024: request objects solo por valor (`request`).
- BR-028: `request` de 64 KB como máximo.

## Notas de UX/UI

N/A — no hay pantalla.

## Datos e interfaces

| Campo / endpoint / mensaje | Validación / formato | Notas |
|---|---|---|
| `request` | JWS, o JWE con un JWS dentro; ≤ 64 KB | FR-024 a FR-028, FR-122 |
| `request_uri` | no admitido | FR-029 |
| Descifrado | operación de `key-management` | FR-023 y FR-024 de `key-management` |
| Error | redirigir con `invalid_request_object` o `request_uri_not_supported` | |

## Fuera del alcance de esta historia

- Request objects por referencia (`request_uri`) → [PROP-002](../proposals/PROP-002-request-objects-by-reference.md)
- Validación de cada parámetro una vez extraído → [US-002](US-002-authorization-parameters-and-pkce.md), [US-003](US-003-scopes-and-resource-indicators.md), [US-005](US-005-id-token-hint-and-acr-values.md)

## Preguntas abiertas

- Ninguna bloquea esta historia.
- OQ-013 (no bloqueante): si el `jwks_uri` del cliente no responde al verificar un request object, aún no está definido si se usa la última copia conocida de sus claves o se rechaza con `invalid_request_object`. Ningún escenario de esta historia depende de ese caso.

## Verificación INVEST

- [x] **Independiente** — sus dependencias están listadas.
- [x] **Negociable** — describe la necesidad, no la implementación.
- [x] **Valiosa** — protege la integridad y la confidencialidad de la solicitud.
- [x] **Estimable** — las reglas y los valores están definidos en el SPEC.
- [x] **Pequeña** — cabe en una iteración.
- [x] **Comprobable** — cada criterio tiene valores concretos.

## Definición de listo

- [x] Traza a ≥1 requisito del SPEC y todos existen en el SPEC.
- [x] Los criterios de aceptación cubren el camino feliz, las alternativas y los errores o casos límite.
- [x] Ninguna pregunta abierta bloquea esta historia.
- [x] Las dependencias están identificadas.
- [x] Aprobada por el usuario o responsable de producto (2026-11-24).

## Definición de terminado

- [ ] Todos los criterios de aceptación verificados.
- [ ] Pruebas automatizadas cubren los criterios de aceptación donde aplica.
- [ ] Matriz de trazabilidad del SPEC actualizada.
