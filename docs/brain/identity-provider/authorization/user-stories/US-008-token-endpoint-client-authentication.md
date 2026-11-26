# US-008 — Autenticar al cliente en el endpoint de token

| Campo | Valor |
|---|---|
| Estado | `ready` |
| SPEC | [SPEC.md](../SPEC.md) |
| Requisitos cubiertos | FR-046, FR-047, FR-048, FR-049, FR-050, FR-051, FR-052, FR-053, FR-054, BR-001, BR-012, BR-013 |
| Depende de | Ninguna |

## Historia

**Como** cliente
**quiero** que el endpoint de token me autentique exactamente con el método que registré y rechace cualquier otro
**para** que nadie pueda obtener tokens en mi nombre aunque conozca mi `client_id`.

## Contexto

El endpoint de token solo acepta POST con cuerpo `application/x-www-form-urlencoded`, sin parámetros repetidos, y siempre responde JSON sin caché (FR-046, FR-047). Cada cliente se autentica solo con su `token_endpoint_auth_method` registrado (FR-048): `client_secret_basic` y `client_secret_post` los verifica `client-registry` (FR-049); `private_key_jwt` exige un `client_assertion` válido (FR-050); `none` es para clientes públicos (FR-051). Cualquier fallo responde `invalid_client` (FR-052). El estado del cliente se consulta en el momento (FR-105, US-017). Esta autenticación la reutilizan la revocación (US-014) y la introspección (US-015).

## Criterios de aceptación

```gherkin
# language: es
Característica: Autenticación del cliente en el endpoint de token

	Antecedentes:
		Dado el cliente confidencial "app-web" con "token_endpoint_auth_method" igual a "client_secret_basic"
		Y el cliente confidencial "svc-jwt" con "private_key_jwt" y "token_endpoint_auth_signing_alg" igual a "RS256"
		Y el cliente público "app-movil" con "none"
		Y el endpoint de token es "https://idp.trucker.co/token" y el issuer "https://idp.trucker.co"

	@FR-046
	Esquema del escenario: Formato de solicitud incorrecto
		Cuando "app-web" envía al endpoint de token "<solicitud>"
		Entonces la respuesta tiene código 400 y el error "invalid_request"

		Ejemplos:
			| solicitud                                        |
			| una solicitud GET                                |
			| un POST con cuerpo application/json              |
			| un POST con "grant_type" dos veces               |

	@FR-047
	Esquema del escenario: Cabeceras sin caché en todas las respuestas
		Cuando el endpoint de token responde "<respuesta>"
		Entonces la respuesta incluye "Cache-Control: no-store" y "Pragma: no-cache"
		Y el cuerpo es JSON

		Ejemplos:
			| respuesta                      |
			| con código 200 y tokens        |
			| con código 400 e invalid_grant |
			| con código 401 e invalid_client |

	@FR-048 @FR-052
	Escenario: Método distinto del registrado
		Cuando "app-web" se autentica con "client_secret" en el cuerpo (client_secret_post)
		Entonces la respuesta tiene código 400 y el error "invalid_client"

	@FR-049
	Escenario: Secreto correcto verificado por client-registry
		Cuando "app-web" se autentica con la cabecera "Authorization: Basic" y su secreto correcto
		Entonces el servidor pide a "client-registry" que verifique el secreto
		Y la solicitud continúa con el grant pedido

	@FR-049 @FR-052
	Escenario: Secreto incorrecto con la cabecera Authorization
		Cuando "app-web" se autentica con la cabecera "Authorization: Basic" y un secreto incorrecto
		Entonces la respuesta tiene código 401, el error "invalid_client" y la cabecera "WWW-Authenticate"

	@FR-050
	Escenario: client_assertion válido
		Dado un "client_assertion" firmado con RS256 por una clave registrada de "svc-jwt" con "iss" y "sub" igual a "svc-jwt", "aud" igual a "https://idp.trucker.co/token", "exp" dentro de 60 segundos y un "jti" nuevo
		Cuando "svc-jwt" lo presenta en el endpoint de token
		Entonces la solicitud continúa con el grant pedido

	@FR-050 @FR-052
	Esquema del escenario: client_assertion inválido
		Dado un "client_assertion" de "svc-jwt" que es válido salvo porque "<defecto>"
		Cuando "svc-jwt" lo presenta en el endpoint de token
		Entonces la respuesta tiene código 400 y el error "invalid_client"

		Ejemplos:
			| defecto                                                 |
			| "iss" es "otra-app"                                     |
			| "sub" es "otra-app"                                     |
			| "aud" es "https://otro.example.com"                     |
			| "exp" ya pasó                                           |
			| su "jti" ya se usó en otro client_assertion             |
			| la firma se hizo con una clave no registrada            |
			| está firmado con ES256                                  |

	@FR-050
	Escenario: El issuer como aud también se acepta
		Dado un "client_assertion" válido de "svc-jwt" con "aud" igual a "https://idp.trucker.co"
		Cuando "svc-jwt" lo presenta en el endpoint de token
		Entonces la solicitud continúa con el grant pedido

	@FR-051
	Escenario: Cliente público sin credenciales
		Cuando "app-movil" envía "client_id=app-movil" en el cuerpo sin ninguna credencial
		Entonces la solicitud continúa con el grant pedido

	@FR-051 @FR-052
	Esquema del escenario: Cliente público con credenciales o sin client_id
		Cuando "app-movil" envía una solicitud "<variante>"
		Entonces la respuesta tiene el error "invalid_client"

		Ejemplos:
			| variante                                       |
			| con "client_id" y un "client_secret"           |
			| sin "client_id" en el cuerpo                   |

	@FR-052 @BR-012 @BR-013
	Esquema del escenario: Cliente que no puede autenticarse
		Dado que "<situación>"
		Cuando el cliente se autentica en el cuerpo de la solicitud
		Entonces la respuesta tiene código 400 y el error "invalid_client"

		Ejemplos:
			| situación                                                         |
			| "client-registry" responde que "app-fantasma" no existe           |
			| "client-registry" informa que "app-web" está suspendido           |
			| "client-registry" informa que "app-web" está revocado             |
			| "app-web" presenta "client_secret" en el cuerpo y un client_assertion |

	@FR-052 @BR-012
	Escenario: Cliente suspendido mientras canjea un código
		Dado que "app-web" tiene un código vigente
		Y "app-web" queda suspendido antes del canje
		Cuando "app-web" canjea el código con su secreto correcto
		Entonces la respuesta tiene el error "invalid_client"

	@FR-053 @BR-001
	Esquema del escenario: grant_type no admitido
		Cuando "app-web" pide un token con "grant_type=<grant_type>"
		Entonces la respuesta tiene código 400 y el error "unsupported_grant_type"

		Ejemplos:
			| grant_type |
			| password   |
			| implicit   |
			| urn:ietf:params:oauth:grant-type:device_code |

	@FR-054
	Escenario: grant_type no registrado por el cliente
		Dado que "app-web" no tiene "refresh_token" en sus "grant_types"
		Cuando "app-web" pide un token con "grant_type=refresh_token"
		Entonces la respuesta tiene código 400 y el error "unauthorized_client"
```

