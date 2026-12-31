# US-006 — Contar mi proyecto paso a paso

| Campo | Valor |
| --- | --- |
| Estado | `ready` |
| SPEC | [SPEC.md](../SPEC.md) |
| Requisitos cubiertos | FR-020, FR-021, FR-026, FR-052, FR-053, FR-054, FR-055, FR-056, BR-002, BR-010 |
| Depende de | ninguna |

## Historia

**Como** cliente potencial
**quiero** contar mi proyecto respondiendo una pregunta a la vez
**para** iniciar la conversación sin enfrentarme a un formulario largo.

## Contexto

El orden de los pasos y los campos están en la sección 12 de la SPEC. La decisión y la investigación están en [WEB-ADR-009](../../../../adr/web/WEB-ADR-009-ask-one-question-per-step-in-contact.md). El envío y sus fallos se tratan en US-007.

## Criterios de aceptación

```gherkin
# language: es
Característica: Formulario de contacto por pasos

	@FR-020 @FR-052
	Esquema del escenario: Una pregunta por paso
		Dado que la persona respondió los pasos anteriores
		Cuando llega al paso <paso>
		Entonces ve "Paso <paso> de 5"
		Y la única respuesta obligatoria es "<dato>"

		Ejemplos:
			| paso | dato                  |
			| 1    | servicio de interés   |
			| 2    | nombre                |
			| 3    | mensaje               |
			| 4    | correo                |
			| 5    | autorización de datos |

	@FR-020
	Escenario: Opciones del primer paso
		Cuando la persona llega al paso 1
		Entonces puede elegir una opción entre "Lanzar", "Construir", "Contar" y "Vender"
		Y "Lanzar" indica que incluye las tres cosas

	@FR-053
	Escenario: Avanzar con el teclado
		Dado que la persona escribió "Ana" en el paso 2
		Cuando pulsa Enter
		Entonces ve el paso 3 con la pregunta "Ana, ¿qué tienes en mente?"
		Y el foco está en el campo del mensaje

	@FR-021
	Esquema del escenario: Respuesta que no es válida
		Dado que la persona está en el paso <paso> con el valor "<valor>"
		Cuando intenta avanzar
		Entonces sigue en el paso <paso>
		Y ve un mensaje que explica cómo corregirlo
		Y el campo conserva "<valor>"

		Ejemplos:
			| paso | valor |
			| 1    |       |
			| 2    |       |
			| 3    |       |
			| 4    | ana@  |

	@FR-021
	Escenario: Mensaje demasiado largo
		Dado que la persona escribió 2.012 caracteres en el paso 3
		Cuando intenta avanzar
		Entonces ve que le sobran 12 caracteres
		Y el texto se conserva completo

	@FR-021
	Esquema del escenario: Teléfono opcional
		Dado que la persona escribió el teléfono "<teléfono>" en el paso 5
		Cuando envía el formulario
		Entonces el teléfono "<resultado>"

		Ejemplos:
			| teléfono         | resultado      |
			|                  | se acepta      |
			| +57 300 123 4567 | se acepta      |
			| 12345            | pide corrección |

	@FR-054
	Escenario: Corregir desde la revisión
		Dado que la persona está en el paso 5
		Cuando edita su idea y vuelve a avanzar
		Entonces el nombre, el correo y el servicio siguen como los dejó

	@FR-020
	Escenario: Datos opcionales
		Dado que la persona está en el paso 5
		Cuando activa "Agregar empresa o teléfono"
		Entonces ve ambos campos marcados como opcionales

	@FR-026
	Escenario: Autorización explícita
		Cuando la persona llega al paso 5
		Entonces la casilla de autorización está desmarcada
		Y tiene un enlace a la política de datos

	@FR-055 @BR-010
	Escenario: Las piezas se acercan
		Cuando la persona avanza un paso
		Entonces las piezas del símbolo quedan más cerca
		Y el texto "Paso N de 5" comunica el mismo avance

	@FR-056
	Escenario: Sin JavaScript
		Dado un navegador que no ejecuta JavaScript
		Cuando la persona llega al contacto
		Entonces ve todos los campos en un solo formulario
```

## Reglas de negocio aplicadas

- BR-002: el botón de envío dice «Cuéntanos tu proyecto».
- BR-010: el avance también se comunica con texto.

## Notas de UX/UI

Ver [mockups](../../../../assets/web/mockups/README.md). El mango aparece solo en el botón del paso 5 y, tras el envío, en el bloque central del símbolo ilustrado.

## Datos e interfaces

Ver la sección 12 de la SPEC.

## Fuera del alcance de esta historia

- Entrega del correo → US-007

## Preguntas abiertas

- Ninguna.
