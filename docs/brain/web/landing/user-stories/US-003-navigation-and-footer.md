# US-003 — Moverme por el portal y llegar al contacto

| Campo | Valor |
| --- | --- |
| Estado | `ready` |
| SPEC | [SPEC.md](../SPEC.md) |
| Requisitos cubiertos | FR-008, FR-009, BR-002, BR-003 |
| Depende de | ninguna |

## Historia

**Como** cliente potencial
**quiero** tener a mano la navegación y la acción principal en cualquier página
**para** llegar a lo que busco o escribirle a Yimall sin volver al inicio.

## Contexto

La navegación y el pie son comunes a todas las páginas. En móvil, los enlaces se abren en un panel inferior.

## Criterios de aceptación

```gherkin
# language: es
Característica: Navegación y pie

	@FR-008
	Escenario: Navegación con las secciones publicadas
		Dado que no hay casos ni productos publicados
		Cuando la persona abre cualquier página
		Entonces la navegación muestra el elemento distintivo, el cambio de idioma y "Cuéntanos tu proyecto"
		Y no muestra "Servicios", "Trabajo" ni "Productos"

	@FR-008
	Escenario: Menú en la presentación móvil
		Dado la presentación móvil
		Cuando la persona abre el menú
		Entonces ve los mismos enlaces que en escritorio
		Y puede cerrarlo con un gesto, con un botón o con la tecla Escape

	@FR-009 @BR-003
	Escenario: Pie de página
		Cuando la persona llega al final de cualquier página
		Entonces ve el logo completo, "hola@yimall.co", WhatsApp, la política de datos, los términos de uso y el cambio de idioma
```

## Reglas de negocio aplicadas

- BR-002: nombre único de la acción principal.
- BR-003: únicos datos oficiales.

## Notas de UX/UI

Ver [mockups](../../../../assets/web/mockups/README.md). Navegación translúcida con versión opaca. El elemento distintivo mide 36 px, enlaza al inicio y tiene el nombre accesible «Yimall». El logo horizontal del pie mide 180 px de ancho o más. En móvil y tableta, la barra flotante va abajo, al alcance del pulgar.

## Datos e interfaces

N/A — no captura datos.

## Fuera del alcance de esta historia

- Enlace de WhatsApp → US-008
- Cambio de idioma → US-009

## Preguntas abiertas

- Ninguna.
