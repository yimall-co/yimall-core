# US-007 — Recibir confirmación de que mi mensaje llegó

| Campo | Valor |
| --- | --- |
| Estado | `ready` |
| SPEC | [SPEC.md](../SPEC.md) |
| Requisitos cubiertos | FR-022, FR-023, FR-024, FR-025, FR-027, BR-003, BR-009, BR-013, NFR-010 |
| Depende de | US-006 |

## Historia

**Como** cliente potencial
**quiero** saber si mi mensaje se envió
**para** no quedarme esperando una respuesta que nunca llegará.

## Contexto

El portal no guarda los contactos, así que un fallo sin avisar significaría perderlos.

## Criterios de aceptación

```gherkin
# language: es
Característica: Entrega del contacto

	@FR-022 @FR-023 @BR-003
	Escenario: Envío correcto
		Dado un formulario válido
		Cuando la persona lo envía y el proveedor acepta el correo
		Entonces "hola@yimall.co" recibe todos los datos del formulario
		Y la persona ve la confirmación

	@FR-024 @BR-009
	Escenario: El proveedor falla
		Dado que el proveedor de correo no responde
		Cuando la persona envía un formulario válido
		Entonces ve que el mensaje no se envió
		Y conserva todo lo escrito
		Y puede continuar por WhatsApp o por "hola@yimall.co"

	@FR-025
	Escenario: Doble clic
		Dado un envío en curso
		Cuando la persona vuelve a activar el botón
		Entonces se envía un solo correo

	@FR-027 @BR-013
	Esquema del escenario: Envío automatizado
		Dado un envío que "<señal>"
		Cuando llega al portal
		Entonces no se envía ningún correo

		Ejemplos:
			| señal                                  |
			| llena el campo trampa                  |
			| se completa en 2 segundos              |
			| es el sexto en una hora desde la misma conexión |

	@NFR-010
	Escenario: Sin datos personales en los registros
		Cuando un envío termina, con éxito o con error
		Entonces los registros no contienen el nombre, el correo, el teléfono ni el mensaje
```

## Reglas de negocio aplicadas

- BR-003: destino oficial.
- BR-009: sin base de datos propia.
- BR-013: señales de un envío automatizado; sin retos visibles.

## Notas de UX/UI

Ver [mockups](../../../../assets/web/mockups/README.md). Tres estados: enviando, enviado y error. Cada uno se anuncia a los lectores de pantalla.

## Datos e interfaces

Servicio de envío: ver [WEB-ADR-012](../../../../adr/web/WEB-ADR-012-deliver-contact-form-through-an-email-service.md).

## Fuera del alcance de esta historia

- Guardar los contactos → PROP-002

## Preguntas abiertas

- Ninguna.