## Reglas de negocio aplicadas

- BR-001: los grant types son `authorization_code`, `refresh_token` y `client_credentials`.
- BR-012: un cliente suspendido no obtiene tokens.
- BR-013: un cliente revocado pierde el acceso desde ese momento.

## Notas de UX/UI

N/A — es una API.

## Datos e interfaces

| Campo / endpoint / mensaje | Validación / formato | Notas |
|---|---|---|
| `POST /token` | `application/x-www-form-urlencoded`; sin parámetros repetidos | FR-046 |
| Cabeceras de respuesta | `Cache-Control: no-store`, `Pragma: no-cache`; cuerpo JSON | FR-047 |
| `client_secret` | cabecera `Authorization: Basic` o cuerpo, según el método registrado | FR-049 |
| `client_assertion` | JWT (RFC 7523) con `iss`, `sub`, `aud`, `exp`, `jti` | FR-050; `jti` usados guardados hasta su `exp` (sección 12) |
| `invalid_client` | 401 + `WWW-Authenticate` si se usó `Authorization`; 400 en otro caso | FR-052 |

## Fuera del alcance de esta historia

- Límite de intentos fallidos → [US-019](US-019-token-endpoint-rate-limit.md)
- Dependencias que no responden → [US-022](US-022-fail-closed-dependencies.md)
- Procesamiento de cada grant → [US-009](US-009-authorization-code-exchange.md), [US-010](US-010-refresh-token-rotation.md), [US-011](US-011-client-credentials-grant.md)

## Preguntas abiertas

- Ninguna bloquea esta historia.
- OQ-013 (no bloqueante): si el `jwks_uri` del cliente no responde al verificar un `client_assertion`, aún no está definido si se usa la última copia conocida de sus claves o se rechaza con `invalid_client`. Ningún escenario de esta historia depende de ese caso; se añadirá cuando se responda.

## Verificación INVEST

- [x] **Independiente** — no depende de otras historias.
- [x] **Negociable** — describe la necesidad, no la implementación.
- [x] **Valiosa** — impide que otro obtenga tokens en nombre del cliente.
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
