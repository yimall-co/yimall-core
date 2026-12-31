# US-013 — Saber cómo se tratan mis datos

| Campo | Valor |
| --- | --- |
| Estado | `draft` (aprobada el 2026-12-31; bloqueada por OQ-005) |
| SPEC | [SPEC.md](../SPEC.md) |
| Requisitos cubiertos | FR-048, BR-014 |
| Depende de | ninguna |

## Historia

**Como** cliente potencial
**quiero** leer cómo se usan mis datos y las condiciones del sitio
**para** decidir con información si los comparto.

## Contexto

El formulario pide datos personales. Los textos los redacta o revisa un abogado; esta historia no los define.

## Criterios de aceptación

```gherkin
# language: es
Característica: Páginas legales

	@FR-048
	Esquema del escenario: Páginas legales publicadas
		Cuando la persona abre "<ruta>"
		Entonces ve "<documento>" con su fecha de vigencia

		Ejemplos:
			| ruta              | documento                       |
			| /legal/privacidad | Política de tratamiento de datos |
			| /en/legal/privacy | Privacy policy                  |
			| /legal/terminos   | Términos de uso                 |
			| /en/legal/terms   | Terms of use                    |

	@BR-014
	Escenario: Conservación y encargados
		Cuando la persona abre "/legal/privacidad"
		Entonces ve que los contactos sin contrato se eliminan a los 12 meses
		Y qué servicio de correo procesa el formulario
```

## Reglas de negocio aplicadas

- BR-014: conservación de 12 meses, sujeta a revisión legal.

## Notas de UX/UI

Una columna de lectura, sin efectos.

## Datos e interfaces

N/A — no captura datos.

## Fuera del alcance de esta historia

- Casilla de autorización → US-006

## Preguntas abiertas

- OQ-005: responsable legal y redacción de los textos.
