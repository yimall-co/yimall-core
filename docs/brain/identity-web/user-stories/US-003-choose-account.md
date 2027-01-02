# US-003 — Elegir con qué cuenta continuar

| Campo | Valor |
| --- | --- |
| Estado | `ready` (aprobada el 2027-01-01) |
| SPEC | [SPEC.md](../SPEC.md) |
| Requisitos cubiertos | FR-015, FR-016 |
| Depende de | US-001 |

## Historia

**Como** usuario final
**quiero** elegir entre las cuentas abiertas en mi navegador
**para** entrar con la correcta sin escribir la contraseña otra vez.

## Contexto

El navegador puede tener hasta 5 sesiones (BR-007 de `authentication`).

## Criterios de aceptación

```gherkin
# language: es
Característica: Selección de cuenta

	@FR-015
	Escenario: Elegir una cuenta abierta
		Dadas las sesiones de "ana@example.com" y "equipo@example.com"
		Cuando la persona elige "ana@example.com"
		Entonces el flujo sigue con esa cuenta

	@FR-015
	Escenario: Usar otra cuenta
		Cuando la persona elige "usar otra cuenta"
		Entonces se muestra el inicio de sesión sin correo sugerido

	@FR-016
	Escenario: Límite de cuentas
		Dadas 5 sesiones abiertas
		Cuando la persona inicia sesión con una sexta cuenta
		Entonces se le pide cerrar una
		Y al elegirla el flujo continúa
```

## Reglas de negocio aplicadas

N/A — ninguna regla específica.

## Notas de UX/UI

Lista de botones con el correo de cada cuenta.

## Datos e interfaces

| Dato / operación | Validación | Notas |
| --- | --- | --- |
| Cuentas | hasta 5 | las entrega el motor |

## Fuera del alcance de esta historia

- Cerrar sesión desde una aplicación → US-008

## Preguntas abiertas

Ninguna.
