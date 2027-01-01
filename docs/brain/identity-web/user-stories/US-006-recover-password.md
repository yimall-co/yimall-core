# US-006 — Recuperar la contraseña

| Campo | Valor |
| --- | --- |
| Estado | `ready` (aprobada el 2027-01-01) |
| SPEC | [SPEC.md](../SPEC.md) |
| Requisitos cubiertos | FR-026, FR-027, FR-028, FR-029, BR-007 |
| Depende de | US-001, US-004 |

## Historia

**Como** visitante
**quiero** fijar una contraseña nueva cuando olvidé la anterior
**para** volver a entrar sin pedir ayuda.

## Contexto

Las reglas son de US-009 de `authentication`.

## Criterios de aceptación

```gherkin
# language: es
Característica: Recuperación de contraseña

	@FR-026
	Escenario: Recuperación completa
		Dada una cuenta con segundo factor
		Cuando la persona completa correo, código, segundo factor y contraseña nueva
		Entonces vuelve a la aplicación con la sesión iniciada

	@FR-026
	Escenario: Cuenta sin segundo factor
		Dada una cuenta sin segundo factor
		Cuando el código es correcto
		Entonces se pide la contraseña nueva

	@FR-027 @BR-007
	Escenario: Correo sin cuenta
		Cuando la persona envía un correo sin cuenta
		Entonces ve el mismo mensaje que con una cuenta existente

	@FR-028
	Escenario: Contraseña que incumple las reglas
		Cuando el motor rechaza la contraseña nueva
		Entonces se marcan las reglas incumplidas

	@FR-029
	Escenario: Solicitud expirada al terminar
		Dado que la solicitud expiró durante la recuperación
		Cuando se guarda la contraseña nueva
		Entonces se confirma el cambio y se invita a volver a la aplicación
```

## Reglas de negocio aplicadas

- BR-007: ningún mensaje revela si un correo tiene cuenta.

## Notas de UX/UI

Las reglas de la contraseña están visibles antes de escribir.

## Datos e interfaces

| Dato / operación | Validación | Notas |
| --- | --- | --- |
| Código | 6 dígitos | — |
| Contraseña nueva | BR-010 de `authentication` | la valida el motor |

## Fuera del alcance de esta historia

- Cambiar la contraseña con sesión → US-011

## Preguntas abiertas

Ninguna.
