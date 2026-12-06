# US-016 — Pasar al autorregistro y volver

| Campo | Valor |
|---|---|
| Estado | `ready` (aprobada el 2026-12-06) |
| SPEC | [SPEC.md](../SPEC.md) |
| Requisitos cubiertos | FR-093, FR-094, FR-095, FR-104, BR-032 |
| Depende de | [US-001](US-001-authorization-contract.md), [US-003](US-003-password-login.md) |

## Historia

**Como** usuario final
**quiero** llegar al alta desde el inicio de sesión o desde la aplicación y volver después
**para** terminar en la aplicación que quería usar.

## Contexto

`identity-and-accounts` muestra el alta y devuelve el navegador con la misma solicitud pendiente. Como esa solicitud conserva `prompt=create`, al volver no se cede otra vez el control.

## Criterios de aceptación

```gherkin
# language: es
Característica: Paso al autorregistro

	Antecedentes:
		Dado la solicitud pendiente vigente "req-1"

	@FR-093 @BR-032
	Escenario: Enlace «crear cuenta»
		Cuando el usuario elige «crear cuenta» en el inicio de sesión
		Entonces el control pasa al autorregistro de "identity-and-accounts" con "req-1"

	@FR-094 @BR-032
	Esquema del escenario: prompt=create
		Dado "req-1" trae "prompt=create" y el navegador <sesión>
		Cuando se procesa "req-1"
		Entonces el control pasa al autorregistro sin mostrar el inicio de sesión

		Ejemplos:
			| sesión                          |
			| no tiene sesiones               |
			| tiene una sesión válida de "u-7" |

	@FR-095 @BR-032
	Escenario: Volver de un alta verificada
		Dado "req-1" trae "prompt=create"
		Cuando el navegador vuelve de un autorregistro verificado con "req-1"
		Entonces se muestra el inicio de sesión
		Y no se cede otra vez el control al autorregistro

	@FR-104 @BR-032
	Escenario: Volver con «ya tengo cuenta / iniciar sesión»
		Dado "req-1" trae "prompt=create"
		Y el visitante está en el autorregistro de "identity-and-accounts" con "req-1"
		Cuando elige «ya tengo cuenta / iniciar sesión»
		Entonces se muestra el inicio de sesión de "req-1"
		Y no se cede otra vez el control al autorregistro
```

## Reglas de negocio aplicadas

- BR-032: se llega por «crear cuenta» o `prompt=create`; el alta no crea una sesión; «ya tengo cuenta / iniciar sesión» vuelve al inicio de sesión de la misma solicitud.

## Notas de UX/UI

Enlace «crear cuenta» en la pantalla «Inicio de sesión».

## Datos e interfaces

| Campo / endpoint / mensaje | Validación / formato | Notas |
|---|---|---|
| Solicitud pendiente | identificador opaco | Se conserva en la ida y en la vuelta |

## Fuera del alcance de esta historia

- Formulario y verificación del alta → `identity-and-accounts`, [US-001](../../identity-and-accounts/user-stories/US-001-self-registration.md) y [US-002](../../identity-and-accounts/user-stories/US-002-email-verification.md)

## Preguntas abiertas

- ninguna

## Verificación INVEST

- [x] **Independiente** — sus dependencias están listadas.
- [x] **Negociable** — describe la necesidad, no la implementación.
- [x] **Valiosa** — aporta el beneficio descrito al actor.
- [x] **Estimable** — reglas y contratos definidos.
- [x] **Pequeña** — cabe en una iteración.
- [x] **Comprobable** — cada criterio se verifica con pruebas.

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
