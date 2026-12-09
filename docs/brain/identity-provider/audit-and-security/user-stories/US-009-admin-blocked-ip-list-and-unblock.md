# US-009 — Listado de bloqueos de IP y desbloqueo por el administrador

| Campo | Valor |
|---|---|
| Estado | `ready` |
| SPEC | [SPEC.md](../SPEC.md) |
| Requisitos cubiertos | FR-026, FR-027, BR-009, BR-024, BR-028 |
| Depende de | US-002, US-003 |

## Historia

**Como** administrador
**quiero** ver qué IP están bloqueadas, su historial, y desbloquear una antes de que expire
**para** corregir un bloqueo que afecta a usuarios legítimos (por ejemplo, una red corporativa compartida).

## Contexto

El listado devuelve los bloqueos vigentes y el historial de los terminados con IP, alerta de origen, inicio, expiración prevista y, si terminó, instante y causa (FR-026). El desbloqueo termina un bloqueo vigente y responde 204, o 404 `not_found` si no hay bloqueo vigente (FR-027). El administrador no puede añadir IP a mano ([PROP-004](../proposals/PROP-004-manual-ip-block.md)). El listado filtra por IP y por bloqueo vigente o histórico, de más reciente a más antiguo, en páginas de 100 (BR-024, responde OQ-009).

## Criterios de aceptación

```gherkin
# language: es
Característica: Bloqueos de IP para el administrador

	Antecedentes:
		Dado un administrador activo con un access token obtenido con "acr" "mfa"

	@FR-026 @BR-009
	Escenario: Listar bloqueos vigentes e historial
		Dado que "203.0.113.7" está bloqueada desde las 10:00 por la alerta "al-1"
		Y "198.51.100.4" tuvo un bloqueo que expiró ayer
		Cuando el administrador lista los bloqueos de IP
		Entonces recibe el bloqueo vigente de "203.0.113.7" con la alerta "al-1", inicio 10:00 y expiración prevista 11:00
		Y el bloqueo de "198.51.100.4" con su instante de fin y la causa "expirado"

	@FR-027 @BR-009
	Escenario: Desbloquear una IP bloqueada
		Dado que "203.0.113.7" está bloqueada
		Cuando el administrador pide desbloquear "203.0.113.7"
		Entonces la respuesta tiene código 204
		Y "¿IP bloqueada?" responde "no_bloqueada" para "203.0.113.7"
		Y el historial muestra ese bloqueo con la causa "desbloqueado por el administrador"

	@FR-027
	Escenario: Desbloquear una IP sin bloqueo vigente
		Dado que "198.51.100.4" no tiene bloqueo vigente
		Cuando el administrador pide desbloquear "198.51.100.4"
		Entonces la respuesta tiene código 404 y el error "not_found"

	@FR-026 @BR-024
	Esquema del escenario: Filtros del listado
		Dado que "203.0.113.7" tiene un bloqueo vigente y un bloqueo expirado, y "198.51.100.4" un bloqueo desbloqueado por el administrador
		Cuando el administrador lista los bloqueos con <filtro>
		Entonces recibe <resultado>

		Ejemplos:
			| filtro                     | resultado                                             |
			| IP "203.0.113.7"           | los dos bloqueos de "203.0.113.7"                     |
			| solo vigentes              | el bloqueo vigente de "203.0.113.7"                   |
			| solo históricos            | el bloqueo expirado de "203.0.113.7" y el de "198.51.100.4" |

	@FR-026 @BR-024
	Escenario: Orden y paginación
		Dado que existen 130 bloqueos
		Cuando el administrador lista los bloqueos sin filtros
		Entonces la primera página tiene los 100 más recientes, de más reciente a más antiguo
		Y la segunda página tiene los 30 restantes
```

## Reglas de negocio aplicadas

- BR-009: listado de vigentes e historial; desbloqueo antes de la expiración; sin alta manual.
- BR-024: filtros, orden y páginas de 100 del listado.
- BR-028: desbloquear responde 204 o 404 `not_found`.

## Notas de UX/UI

N/A — API sin pantalla.

## Datos e interfaces

| Campo / endpoint / mensaje | Validación / formato | Notas |
|---|---|---|
| Bloqueo listado | IP, alerta de origen, inicio, expiración prevista, fin y causa si terminó; filtros por IP y vigente o histórico; páginas de 100 | FR-026 |
| Desbloqueo | IP | 204 \| 404 `not_found` (FR-027) |

## Fuera del alcance de esta historia

- Bloqueo manual → [PROP-004](../proposals/PROP-004-manual-ip-block.md)
- Alerta sobre una IP ya bloqueada → [US-003](US-003-one-ip-many-accounts-detection-and-block.md)

## Preguntas abiertas

- ninguna

## Verificación INVEST

- [x] **Independiente** — usa la autenticación de US-002 y bloqueos de US-003.
- [x] **Negociable** — describe la operación, no la implementación.
- [x] **Valiosa** — corrige bloqueos de usuarios legítimos.
- [x] **Estimable** — listado definido en BR-024.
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
