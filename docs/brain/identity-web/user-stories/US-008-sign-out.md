# US-008 — Cerrar la sesión

| Campo | Valor |
| --- | --- |
| Estado | `ready` (aprobada el 2027-01-01) |
| SPEC | [SPEC.md](../SPEC.md) |
| Requisitos cubiertos | FR-036, FR-037, FR-038, FR-074 |
| Depende de | US-001 |

## Historia

**Como** usuario final
**quiero** confirmar qué sesión cierro
**para** no dejar mi cuenta abierta ni cerrar otra por error.

## Contexto

La aplicación pide el cierre al motor y este redirige a la pantalla (US-007 de `authentication`).

## Criterios de aceptación

```gherkin
# language: es
Característica: Cierre de sesión

	@FR-036
	Escenario: Confirmar el cierre
		Dada la sesión de "ana@example.com"
		Cuando la aplicación pide cerrarla
		Entonces se muestra la cuenta y se pide confirmación

	@FR-036
	Escenario: No cerrar
		Cuando la persona rechaza el cierre
		Entonces la sesión sigue abierta
		Y el navegador sigue la dirección de retorno si la hay

	@FR-037
	Escenario: Varias sesiones
		Dadas dos sesiones y ninguna indicada por la aplicación
		Cuando se abre la pantalla
		Entonces se pide elegir cuál cerrar

	@FR-038
	Escenario: Cierre sin retorno
		Dado un cierre sin dirección de retorno
		Cuando la persona lo confirma
		Entonces se muestra que la sesión se cerró

	@FR-074
	Escenario: La aplicación no registró a dónde volver
		Dado un cierre pedido por una aplicación sin dirección de retorno registrada
		Cuando la persona lo confirma
		Entonces el motor la lleva a "/signin/signed-out"
		Y se muestra que la sesión se cerró
```

## Reglas de negocio aplicadas

N/A — ninguna regla específica.

## Notas de UX/UI

La pregunta es «¿Cerrar sesión?».

## Datos e interfaces

| Dato / operación | Validación | Notas |
| --- | --- | --- |
| Sesiones | las entrega el motor | — |

## Fuera del alcance de esta historia

- Cerrar sesiones de otros dispositivos

## Preguntas abiertas

Ninguna.
