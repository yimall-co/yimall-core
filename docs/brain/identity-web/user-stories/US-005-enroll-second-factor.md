# US-005 — Inscribir un segundo factor al entrar

| Campo | Valor |
| --- | --- |
| Estado | `ready` (aprobada el 2027-01-01) |
| SPEC | [SPEC.md](../SPEC.md) |
| Requisitos cubiertos | FR-022, FR-023, FR-024, FR-025, BR-003 |
| Depende de | US-002 |

## Historia

**Como** usuario final
**quiero** inscribir un segundo factor cuando la aplicación lo exige
**para** entrar y quedar protegido en adelante.

## Contexto

Las reglas son de US-005 de `authentication`. El secreto y los códigos de respaldo se muestran una sola vez.

## Criterios de aceptación

```gherkin
# language: es
Característica: Inscripción de un factor

	@FR-022
	Escenario: Elegir el factor
		Cuando el paso es inscribir un factor
		Entonces se ofrecen la app de códigos y el código por correo

	@FR-022
	Escenario: Inscribir el correo
		Cuando la persona elige el correo y confirma con el código recibido
		Entonces el factor queda inscrito

	@FR-023
	Escenario: Inscribir la app de códigos
		Cuando la persona elige la app de códigos
		Entonces ve el secreto como código QR y como texto
		Y confirma con un código de la app

	@FR-024 @BR-003
	Escenario: El secreto no sale de la página
		Cuando se dibuja el código QR
		Entonces ninguna petición lleva el secreto

	@FR-025
	Escenario: Guardar los códigos de respaldo
		Dados los 10 códigos de respaldo recibidos
		Cuando la persona los copia y confirma que los guardó
		Entonces el flujo continúa
		Y los códigos no se vuelven a mostrar

	@FR-025
	Escenario: Sin confirmar
		Dados los 10 códigos en pantalla
		Cuando la persona no ha confirmado que los guardó
		Entonces no puede continuar
```

## Reglas de negocio aplicadas

- BR-003: sin tokens en la interfaz; los secretos que muestra viven solo en memoria.

## Notas de UX/UI

El texto del secreto se agrupa para copiarlo a mano.

## Datos e interfaces

| Dato / operación | Validación | Notas |
| --- | --- | --- |
| Secreto TOTP | URI `otpauth` | solo en memoria |
| Códigos de respaldo | 10 | solo en memoria |

## Fuera del alcance de esta historia

- Gestionar factores desde «Mi cuenta» → PROP-006 de `authentication`

## Preguntas abiertas

Ninguna.
