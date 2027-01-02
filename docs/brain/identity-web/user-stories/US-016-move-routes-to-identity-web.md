# US-016 — Pasar las pantallas del motor a la interfaz

| Campo | Valor |
| --- | --- |
| Estado | `ready` (aprobada el 2027-01-01) |
| SPEC | [SPEC.md](../SPEC.md) |
| Requisitos cubiertos | FR-065, BR-008 |
| Depende de | US-001 a US-015; US-024 de `audit-and-security` |

## Historia

**Como** operador
**quiero** que solo la interfaz muestre las pantallas
**para** cambiarlas sin publicar el motor.

## Contexto

Las rutas públicas no cambian: el proxy decide quién responde. El paso se hizo por grupos de rutas, reversible, y terminó el 2027-01-01 con el retiro de las pantallas del motor, aprobado por el usuario. Los escenarios del paso reversible (FR-064) se retiraron con él.

## Criterios de aceptación

```gherkin
# language: es
Característica: Paso a la interfaz

	@FR-065
	Escenario: Retirar las pantallas del motor
		Dados los tres grupos en la interfaz y el retiro aprobado
		Cuando se publica la versión nueva del motor
		Entonces el motor no sirve más HTML que la página de error
```

## Reglas de negocio aplicadas

- BR-008: el paso terminó; volver atrás es publicar la versión anterior de la interfaz.

## Notas de UX/UI

N/A — sin pantalla.

## Datos e interfaces

| Dato / operación | Validación | Notas |
| --- | --- | --- |
| Reparto de rutas | tabla de ADR-006 | configuración del proxy |

## Fuera del alcance de esta historia

- Elegir la infraestructura → ADR-006

## Preguntas abiertas

Ninguna.
