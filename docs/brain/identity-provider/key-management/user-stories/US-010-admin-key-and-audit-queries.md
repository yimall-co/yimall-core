# US-010 — Consultas del administrador sobre claves y auditoría

| Campo | Valor |
|---|---|
| Estado | `ready` |
| SPEC | [SPEC.md](../SPEC.md) |
| Requisitos cubiertos | FR-034, FR-035, FR-036, BR-014 |
| Depende de | US-001, US-013 |

## Historia

**Como** administrador
**quiero** consultar las claves, con su estado y sus fechas, y los eventos de auditoría, sin ver nunca material privado
**para** supervisar el ciclo de vida de las claves y comprobar que las rotaciones ocurren a tiempo.

## Contexto

El administrador se autentica mediante `identity-and-accounts`. Una solicitud sin autenticar recibe 401 y una de alguien que no es administrador, 403 (FR-036). La consulta de claves devuelve `kid`, `alg`, `use`, estado y fechas, sin material privado (FR-034). La consulta de auditoría devuelve tipo, `kid`, `alg`, fecha y actor (FR-035).

## Criterios de aceptación

```gherkin
# language: es
Característica: Consultas del administrador

	@FR-034
	Escenario: Listar claves
		Dado un administrador autenticado
		Y que "rs-1" está retirada y "rs-2" está activa
		Cuando el administrador consulta las claves
		Entonces cada clave incluye "kid", "alg", "use", el estado y sus fechas
		Y "rs-1" tiene fecha de activación y de retirada
		Y ninguna clave incluye material privado

	@FR-035
	Escenario: Consultar la auditoría
		Dado un administrador autenticado
		Y que el programador de rotación activó "rs-2"
		Cuando el administrador consulta los eventos de auditoría
		Entonces hay un evento de activación con "kid" igual a "rs-2", "alg" igual a "RS256", su fecha y el actor "programador de rotación"

	@FR-036 @BR-014
	Esquema del escenario: Acceso no permitido
		Dado <solicitante>
		Cuando consulta las claves
		Entonces la respuesta tiene código <código> y el error "<error>"

		Ejemplos:
			| solicitante                                    | código | error           |
			| una solicitud sin autenticar                   | 401    | unauthenticated |
			| un usuario autenticado que no es administrador | 403    | forbidden       |
```

## Reglas de negocio aplicadas

- BR-014: códigos de rechazo de la API de administración.

## Notas de UX/UI

N/A — el contexto no tiene interfaz gráfica.

## Datos e interfaces

| Campo / endpoint / mensaje | Validación / formato | Notas |
|---|---|---|
| Consultar claves | sin material privado | FR-034 |
| Consultar auditoría | tipo, `kid`, `alg`, fecha, actor | FR-035 |

## Fuera del alcance de esta historia

- Filtros y paginación → no se definieron en el SPEC

## Preguntas abiertas

- Ninguna.

## Verificación INVEST

- [x] **Independiente** — sus dependencias están listadas.
- [x] **Negociable** — describe la necesidad, no la implementación.
- [x] **Valiosa** — aporta valor por sí sola al actor.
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
