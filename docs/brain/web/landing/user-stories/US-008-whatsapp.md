# US-008 — Escribir a Yimall por WhatsApp

| Campo | Valor |
| --- | --- |
| Estado | `draft` (aprobada el 2026-12-31; bloqueada por OQ-002) |
| SPEC | [SPEC.md](../SPEC.md) |
| Requisitos cubiertos | FR-028 |
| Depende de | ninguna |

## Historia

**Como** cliente potencial
**quiero** abrir una conversación de WhatsApp con Yimall
**para** resolver una duda sin llenar un formulario.

## Contexto

Es el segundo canal de contacto y la alternativa cuando el formulario falla.

## Criterios de aceptación

```gherkin
# language: es
Característica: Contacto por WhatsApp

	@FR-028
	Escenario: Abrir la conversación
		Cuando la persona activa WhatsApp en el contacto o en el pie
		Entonces se abre una conversación con el número oficial de Yimall
```

## Reglas de negocio aplicadas

N/A — ninguna regla específica.

## Notas de UX/UI

Ver [mockups](../../../../assets/web/mockups/README.md). El enlace dice «WhatsApp» y no depende solo del ícono.

## Datos e interfaces

| Enlace | Validación | Notas |
| --- | --- | --- |
| WhatsApp | Número oficial | OQ-002 |

## Fuera del alcance de esta historia

- Respuestas automáticas
- Medición del clic → US-014

## Preguntas abiertas

- OQ-002: número oficial y mensaje inicial.
