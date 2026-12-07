# US-019 — Responder a `consent-and-grants` si el navegador tiene sesión de un usuario

| Campo | Valor |
|---|---|
| Estado | `draft` (creada el 2026-12-06; pendiente de aprobación) |
| SPEC | [SPEC.md](../SPEC.md) |
| Requisitos cubiertos | FR-105 |
| Depende de | [US-006](US-006-session-lifecycle.md) |

## Historia

**Como** `consent-and-grants`
**quiero** preguntar si el navegador que llega a la pantalla de consentimiento tiene una sesión válida de un `sub` concreto
**para** mostrar la pantalla solo al usuario que se autenticó para esa solicitud pendiente.

## Contexto

La pantalla de consentimiento recibe el id de la solicitud pendiente y, además, comprueba la sesión del navegador: si no hay sesión válida o es de otro `sub`, muestra la página de error ([SPEC de consent-and-grants](../../consent-and-grants/SPEC.md) v0.2.0, FR-012). Un navegador puede tener varias sesiones válidas de cuentas distintas (BR-007), por eso `consent-and-grants` pregunta por un `sub` concreto y el servicio de autenticación responde solo sí o no (FR-105). Una sesión es válida mientras no se haya cerrado ni haya expirado (FR-048, FR-049).

## Criterios de aceptación

```gherkin
# language: es
Característica: Consulta de sesión para consent-and-grants

	Antecedentes:
		Dado el navegador A con la sesión válida "s-1" de la cuenta "u-1" y la sesión válida "s-2" de la cuenta "u-2"
		Y el navegador B sin sesiones

	@FR-105
	Esquema del escenario: Respuesta según las sesiones del navegador
		Cuando "consent-and-grants" pregunta si el navegador "<navegador>" tiene una sesión válida de "<sub>"
		Entonces el servicio de autenticación responde "<respuesta>"

		Ejemplos:
			| navegador | sub | respuesta |
			| A         | u-1 | sí        |
			| A         | u-2 | sí        |
			| A         | u-3 | no        |
			| B         | u-1 | no        |

	@FR-105
	Escenario: Una sesión expirada no cuenta como válida
		Dado que la sesión "s-1" de "u-1" en el navegador A expiró por inactividad
		Cuando "consent-and-grants" pregunta si el navegador A tiene una sesión válida de "u-1"
		Entonces el servicio de autenticación responde "no"

	@FR-105
	Escenario: Una sesión cerrada no cuenta como válida
		Dado que la sesión "s-2" de "u-2" en el navegador A se cerró
		Cuando "consent-and-grants" pregunta si el navegador A tiene una sesión válida de "u-2"
		Entonces el servicio de autenticación responde "no"
```

## Reglas de negocio aplicadas

- BR-006: vida de la sesión (inactividad y vida absoluta).
- BR-007: un navegador puede tener varias sesiones válidas.

## Notas de UX/UI

N/A — interfaz interna sin pantalla. La página de error la muestra `consent-and-grants` (FR-012 de ese contexto).

## Datos e interfaces

| Campo / endpoint / mensaje | Validación / formato | Notas |
|---|---|---|
| Consulta de `consent-and-grants` | navegador (su cookie de sesión) y `sub` | FR-105; FR-012 de `consent-and-grants` |
| Respuesta | sí o no | No devuelve el `sid` ni datos de la sesión |

## Fuera del alcance de esta historia

- Mostrar la pantalla de consentimiento o la página de error → `consent-and-grants` ([US-004](../../consent-and-grants/user-stories/US-004-consent-screen.md) de ese contexto)
- Creación, expiración y cierre de sesiones → [US-006](US-006-session-lifecycle.md), [US-007](US-007-logout.md)

## Preguntas abiertas

- ninguna

## Verificación INVEST

- [x] **Independiente** — sus dependencias están listadas.
- [x] **Negociable** — describe la necesidad, no la implementación.
- [x] **Valiosa** — impide que otro navegador o usuario acepte el consentimiento de una solicitud ajena.
- [x] **Estimable** — una consulta con respuesta sí o no.
- [x] **Pequeña** — cabe en una iteración.
- [x] **Comprobable** — cada criterio tiene valores concretos.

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
