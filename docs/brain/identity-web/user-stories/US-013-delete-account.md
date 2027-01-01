# US-013 — Borrar mi cuenta y cancelar el borrado

| Campo | Valor |
| --- | --- |
| Estado | `ready` (aprobada el 2027-01-01) |
| SPEC | [SPEC.md](../SPEC.md) |
| Requisitos cubiertos | FR-053, FR-054, FR-055 |
| Depende de | US-010 |

## Historia

**Como** usuario final
**quiero** borrar mi cuenta y poder arrepentirme
**para** decidir sobre mis datos personales.

## Contexto

Las reglas son de US-009 de `identity-and-accounts`: 30 días de gracia y un enlace de cancelación por correo. Borrar es una operación sensible (FR-047, US-011).

## Criterios de aceptación

```gherkin
# language: es
Característica: Borrado de la cuenta

	@FR-053
	Escenario: Borrar la cuenta
		Cuando la persona pide borrar su cuenta
		Entonces ve las consecuencias y la fecha de eliminación
		Y la cuenta se borra solo si lo confirma

	@FR-053
	Escenario: Administrador
		Dado un usuario administrador
		Cuando confirma el borrado de su cuenta
		Entonces ve que el motor lo rechazó
		Y la cuenta no cambia

	@FR-054
	Escenario: Cancelar el borrado
		Dado un enlace de cancelación válido
		Cuando la persona lo abre y confirma
		Entonces se muestra que la cuenta se recuperó

	@FR-054
	Escenario: Abrir el enlace no cancela
		Cuando la persona abre el enlace y no confirma
		Entonces la cuenta sigue en borrado

	@FR-054
	Escenario: Enlace usado o vencido
		Dado un enlace ya usado
		Cuando la persona lo confirma
		Entonces se muestra la pantalla de error

	@FR-055
	Escenario: El código no queda en la URL
		Cuando se abre el enlace de cancelación
		Entonces la URL visible deja de contener el código
```

## Reglas de negocio aplicadas

N/A — ninguna regla específica.

## Notas de UX/UI

El botón de borrar se distingue por texto y no solo por color.

## Datos e interfaces

| Dato / operación | Validación | Notas |
| --- | --- | --- |
| Código de cancelación | lo valida el motor | un solo uso |

## Fuera del alcance de esta historia

- Borrado hecho por un administrador → US-021 de `identity-and-accounts`

## Preguntas abiertas

Ninguna.
