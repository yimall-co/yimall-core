# US-020 — Revocar y consultar tokens desde la API de administración

| Campo | Valor |
|---|---|
| Estado | `ready` (aprobada el 2026-12-06) |
| SPEC | [SPEC.md](../SPEC.md) |
| Requisitos cubiertos | FR-110, FR-111, FR-112, FR-113, FR-114, FR-124, BR-019, BR-028, NFR-004, FR-130 |
| Depende de | US-009, US-010 |

## Historia

**Como** administrador
**quiero** revocar de una vez todos los tokens de un cliente o de un usuario y consultar cuáles siguen activos
**para** contener un incidente con una sola operación y comprobar su alcance.

## Contexto

La API de administración permite revocar todos los access tokens y familias de refresh tokens de un `client_id` o de un `sub`, devolviendo cuántos revocó (FR-110, FR-111), y consultar los tokens activos sin exponer nunca su valor ni su hash (FR-112, NFR-004), en páginas de 100 como máximo (BR-028). El administrador se autentica mediante `identity-and-accounts`. Los errores usan el formato común `{error, error_description}` con los códigos de BR-019.

## Criterios de aceptación

```gherkin
# language: es
Característica: API de administración de tokens

	Antecedentes:
		Dado el administrador "admin-1" autenticado
		Y el cliente "app-web" conocido por "client-registry" con 30 access tokens activos y 12 familias de refresh tokens activas

	@FR-110
	Escenario: Revocar todos los tokens de un cliente
		Cuando "admin-1" pide revocar los tokens de "app-web"
		Entonces los 30 access tokens y las 12 familias de "app-web" quedan revocados
		Y la respuesta informa que se revocaron 42

	@FR-111
	Escenario: Revocar todos los tokens de un usuario en todos los clientes
		Dado que el usuario "u-1" tiene 3 access tokens y 1 familia en "app-web" y 2 access tokens en "app-otra"
		Cuando "admin-1" pide revocar los tokens de "u-1"
		Entonces los 6 tokens y familias de "u-1" quedan revocados en ambos clientes
		Y la respuesta informa que se revocaron 6

	@FR-111
	Escenario: Revocar los tokens de un usuario sin tokens devuelve 0
		Dado que el usuario "u-9" no tiene tokens activos
		Cuando "admin-1" pide revocar los tokens de "u-9"
		Entonces la respuesta informa que se revocaron 0

	@FR-112 @NFR-004
	Esquema del escenario: Consultar los tokens activos
		Cuando "admin-1" consulta los tokens activos de "<filtro>"
		Entonces cada elemento incluye identificador, tipo, "client_id", "sub", scopes, "aud", instante de emisión e instante de expiración
		Y ningún elemento incluye el valor del token ni su hash

		Ejemplos:
			| filtro                  |
			| "client_id" = "app-web" |
			| "sub" = "u-1"           |

	@FR-113 @BR-019
	Esquema del escenario: Cliente desconocido
		Dado que "client-registry" no conoce "app-fantasma"
		Cuando "admin-1" pide "<operación>" de "app-fantasma"
		Entonces la respuesta tiene código 404 y el error "not_found"

		Ejemplos:
			| operación                   |
			| revocar los tokens          |
			| consultar los tokens activos |

	@FR-114 @BR-019
	Esquema del escenario: Solicitudes rechazadas sin ejecutar la operación
		Dado una solicitud "<solicitud>"
		Cuando llega a la API de administración para revocar los tokens de "app-web"
		Entonces la respuesta tiene código <código> y el cuerpo {"error": "<error>", "error_description": …}
		Y ningún token se revoca

		Ejemplos:
			| solicitud                                         | código | error            |
			| sin autenticar                                    | 401    | unauthenticated  |
			| de una persona autenticada que no es administrador | 403    | forbidden        |
			| mal formada (sin "client_id" ni "sub")            | 400    | invalid_request  |

	@FR-124 @BR-028
	Escenario: La consulta se pagina de 100 en 100
		Dado que "app-web" tiene 250 tokens y familias activos
		Cuando "admin-1" consulta los tokens activos de "app-web" página a página
		Entonces recibe páginas de 100, 100 y 50 elementos

	@FR-130 @BR-019
	Escenario: Administrador autenticado sin mfa
		Dado un access token válido con "acr=pwd" de una cuenta administradora activa
		Cuando pide revocar los tokens de "app-web"
		Entonces se responde 401 con el error "insufficient_user_authentication"
		Y la cabecera "WWW-Authenticate" contiene "insufficient_user_authentication" y 'acr_values="mfa"'
		Y ningún token se revoca
```

## Reglas de negocio aplicadas

- BR-019: errores `{error, error_description}` con 401 `unauthenticated` o, si un administrador se autenticó sin `mfa`, 401 `insufficient_user_authentication` (RFC 9470), 403 `forbidden`, 400 `invalid_request` y 404 `not_found`.
- BR-028: la consulta del administrador se pagina de 100 en 100.

## Notas de UX/UI

N/A — es una API; no hay consola de administración en este contexto.

## Datos e interfaces

| Campo / endpoint / mensaje | Validación / formato | Notas |
|---|---|---|
| Revocar por `client_id` / `sub` | cliente conocido por `client-registry` | Respuesta: número de revocados |
| Consultar activos por `client_id` / `sub` | ≤ 100 elementos por página | Sin valor ni hash del token |
| Errores | JSON `{error, error_description}` | BR-019 |

## Fuera del alcance de esta historia

- Auditoría de las operaciones del administrador → [US-021](US-021-audit-trail.md)
- Autenticación del administrador → contexto `identity-and-accounts`

## Preguntas abiertas

- Ninguna.

## Verificación INVEST

- [x] **Independiente** — sus dependencias están listadas.
- [x] **Negociable** — describe la necesidad, no la implementación.
- [x] **Valiosa** — el administrador contiene incidentes con una operación.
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
