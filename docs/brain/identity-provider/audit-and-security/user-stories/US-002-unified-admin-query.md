# US-002 — Consulta unificada de la copia central por el administrador

| Campo | Valor |
|---|---|
| Estado | `ready` |
| SPEC | [SPEC.md](../SPEC.md) |
| Requisitos cubiertos | FR-006, FR-007, FR-008, FR-083, BR-003, BR-025 |
| Depende de | US-001 |

## Historia

**Como** administrador
**quiero** consultar en un solo lugar los eventos de seguridad de todos los contextos con filtros combinables
**para** reconstruir lo que le pasó a una cuenta, un cliente o una IP sin consultar seis auditorías.

## Contexto

La consulta admite filtros combinables por contexto de origen, `sub`, `client_id`, tipo de evento y rango de fechas (desde, hasta), o ninguno; devuelve de más reciente a más antiguo en páginas de 100 (FR-006). La API de administración exige una cuenta administradora activa con `acr` `mfa` comprobada con `identity-and-accounts` (FR-062 y FR-095 de ese contexto) y usa los errores de BR-019 de `authorization` (FR-008). Esta comprobación aplica a toda la API de administración de este contexto (US-006, US-009, US-013). Si `identity-and-accounts` no responde en 2 segundos, la API falla cerrado con 503 `temporarily_unavailable` (FR-083; BR-025).

## Criterios de aceptación

```gherkin
# language: es
Característica: Consulta unificada de la copia central

	Antecedentes:
		Dado un administrador activo con un access token obtenido con "acr" "mfa"
		Y la copia central contiene 150 eventos del "sub" "7f3c…" de "authentication" y "authorization" entre el 2026-12-01 y el 2026-12-07

	@FR-006 @BR-003
	Escenario: Filtros combinados devuelven solo lo que cumple todos
		Cuando el administrador consulta con "sub" "7f3c…", contexto de origen "authorization" y rango desde "2026-12-05" hasta "2026-12-07"
		Entonces todos los eventos devueltos son de "authorization", del "sub" "7f3c…" y con instante dentro del rango
		Y están ordenados de más reciente a más antiguo

	@FR-006
	Escenario: Paginación de 100
		Cuando el administrador consulta con "sub" "7f3c…"
		Entonces la primera página tiene 100 eventos
		Y la segunda página tiene los 50 restantes

	@FR-006
	Escenario: Sin filtros devuelve todos los eventos
		Cuando el administrador consulta sin filtros
		Entonces recibe todos los eventos de la copia central, de más reciente a más antiguo, en páginas de 100

	@FR-006
	Esquema del escenario: Cada filtro se puede usar solo
		Cuando el administrador consulta solo con el filtro "<filtro>" igual a "<valor>"
		Entonces todos los eventos devueltos cumplen ese filtro

		Ejemplos:
			| filtro             | valor             |
			| contexto de origen | key-management    |
			| client_id          | app-fletes        |
			| tipo de evento     | bloqueo           |

	@FR-007
	Escenario: Filtro con formato inválido
		Cuando el administrador consulta con la fecha "desde" igual a "ayer"
		Entonces la respuesta tiene código 400 y el error "invalid_request"

	@FR-008 @BR-003
	Esquema del escenario: Acceso sin credenciales de administrador
		Dado <situación>
		Cuando se consulta la copia central
		Entonces la respuesta tiene código <código> y el error "<error>"
		Y no se devuelve ningún evento

		Ejemplos:
			| situación                                               | código | error                            |
			| una petición sin access token                           | 401    | unauthenticated                  |
			| un administrador cuyo token se obtuvo sin "mfa"         | 401    | insufficient_user_authentication |
			| una cuenta activa sin el rol "admin" con "acr" "mfa"    | 403    | forbidden                        |

	@FR-008
	Escenario: Falta mfa indica cómo obtenerlo
		Dado un administrador cuyo token se obtuvo sin "mfa"
		Cuando consulta la copia central
		Entonces la respuesta incluye la cabecera "WWW-Authenticate" con "acr_values=\"mfa\""

	@FR-083 @BR-025
	Escenario: identity-and-accounts no responde
		Dado que "identity-and-accounts" no responde en 2 segundos
		Cuando el administrador consulta la copia central
		Entonces la respuesta tiene código 503 y el error "temporarily_unavailable"
		Y no se devuelve ningún evento
```

## Reglas de negocio aplicadas

- BR-003: API de administración con administrador activo y `mfa`; filtros combinables, orden descendente y páginas de 100.
- BR-025: la API falla cerrado si una dependencia no responde en 2 segundos.

## Notas de UX/UI

N/A — API sin pantalla.

## Datos e interfaces

| Campo / endpoint / mensaje | Validación / formato | Notas |
|---|---|---|
| Filtros | contexto de origen, `sub`, `client_id`, tipo de evento, desde, hasta | FR-006 |
| Errores | 400 `invalid_request`, 401 `unauthenticated`, 401 `insufficient_user_authentication`, 403 `forbidden` | FR-007, FR-008; BR-019 de `authorization` |

## Fuera del alcance de esta historia

- Consulta de alertas → [US-006](US-006-alert-admin-query.md)
- Vista del usuario final → [PROP-001](../proposals/PROP-001-end-user-security-activity-view.md)

## Preguntas abiertas

- ninguna

## Verificación INVEST

- [x] **Independiente** — solo necesita datos de US-001.
- [x] **Negociable** — describe filtros y respuestas, no la implementación.
- [x] **Valiosa** — el administrador investiga incidentes en un solo lugar.
- [x] **Estimable** — filtros, orden y errores definidos.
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
