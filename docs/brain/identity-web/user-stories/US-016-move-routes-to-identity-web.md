# US-016 — Pasar las pantallas del motor a la interfaz

| Campo | Valor |
| --- | --- |
| Estado | `ready` (aprobada el 2027-01-01) |
| SPEC | [SPEC.md](../SPEC.md) |
| Requisitos cubiertos | FR-064, FR-065, BR-008 |
| Depende de | US-001 a US-015; US-024 de `audit-and-security` |

## Historia

**Como** operador
**quiero** pasar cada grupo de pantallas a la interfaz y poder devolverlo
**para** publicar el cambio sin dejar a nadie sin acceso.

## Contexto

Las rutas públicas no cambian: el proxy decide quién responde. US-024 de `audit-and-security` va antes: sin ella, el bloqueo por IP afectaría a todos.

## Criterios de aceptación

```gherkin
# language: es
Característica: Paso a la interfaz

	@FR-064
	Escenario: Pasar un grupo
		Dado que "/signin" lo responde el motor
		Cuando el operador lo pasa a la interfaz
		Entonces "/signin" muestra la interfaz
		Y "/consent/requests" y "/account" siguen en el motor

	@FR-064 @BR-008
	Escenario: Devolver un grupo
		Dado que "/signin" lo responde la interfaz
		Cuando el operador lo devuelve al motor
		Entonces las personas pueden iniciar sesión con las pantallas del motor

	@FR-065
	Escenario: Retirar las pantallas del motor
		Dados los tres grupos en la interfaz y el retiro aprobado
		Cuando se publica la versión nueva del motor
		Entonces el motor no sirve más HTML que la página de error
```

## Reglas de negocio aplicadas

- BR-008: paso por grupos de rutas, reversible mientras el motor conserve sus pantallas.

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
