# US-010 — Ver y editar mi perfil

| Campo | Valor |
| --- | --- |
| Estado | `ready` (aprobada el 2027-01-01) |
| SPEC | [SPEC.md](../SPEC.md) |
| Requisitos cubiertos | FR-044, FR-045, FR-046, FR-075 |
| Depende de | US-001; US-026 de `identity-and-accounts` |

## Historia

**Como** usuario final
**quiero** ver y corregir mis datos
**para** mantener mi cuenta al día.

## Contexto

Las reglas son de US-006 de `identity-and-accounts`. Incluye la sesión de «Mi cuenta», que usan US-011 a US-013.

## Criterios de aceptación

```gherkin
# language: es
Característica: Perfil

	@FR-044
	Escenario: Entrar sin sesión
		Dado un navegador sin sesión de «Mi cuenta»
		Cuando abre "/account/email"
		Entonces inicia sesión por el flujo del motor
		Y vuelve a "/account/email"

	@FR-044
	Escenario: La sesión venció
		Dada una sesión de «Mi cuenta» vencida y la del motor abierta
		Cuando la persona guarda un cambio
		Entonces se renueva sin pedir credenciales
		Y se avisa que el cambio no se guardó

	@FR-075
	Escenario: El inicio de sesión no termina
		Dada una vuelta a "/account/callback" que el motor no puede aceptar
		Cuando el motor lleva el navegador a "/account/sign-in-failed"
		Entonces se indica que no se pudo iniciar la sesión
		Y solo se intenta de nuevo si la persona lo pide

	@FR-045
	Escenario: Ver los datos
		Cuando la persona abre "/account"
		Entonces ve su nombre, apellidos, alias, fecha de nacimiento, correo y teléfono

	@FR-046
	Escenario: Guardar cambios
		Cuando cambia su alias a "ana.r" y guarda
		Entonces ve "ana.r" y una confirmación

	@FR-046
	Escenario: Alias ocupado
		Cuando guarda un alias que usa otra cuenta
		Entonces el campo muestra el error
		Y los datos no cambian
```

## Reglas de negocio aplicadas

N/A — ninguna regla específica.

## Notas de UX/UI

La foto de perfil no aparece (PROP-005). Sigue el [prototipo](../../../assets/identity-web/mockups/README.md) aprobado.

## Datos e interfaces

| Dato / operación | Validación | Notas |
| --- | --- | --- |
| Perfil | sección 12 de `identity-and-accounts` | lo valida el motor |

## Fuera del alcance de esta historia

- Correo y contraseña → US-011

## Preguntas abiertas

Ninguna.
