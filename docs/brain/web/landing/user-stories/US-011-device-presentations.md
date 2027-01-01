# US-011 — Usar una versión pensada para mi dispositivo

| Campo | Valor |
| --- | --- |
| Estado | `ready` |
| SPEC | [SPEC.md](../SPEC.md) |
| Requisitos cubiertos | FR-039, FR-040, FR-041, FR-042, NFR-011 |
| Depende de | ninguna |

## Historia

**Como** cliente potencial
**quiero** recibir una versión pensada para mi teléfono, tableta o computador
**para** navegar con comodidad y sin descargar lo que no uso.

## Contexto

La decisión y sus riesgos están en [WEB-ADR-014](../../../../adr/web/WEB-ADR-014-adapt-composition-to-viewport-width.md). El tipo de dispositivo define la composición, nunca el contenido.

## Criterios de aceptación

```gherkin
# language: es
Característica: Presentación por dispositivo

	@FR-039
	Esquema del escenario: Una sola presentación
		Cuando un "<dispositivo>" solicita "/"
		Entonces recibe la presentación "<presentación>"
		Y no descarga el código propio de las otras dos

	@FR-039
	Escenario: Redimensionar la ventana
		Dado la presentación de escritorio
		Cuando la ventana pasa a 390 px de ancho
		Entonces se muestra la presentación móvil
		Y las respuestas del formulario se conservan

		Ejemplos:
			| dispositivo         | presentación |
			| iPhone              | móvil        |
			| tableta Android     | tableta      |
			| computador Windows  | escritorio   |

	@FR-040
	Escenario: Dispositivo no identificado
		Cuando llega una solicitud sin agente de usuario
		Entonces recibe la presentación móvil

	@FR-041
	Escenario: Paridad de contenido
		Cuando se comparan las tres presentaciones de "/"
		Entonces tienen la misma URL, textos, enlaces, metadatos y datos estructurados

	@FR-042
	Esquema del escenario: Anchos inesperados
		Dado la presentación de escritorio
		Cuando la ventana mide <ancho> px de ancho
		Entonces todo el contenido se puede leer y usar
		Y la página no se desplaza en horizontal

		Ejemplos:
			| ancho |
			| 320   |
			| 820   |
			| 1440  |

	@NFR-011
	Esquema del escenario: Navegadores admitidos
		Dado la penúltima versión de "<navegador>"
		Cuando la persona recorre "/" y envía un contacto
		Entonces todas las funciones responden

		Ejemplos:
			| navegador |
			| Chrome    |
			| Edge      |
			| Firefox   |
			| Safari    |
```

## Reglas de negocio aplicadas

N/A — ninguna regla específica.

## Notas de UX/UI

Ver [mockups](../../../../assets/web/mockups/README.md). iPadOS se identifica por defecto como Mac: recibe la presentación de escritorio, que debe poder usarse con el dedo.

## Datos e interfaces

N/A — no captura datos.

## Fuera del alcance de esta historia

- Preferencias de accesibilidad → US-015

## Preguntas abiertas

- Ninguna.
