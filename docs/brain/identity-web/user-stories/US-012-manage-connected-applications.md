# US-012 — Retirar el acceso de una aplicación

| Campo | Valor |
| --- | --- |
| Estado | `ready` (aprobada el 2027-01-01) |
| SPEC | [SPEC.md](../SPEC.md) |
| Requisitos cubiertos | FR-050, FR-051, FR-052 |
| Depende de | US-010 |

## Historia

**Como** usuario final
**quiero** ver qué aplicaciones tienen acceso y retirarlo
**para** dejar de compartir mis datos cuando quiera.

## Contexto

Las reglas son de US-006 de `consent-and-grants`.

## Criterios de aceptación

```gherkin
# language: es
Característica: Aplicaciones con acceso

	@FR-050
	Escenario: Ver las aplicaciones
		Dado el acceso de "Rutas" desde el 2027-01-01
		Cuando se abre «Mi cuenta»
		Entonces se muestra "Rutas" con su fecha y sus permisos

	@FR-050
	Escenario: Sin aplicaciones
		Dado un usuario sin accesos concedidos
		Cuando se abre «Mi cuenta»
		Entonces se indica que ninguna aplicación tiene acceso

	@FR-051
	Escenario: Retirar el acceso
		Cuando la persona pide retirar el acceso de "Rutas" y lo confirma
		Entonces "Rutas" desaparece de la lista

	@FR-051
	Escenario: Arrepentirse
		Cuando la persona pide retirar el acceso y no lo confirma
		Entonces nada cambia

	@FR-052
	Escenario: No se pueden consultar
		Dado que el motor no puede consultar las aplicaciones
		Cuando se abre «Mi cuenta»
		Entonces se muestra el perfil
		Y se indica que las aplicaciones no se pueden consultar ahora
```

## Reglas de negocio aplicadas

N/A — ninguna regla específica.

## Notas de UX/UI

La confirmación nombra la aplicación.

## Datos e interfaces

| Dato / operación | Validación | Notas |
| --- | --- | --- |
| Aplicaciones | las entrega el motor | — |

## Fuera del alcance de esta historia

- Dar acceso → US-009

## Preguntas abiertas

Ninguna.
