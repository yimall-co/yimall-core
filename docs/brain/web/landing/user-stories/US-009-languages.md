# US-009 — Leer el portal en español o en inglés

| Campo | Valor |
| --- | --- |
| Estado | `ready` |
| SPEC | [SPEC.md](../SPEC.md) |
| Requisitos cubiertos | FR-029, FR-030, FR-031, FR-065, FR-067, BR-008 |
| Depende de | ninguna |

## Historia

**Como** cliente potencial
**quiero** leer el portal en mi idioma
**para** entender la oferta sin traducirla.

## Contexto

El español vive en la raíz y el inglés en `/en`. El portal sugiere el otro idioma, pero nunca cambia solo.

## Criterios de aceptación

```gherkin
# language: es
Característica: Idiomas

	@FR-029
	Esquema del escenario: Idioma de cada dirección
		Cuando la persona abre "<ruta>"
		Entonces la página está en "<idioma>"

		Ejemplos:
			| ruta | idioma  |
			| /    | español |
			| /en  | inglés  |

	@FR-030 @BR-008
	Escenario: Cambiar de idioma en una página interna
		Dado que la persona está en "/servicios/software"
		Cuando elige inglés
		Entonces abre "/en/services/software"

	@FR-030
	Escenario: Cambiar de idioma sin recargar
		Dado que la persona respondió el primer paso del formulario
		Cuando elige "English" con el selector
		Entonces la página pasa a inglés sin recargarse
		Y conserva la posición y sus respuestas

	@FR-030
	Escenario: Reconocer el idioma actual
		Cuando la persona abre "/en"
		Entonces el selector marca "English" como idioma actual
		Y ofrece "Español" como un enlace a "/"

	@FR-031
	Escenario: Sugerencia sin redirección
		Dado un navegador con inglés como idioma preferido
		Cuando la persona abre "/"
		Entonces ve la página en español
		Y una sugerencia para verla en inglés

	@FR-031
	Escenario: Sugerencia cerrada
		Dado que la persona cerró la sugerencia de idioma
		Cuando vuelve a abrir el portal
		Entonces no ve la sugerencia

	@FR-065
	Escenario: Idioma recordado
		Dado que la persona eligió "English" con el selector
		Cuando abre "/"
		Entonces llega a "/en"

	@FR-065
	Escenario: El enlace compartido se respeta
		Dado que la persona eligió "English" con el selector
		Cuando abre "/servicios/software"
		Entonces ve la página en español
```

## Reglas de negocio aplicadas

- BR-008: una página se publica solo cuando está completa en ambos idiomas.

## Notas de UX/UI

Ver [mockups](../../../../assets/web/mockups/README.md). En la cabecera, un botón con globo y el código actual que abre un menú. En el menú móvil y el pie, enlaces a la vista. Cada idioma se escribe en su propio idioma, sin banderas, y el nombre accesible es completo (WEB-ADR-018).

## Datos e interfaces

N/A — no captura datos.

## Fuera del alcance de esta historia

- Más idiomas → PROP-005

## Preguntas abiertas

- Ninguna.
