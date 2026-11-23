# US-022 — Cumplir los requisitos de rendimiento, conformidad y disponibilidad

| Campo | Valor |
|---|---|
| Estado | `draft` |
| SPEC | [SPEC.md](../SPEC.md) |
| Requisitos cubiertos | NFR-001, NFR-006, NFR-008 |
| Depende de | US-001, US-011, US-012 (operaciones medidas por NFR-001); las demás historias del MVP para la conformidad completa (NFR-006) |

## Historia

**Como** integrador
**quiero** que el registro responda rápido, esté disponible y cumpla los estándares de registro dinámico
**para** conectar mi aplicación con bibliotecas OAuth y OpenID Connect estándar, sin adaptaciones ni esperas.

## Contexto

Esta historia agrupa los requisitos no funcionales transversales que no pertenecen a una sola operación (SPEC, sección 14):

- NFR-001: p95 < 300 ms medido en el servidor, sin red, para registrar, leer y actualizar un cliente. La carga de referencia está pendiente (OQ-013).
- NFR-006: 100 % de las pruebas de conformidad aplicables de la RFC 7591, la RFC 7592 y OpenID Connect Dynamic Client Registration 1.0 en el alcance del MVP. La suite está pendiente (OQ-019).
- NFR-008: objetivo de disponibilidad, bloqueado por OQ-013.

Los requisitos no funcionales de seguridad ligados a una operación concreta están en sus historias: NFR-002, NFR-004, NFR-007 (formato del `client_id`) y NFR-009 (hash del registration access token) en [US-001](US-001-open-registration.md); NFR-009 (hash del initial access token) también en [US-015](US-015-issue-initial-access-token.md); NFR-003 y NFR-005 en [US-021](US-021-audit-trail.md).

## Criterios de aceptación

```gherkin
# language: es
Característica: Rendimiento y conformidad del registro

	# La carga de referencia bajo la que se mide el p95 depende de OQ-013.
	@NFR-001
	Esquema del escenario: Registro, lectura y actualización responden con p95 por debajo de 300 ms
		Dado el registro desplegado bajo la carga de referencia que defina OQ-013
		Cuando se ejecutan solicitudes válidas de <operación> de un cliente
		Entonces el percentil 95 del tiempo de respuesta medido en el servidor, sin red, es menor que 300 ms

		Ejemplos:
			| operación     |
			| registro      |
			| lectura       |
			| actualización |

	# La suite concreta de pruebas de conformidad depende de OQ-019.
	@NFR-006
	Escenario: El registro pasa todas las pruebas de conformidad aplicables al MVP
		Dado la suite de conformidad que defina OQ-019, limitada al alcance del MVP
		Cuando se ejecuta contra el registro desplegado
		Entonces pasa el 100 % de las pruebas aplicables de la RFC 7591, la RFC 7592 y OpenID Connect Dynamic Client Registration 1.0
```

> **Nota (NFR-008, bloqueado por OQ-013):** el objetivo de disponibilidad se definirá al resolver OQ-013. No hay escenario hasta entonces.

## Reglas de negocio aplicadas

- Ninguna regla de negocio propia.

## Notas de UX/UI

N/A — requisitos no funcionales de una API sin interfaz gráfica.

## Datos e interfaces

| Campo / endpoint / mensaje | Validación / formato | Notas |
|---|---|---|
| Endpoint de registro y endpoint de configuración del cliente | p95 < 300 ms en servidor, sin red | NFR-001; carga: OQ-013 |
| Suite de conformidad | 100 % de pruebas aplicables | NFR-006; suite: OQ-019 |
| Disponibilidad | Objetivo por definir | NFR-008; OQ-013 |

## Fuera del alcance de esta historia

- Almacenamiento del `client_secret` con hash, TLS, formato del `client_id` y hash del registration access token → [US-001](US-001-open-registration.md) (NFR-002, NFR-004, NFR-007, NFR-009)
- Hash del initial access token → [US-015](US-015-issue-initial-access-token.md) (NFR-009)
- Secretos fuera de la auditoría y retención indefinida → [US-021](US-021-audit-trail.md) (NFR-003, NFR-005)

## Preguntas abiertas

- OQ-013: carga de referencia del p95 de NFR-001 y objetivo de disponibilidad (bloquea la condición de NFR-001 y NFR-008).
- OQ-019: suite de pruebas de conformidad (bloquea la medición de NFR-006).

## Verificación INVEST

- [ ] **Independiente** — la conformidad completa depende de todas las historias del MVP.
- [x] **Negociable** — fija umbrales, no implementación.
- [x] **Valiosa** — garantiza interoperabilidad, rapidez y disponibilidad.
- [ ] **Estimable** — faltan la carga y el objetivo de disponibilidad (OQ-013) y la suite (OQ-019).
- [ ] **Pequeña** — su verificación abarca todo el contexto; puede dividirse por requisito al resolver las preguntas.
- [ ] **Comprobable** — ningún criterio es medible hasta resolver las preguntas abiertas.

## Definición de listo

- [x] Traza a ≥1 requisito del SPEC y todos existen en el SPEC.
- [ ] Los criterios de aceptación cubren el camino feliz, las alternativas y los errores o casos límite.
- [ ] Ninguna pregunta abierta bloquea esta historia.
- [x] Las dependencias están identificadas.
- [ ] Aprobada por el usuario o responsable de producto.

## Definición de terminado

- [ ] Todos los criterios de aceptación verificados.
- [ ] Pruebas automatizadas cubren los criterios de aceptación donde aplica.
- [ ] Matriz de trazabilidad del SPEC actualizada.
