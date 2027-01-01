# US-011 — Cambiar mi correo o mi contraseña

| Campo | Valor |
| --- | --- |
| Estado | `ready` (aprobada el 2027-01-01) |
| SPEC | [SPEC.md](../SPEC.md) |
| Requisitos cubiertos | FR-047, FR-048, FR-049 |
| Depende de | US-010 |

## Historia

**Como** usuario final
**quiero** cambiar mi correo o mi contraseña
**para** conservar el control de mi cuenta.

## Contexto

Son operaciones sensibles. Las reglas son de US-007 y US-008 de `identity-and-accounts`.

## Criterios de aceptación

```gherkin
# language: es
Característica: Cambios sensibles

	@FR-047
	Escenario: Autenticación antigua
		Dada una sesión iniciada hace 20 minutos
		Cuando la persona va a cambiar su contraseña
		Entonces se le pide autenticarse otra vez
		Y vuelve al cambio de contraseña

	@FR-048
	Escenario: Cambiar el correo
		Cuando pide cambiar su correo a "ana.r@example.com"
		Entonces se pide el código enviado a esa dirección
		Y el correo actual se mantiene hasta confirmarlo

	@FR-048
	Escenario: Confirmar el correo
		Cuando envía el código correcto
		Entonces «Mi cuenta» muestra "ana.r@example.com"

	@FR-048
	Escenario: El correo ya no está disponible
		Dado que otra cuenta tomó ese correo
		Cuando envía el código correcto
		Entonces ve «no se pudo cambiar el correo; inténtalo con otro»

	@FR-049
	Escenario: Cambiar la contraseña
		Cuando guarda una contraseña nueva válida
		Entonces se confirma el cambio
		Y se indica que se cerraron todas sus sesiones
```

## Reglas de negocio aplicadas

N/A — ninguna regla específica.

## Notas de UX/UI

Antes de cambiar la contraseña se advierte que se cerrarán las sesiones.

## Datos e interfaces

| Dato / operación | Validación | Notas |
| --- | --- | --- |
| Correo nuevo | formato de correo | — |
| Contraseña nueva | BR-010 de `authentication` | la valida el motor |

## Fuera del alcance de esta historia

- Recuperar una contraseña olvidada → US-006

## Preguntas abiertas

Ninguna.
