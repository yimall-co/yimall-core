# US-010 — Encontrar a Yimall en los buscadores

| Campo | Valor |
| --- | --- |
| Estado | `draft` (aprobada el 2026-12-31; bloqueada por OQ-009) |
| SPEC | [SPEC.md](../SPEC.md) |
| Requisitos cubiertos | FR-032, FR-033, FR-034, FR-035, FR-036, FR-037, FR-038, BR-001 |
| Depende de | US-009 |

## Historia

**Como** cliente potencial
**quiero** encontrar en un buscador la página de Yimall que responde a lo que necesito
**para** descubrir la empresa sin conocerla antes.

## Contexto

La historia cubre lo que controla el portal. La posición final también depende de factores externos.

## Criterios de aceptación

```gherkin
# language: es
Característica: Visibilidad en buscadores

	@FR-032
	Escenario: Metadatos propios
		Cuando se comparan todas las páginas publicadas
		Entonces ningún título ni descripción se repite
		Y cada página declara su propia URL canónica

	@FR-033
	Escenario: Versiones de idioma
		Cuando un buscador lee "/servicios/software"
		Entonces encuentra "hreflang" para "es", "en" y "x-default"
		Y "/en/services/software" declara las mismas tres versiones

	@FR-034
	Escenario: Mapa del sitio
		Dado un caso publicado y otro en borrador
		Cuando un buscador lee el mapa del sitio
		Entonces encuentra el caso publicado en ambos idiomas
		Y no encuentra el borrador

	@FR-035 @BR-001
	Escenario: Datos estructurados
		Cuando se validan los datos estructurados de una página publicada
		Entonces no hay errores
		Y todo lo que describen es visible en la página

	@FR-036
	Escenario: Compartir una página
		Cuando alguien comparte "/servicios/marketing"
		Entonces la vista previa muestra el título, la descripción y la imagen de esa página

	@FR-037
	Escenario: Lectura sin JavaScript
		Dado un lector que no ejecuta JavaScript
		Cuando abre "/"
		Entonces obtiene el título, los servicios y los enlaces

	@FR-038
	Escenario: Dirección inexistente
		Cuando se solicita "/no-existe"
		Entonces la respuesta tiene código 404
		Y la página enlaza al inicio
```

## Reglas de negocio aplicadas

- BR-001: los datos estructurados tampoco incluyen datos inventados.

## Notas de UX/UI

N/A — solo la página 404 tiene interfaz; ver [mockups](../../../../assets/web/mockups/README.md).

## Datos e interfaces

N/A — no captura datos.

## Fuera del alcance de esta historia

- Blog → PROP-001

## Preguntas abiertas

- OQ-009: palabras clave prioritarias.
