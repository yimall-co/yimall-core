# US-007 — Crear una cuenta

| Campo | Valor |
| --- | --- |
| Estado | `ready` (re-aprobada el 2027-01-01) |
| SPEC | [SPEC.md](../SPEC.md) |
| Requisitos cubiertos | FR-030, FR-031, FR-032, FR-033, FR-034, FR-035, FR-068, FR-069, FR-070, FR-071, BR-007 |
| Depende de | US-001 |

## Historia

**Como** visitante
**quiero** crear mi cuenta Yimall y verificar mi correo
**para** usar las aplicaciones de Yimall.

## Contexto

Las reglas son de US-001 a US-004 de `identity-and-accounts`. La API ya existe; nunca hubo pantalla. El alta no inicia sesión (BR-027 de ese contexto).

## Criterios de aceptación

```gherkin
# language: es
Característica: Autorregistro

	@FR-030
	Escenario: Formulario de registro
		Cuando la persona elige "crear cuenta" o la aplicación pide "prompt=create"
		Entonces se muestra el registro con sus campos obligatorios y opcionales

	@FR-031
	Escenario: Términos y política de datos
		Cuando se muestra el registro
		Entonces enlaza las versiones vigentes de los términos y de la política de datos

	@FR-032
	Escenario: Pedir el código
		Cuando el motor acepta el registro de "ana@example.com"
		Entonces se pide el código enviado al correo
		Y se puede pedir otro

	@FR-032 @BR-007
	Escenario: Correo que ya tiene cuenta
		Cuando la persona se registra con un correo que ya tiene cuenta
		Entonces ve la misma pantalla que en un alta nueva

	@FR-033
	Escenario: Verificado con solicitud vigente
		Dada la solicitud "req-1" vigente
		Cuando el código es correcto
		Entonces se muestra el inicio de sesión de "req-1"

	@FR-034
	Escenario: Verificado sin solicitud vigente
		Dado que la solicitud expiró
		Cuando el código es correcto
		Entonces se confirma el alta y se invita a volver a la aplicación

	@FR-035
	Escenario: Ya tengo cuenta
		Dada la solicitud "req-1" vigente
		Cuando la persona elige "ya tengo cuenta"
		Entonces se muestra el inicio de sesión de "req-1"

	@FR-035
	Escenario: Ya tengo cuenta sin solicitud
		Dado que no hay una solicitud vigente
		Cuando la persona elige "ya tengo cuenta"
		Entonces se abre «Mi cuenta»

	@FR-068
	Escenario: Cinco pasos
		Cuando la persona escribe su correo y continúa
		Entonces ve «Paso 2 de 5» y se le pide solo el nombre y los apellidos

	@FR-069
	Escenario: Volver sin perder datos
		Dada una persona en el paso 4
		Cuando vuelve al paso 2 y avanza otra vez
		Entonces cada paso conserva lo que escribió

	@FR-070
	Escenario: Fecha sin texto libre
		Cuando la persona elige febrero de 1995
		Entonces la lista de días llega hasta 28
		Y ningún campo de la fecha admite texto libre

	@FR-070
	Escenario: Fecha incompleta o menor de edad
		Cuando la persona continúa sin elegir el mes, o con menos de 18 años
		Entonces ve un solo mensaje bajo la fecha
		Y el mensaje desaparece al corregirla

	@FR-071
	Escenario: El motor rechaza un dato
		Dado que el alias "ana.r" ya está en uso
		Cuando la persona crea la cuenta
		Entonces vuelve al paso del alias con el error al lado
		Y conserva lo demás
```

## Reglas de negocio aplicadas

- BR-007: ningún mensaje revela si un correo tiene cuenta.

## Notas de UX/UI

Pantalla «Crear cuenta» del [prototipo](../../../assets/identity-web/mockups/README.md). Los campos opcionales se marcan como opcionales.

## Datos e interfaces

| Dato / operación | Validación | Notas |
| --- | --- | --- |
| Datos del alta | sección 12 de `identity-and-accounts` | los valida el motor |
| Código | 6 dígitos | solo vale en el mismo navegador |

## Fuera del alcance de esta historia

- Completar un alta por invitación → PROP-003

## Preguntas abiertas

Ninguna.
