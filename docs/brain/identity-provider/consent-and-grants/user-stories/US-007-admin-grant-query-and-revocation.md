# US-007 — El administrador consulta y revoca concesiones

| Campo | Valor |
|---|---|
| Estado | `ready` |
| SPEC | [SPEC.md](../SPEC.md) |
| Requisitos cubiertos | FR-031, FR-032, FR-033, FR-034, BR-013 |
| Depende de | US-006 (mecanismo de revocación FR-035) |

## Historia

**Como** administrador
**quiero** consultar las concesiones de un usuario o de un cliente y revocarlas
**para** atender casos de soporte o de seguridad cortando el acceso de un cliente a una cuenta.

## Contexto

La API de administración exige una cuenta administradora activa con `acr` `mfa` según `identity-and-accounts` (BR-013; BR-021, FR-062 y FR-095 de `identity-and-accounts`; RFC 9470) y usa los errores de BR-019 de `authorization`. La consulta filtra por `sub`, por `client_id` o por ambos, en páginas de 100, ordenadas por fecha de la última ampliación de la más reciente a la más antigua (FR-031); sin filtros responde 400 (FR-032). La revocación usa el mismo mecanismo que la del usuario final (FR-035 y FR-036, en US-006), con causa administrador. Si `authorization` o `identity-and-accounts` no responden en 2 segundos se aplica FR-047 (cubierto en US-006).

## Criterios de aceptación

```gherkin
# language: es
Característica: Consulta y revocación de concesiones por el administrador

	Antecedentes:
		Dado una cuenta administradora activa con un access token "at-admin" obtenido con "acr" "mfa"
		Y la concesión de "7f3c…" para "app-fletes" con última ampliación el 2026-12-06 10:00 UTC
		Y la concesión de "7f3c…" para "app-mapas" con última ampliación el 2026-12-01 10:00 UTC
		Y la concesión de "a91d…" para "app-fletes" con última ampliación el 2026-12-03 10:00 UTC

	@FR-031 @BR-013
	Esquema del escenario: Consulta con filtros
		Cuando el administrador consulta concesiones con <filtros> usando "at-admin"
		Entonces recibe, en este orden, las concesiones <resultado>
		Y cada una trae "sub", "client_id", "client_name", "logo_uri", scopes, claims, fecha de la primera concesión y fecha de la última ampliación

		Ejemplos:
			| filtros                                     | resultado                                                   |
			| "sub" "7f3c…"                               | ("7f3c…", "app-fletes"), ("7f3c…", "app-mapas")              |
			| "client_id" "app-fletes"                    | ("7f3c…", "app-fletes"), ("a91d…", "app-fletes")             |
			| "sub" "7f3c…" y "client_id" "app-mapas"     | ("7f3c…", "app-mapas")                                       |

	@FR-031
	Escenario: Los resultados se entregan en páginas de 100
		Dado que el cliente "app-fletes" tiene 250 concesiones
		Cuando el administrador consulta concesiones con "client_id" "app-fletes"
		Entonces la primera página trae 100 concesiones
		Y las 250 se obtienen en 3 páginas de 100, 100 y 50

	@FR-032
	Escenario: Consulta sin filtros
		Cuando el administrador consulta concesiones sin "sub" ni "client_id"
		Entonces la respuesta tiene código 400 y el error "invalid_request"

	@FR-033
	Escenario: El administrador revoca una concesión
		Cuando el administrador pide revocar la concesión de ("7f3c…", "app-fletes") con "at-admin"
		Entonces la respuesta tiene código 204
		Y la concesión ya no existe
		Y "authorization" recibe un aviso para revocar los tokens de ("7f3c…", "app-fletes") con la causa administrador

	@FR-033
	Escenario: Revocar una concesión inexistente
		Cuando el administrador pide revocar la concesión de ("7f3c…", "app-tiendas")
		Entonces la respuesta tiene código 404 y el error "not_found"

	@FR-034 @BR-013
	Esquema del escenario: Acceso sin los permisos de administrador
		Dado que la petición se hace con <credencial>
		Cuando se consultan concesiones con "sub" "7f3c…"
		Entonces la respuesta tiene código <código> y el error "<error>"
		Y no se ejecuta la operación

		Ejemplos:
			| credencial                                              | código | error                             |
			| ningún access token                                     | 401    | unauthenticated                   |
			| un token de una cuenta administradora desactivada       | 401    | unauthenticated                   |
			| un token de una cuenta administradora obtenido con "pwd" | 401    | insufficient_user_authentication |
			| un token "mfa" de una cuenta no administradora          | 403    | forbidden                         |

	@FR-034
	Escenario: Falta mfa e indica cómo obtenerlo
		Dado un token de una cuenta administradora activa obtenido con "acr" "pwd"
		Cuando pide revocar la concesión de ("7f3c…", "app-fletes")
		Entonces la respuesta tiene código 401 y el error "insufficient_user_authentication"
		Y la cabecera "WWW-Authenticate" incluye acr_values="mfa"
		Y la concesión no cambia
```

## Reglas de negocio aplicadas

- BR-013: cuenta administradora activa con `acr` `mfa`; errores de BR-019 de `authorization`.

## Notas de UX/UI

N/A — API sin pantalla en este contexto.

## Datos e interfaces

| Campo / endpoint / mensaje | Validación / formato | Notas |
|---|---|---|
| Consultar concesiones | filtros `sub` y/o `client_id` (al menos uno); páginas de 100; orden por fecha de la última ampliación descendente | FR-031, FR-032 |
| Revocar concesión | (`sub`, `client_id`); 204 \| 404 `not_found` | FR-033 |
| Errores de acceso | 401 `unauthenticated`; 401 `insufficient_user_authentication` + `WWW-Authenticate` `acr_values="mfa"`; 403 `forbidden` | FR-034; RFC 9470, sección 3 |

## Fuera del alcance de esta historia

- Mecanismo de revocación y reintentos del aviso → [US-006](US-006-end-user-grant-management.md)
- Dependencias que no responden (FR-047) → [US-006](US-006-end-user-grant-management.md)
- Consulta de la auditoría y registro de las consultas → [US-010](US-010-audit-trail-and-admin-query.md)

## Preguntas abiertas

- ninguna

## Verificación INVEST

- [x] **Independiente** — depende de US-006 (FR-035), listada.
- [x] **Negociable** — describe la necesidad, no la implementación.
- [x] **Valiosa** — el administrador puede cortar accesos ante incidentes.
- [x] **Estimable** — filtros, paginación y errores definidos.
- [x] **Pequeña** — cabe en una iteración.
- [x] **Comprobable** — cada criterio es una prueba automatizable.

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
