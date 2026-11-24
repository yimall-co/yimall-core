# US-013 — Auditoría del ciclo de vida de las claves

| Campo | Valor |
|---|---|
| Estado | `ready` |
| SPEC | [SPEC.md](../SPEC.md) |
| Requisitos cubiertos | FR-037, BR-010 |
| Depende de | US-001 |

## Historia

**Como** administrador
**quiero** que cada cambio en el ciclo de vida de una clave quede en un evento de auditoría inmutable y conservado indefinidamente
**para** reconstruir qué clave firmaba en cada momento y quién la cambió.

## Contexto

Se guarda un evento por cada generación, publicación, activación, retirada, expiración, revocación o descarte, fallo de rotación y deshabilitación por límite, con tipo, `kid`, `alg`, fecha y actor (FR-037). Los eventos son inmutables y se conservan indefinidamente (BR-010).

## Criterios de aceptación

```gherkin
# language: es
Característica: Auditoría del ciclo de vida

	@FR-037
	Esquema del escenario: Cada transición genera un evento
		Cuando ocurre <transición> de la clave "k-1" de "RS256"
		Entonces existe un evento de tipo "<tipo>" con "kid" igual a "k-1", "alg" igual a "RS256", la fecha y el actor "<actor>"

		Ejemplos:
			| transición                       | tipo                        | actor                   |
			| la generación                    | generación                  | programador de rotación |
			| la publicación como siguiente    | publicación                 | programador de rotación |
			| la activación                    | activación                  | programador de rotación |
			| la retirada                      | retirada                    | programador de rotación |
			| la expiración                    | expiración                  | programador de rotación |
			| la revocación                    | revocación                  | administrador           |
			| el descarte                      | descarte                    | administrador           |
			| un fallo de rotación             | fallo de rotación           | programador de rotación |
			| la deshabilitación por límite    | deshabilitación por límite  | programador de rotación |

	@BR-010
	Escenario: Los eventos se conservan tras expirar la clave
		Dado que "k-1" expiró hace 2 años
		Cuando el administrador consulta los eventos de auditoría
		Entonces siguen apareciendo todos los eventos de "k-1"
```

## Reglas de negocio aplicadas

- BR-010: los eventos y los metadatos se conservan indefinidamente.

## Notas de UX/UI

N/A — el contexto no tiene interfaz gráfica.

## Datos e interfaces

| Campo / endpoint / mensaje | Validación / formato | Notas |
|---|---|---|
| Evento de auditoría | tipo, `kid`, `alg`, fecha UTC, actor | Inmutable |

## Fuera del alcance de esta historia

- Consulta de eventos por el administrador → [US-010](US-010-admin-key-and-audit-queries.md)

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
