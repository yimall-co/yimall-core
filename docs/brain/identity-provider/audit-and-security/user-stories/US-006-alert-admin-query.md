# US-006 — Consulta de alertas por el administrador

| Campo | Valor |
|---|---|
| Estado | `ready` |
| SPEC | [SPEC.md](../SPEC.md) |
| Requisitos cubiertos | FR-016, FR-017, BR-006 |
| Depende de | US-002, US-003 |

## Historia

**Como** administrador
**quiero** consultar las alertas con filtros por tipo, fechas, `sub`, IP y `client_id`
**para** revisar qué se detectó y cuándo, sin perder ninguna alerta antigua.

## Contexto

Las alertas son de solo lectura, sin estados, y se conservan indefinidamente (FR-016). La consulta devuelve id, tipo de detección, sujeto, ventana (en las de umbral) e instante, de más reciente a más antigua, en páginas de 100 (FR-017). Los filtros se combinan y son opcionales. La autenticación de administrador es la de FR-008 (US-002).

## Criterios de aceptación

```gherkin
# language: es
Característica: Consulta de alertas

	Antecedentes:
		Dado un administrador activo con un access token obtenido con "acr" "mfa"
		Y existen alertas "una IP, muchas cuentas" para "203.0.113.7", "muchas IP, una cuenta" para "7f3c…" y "reuso de credenciales" para "app-fletes"

	@FR-017 @BR-006
	Esquema del escenario: Filtrar por cada criterio
		Cuando el administrador consulta las alertas con "<filtro>" igual a "<valor>"
		Entonces recibe solo la alerta "<tipo>"

		Ejemplos:
			| filtro            | valor                  | tipo                   |
			| IP                | 203.0.113.7            | una IP, muchas cuentas |
			| sub               | 7f3c…                  | muchas IP, una cuenta  |
			| client_id         | app-fletes             | reuso de credenciales  |
			| tipo de detección | reuso de credenciales  | reuso de credenciales  |

	@FR-017
	Escenario: Campos y orden de la respuesta
		Cuando el administrador consulta las alertas sin filtros
		Entonces cada alerta trae id, tipo de detección, sujeto e instante
		Y las de umbral traen además su ventana
		Y están ordenadas de más reciente a más antigua en páginas de 100

	@FR-017
	Escenario: Rango de fechas
		Cuando el administrador consulta las alertas desde "2026-12-07T00:00:00Z" hasta "2026-12-07T23:59:59Z"
		Entonces todas las alertas devueltas tienen su instante dentro de ese rango

	@FR-016 @BR-006
	Escenario: Las alertas no cambian ni caducan
		Dado una alerta creada hace 400 días
		Cuando el administrador consulta las alertas de esa fecha
		Entonces la alerta aparece con sus valores originales

	@FR-008
	Escenario: Sin mfa no hay acceso
		Dado un administrador cuyo token se obtuvo sin "mfa"
		Cuando consulta las alertas
		Entonces la respuesta tiene código 401 y el error "insufficient_user_authentication"
```

## Reglas de negocio aplicadas

- BR-006: alertas inmutables, sin estados, indefinidas; filtros, orden y páginas de 100.

## Notas de UX/UI

N/A — API sin pantalla.

## Datos e interfaces

| Campo / endpoint / mensaje | Validación / formato | Notas |
|---|---|---|
| Filtros | tipo de detección, desde, hasta, `sub`, IP, `client_id` | FR-017 |
| Alerta | id, tipo, sujeto, ventana, instante | FR-017 |

## Fuera del alcance de esta historia

- Gestionar el ciclo de vida de alertas → sección 4 del SPEC (no objetivo)
- Alertas por correo → [PROP-003](../proposals/PROP-003-admin-email-alerts.md)

## Preguntas abiertas

- ninguna

## Verificación INVEST

- [x] **Independiente** — usa la autenticación de US-002 y alertas de cualquier detección.
- [x] **Negociable** — describe filtros y campos, no la implementación.
- [x] **Valiosa** — el administrador revisa lo detectado.
- [x] **Estimable** — filtros y campos definidos.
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
