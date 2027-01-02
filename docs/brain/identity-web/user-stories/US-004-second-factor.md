# US-004 — Confirmar con el segundo factor

| Campo | Valor |
| --- | --- |
| Estado | `ready` (aprobada el 2027-01-01) |
| SPEC | [SPEC.md](../SPEC.md) |
| Requisitos cubiertos | FR-019, FR-020, FR-021, FR-077 |
| Depende de | US-002 |

## Historia

**Como** usuario final
**quiero** confirmar mi identidad con un segundo factor
**para** que nadie entre solo con mi contraseña.

## Contexto

Las reglas son de US-004 de `authentication`.

## Criterios de aceptación

```gherkin
# language: es
Característica: Segundo factor

	@FR-019
	Escenario: Ofrecer solo lo inscrito
		Dado un usuario con código por correo y códigos de respaldo
		Cuando se muestra el segundo factor
		Entonces se ofrecen esos dos
		Y no se ofrece la app de códigos

	@FR-019
	Escenario: Código correcto
		Cuando la persona envía un código válido
		Entonces el flujo continúa

	@FR-019
	Escenario: Código incorrecto
		Cuando el motor rechaza el código
		Entonces se muestra el error
		Y se puede escribir otro

	@FR-020
	Escenario: Pedir un código por correo
		Cuando la persona pide un código por correo
		Entonces se confirma el envío y se muestra hasta cuándo vale

	@FR-021
	Escenario: Límite de envíos
		Cuando el motor rechaza el envío por límite
		Entonces se indica cuándo se puede pedir otro

	@FR-077
	Escenario: Escribir el código
		Dadas seis casillas vacías
		Cuando la persona escribe "4a9-2"
		Entonces las casillas muestran "4", "9" y "2"
		Y al pegar "492 039" se completan las seis
```

## Reglas de negocio aplicadas

N/A — ninguna regla específica.

## Notas de UX/UI

Un solo campo de código, con teclado numérico en móvil.

## Datos e interfaces

| Dato / operación | Validación | Notas |
| --- | --- | --- |
| Código TOTP o por correo | 6 dígitos | — |
| Código de respaldo | lo valida el motor | un solo uso |

## Fuera del alcance de esta historia

- Inscribir un factor → US-005

## Preguntas abiertas

Ninguna.
