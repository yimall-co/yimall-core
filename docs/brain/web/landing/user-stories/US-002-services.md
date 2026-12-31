# US-002 — Conocer los servicios y lo que se entrega

| Campo | Valor |
| --- | --- |
| Estado | `ready` |
| SPEC | [SPEC.md](../SPEC.md) |
| Requisitos cubiertos | FR-007, FR-010, FR-011, FR-012, FR-013, FR-061, FR-062, BR-004, BR-006, BR-012 |
| Depende de | US-006 |

## Historia

**Como** cliente potencial
**quiero** conocer cada línea de servicio y lo que recibiría
**para** saber si Yimall resuelve lo que necesito.

## Contexto

Las tres líneas corresponden a las piezas del símbolo: base (software, construir), bloque central (contenido y video, contar) y arco (marketing, vender). Cada una tiene su página, que también permite aparecer en búsquedas distintas. La oferta de entrada es el lanzamiento de un producto digital, que necesita las tres. Los textos y entregables están en la sección 9 de la SPEC.

## Criterios de aceptación

```gherkin
# language: es
Característica: Servicios

	@FR-061
	Escenario: Oferta de entrada
		Cuando la persona llega a la sección de servicios del inicio
		Entonces ve primero "Lanzamos tu producto digital"
		Y que cada servicio también se contrata por separado

	@FR-007 @BR-004
	Esquema del escenario: Cada línea en el inicio
		Cuando la persona llega a la sección de servicios del inicio
		Entonces ve "<servicio>" con la pieza "<pieza>" y el verbo "<verbo>"
		Y una lista de lo que se entrega
		Y una demostración del servicio
		Y un enlace a "<ruta>"

		Ejemplos:
			| servicio          | pieza          | verbo     | ruta                         |
			| Software          | base           | Construir | /servicios/software          |
			| Contenido y video | bloque central | Contar    | /servicios/contenido-y-video |
			| Marketing         | arco           | Vender    | /servicios/marketing         |

	@FR-062
	Escenario: La celda responde sin ocultar información
		Dado que la persona ve la celda de "Software" sin haberla tocado ni pasado el cursor
		Entonces ya lee lo que se entrega
		Cuando pasa el cursor sobre la celda
		Entonces una luz sigue el cursor dentro de ella

	@FR-062
	Escenario: Respuesta en pantallas táctiles
		Dado un dispositivo sin cursor
		Cuando la persona toca la celda de "Software"
		Entonces la celda responde de forma visible
		Y se abre "/servicios/software"

	@FR-010 @FR-011
	Esquema del escenario: Página de servicio
		Cuando la persona abre "<ruta>"
		Entonces ve "<entregable>" entre lo que Yimall entrega
		Y el botón "Cuéntanos tu proyecto"

		Ejemplos:
			| ruta                         | entregable                 |
			| /servicios/software          | Aplicaciones web y móviles |
			| /servicios/contenido-y-video | Videos de producto         |
			| /servicios/marketing         | Estrategia de lanzamiento  |

	@BR-012
	Escenario: Sin anuncios pagados
		Cuando la persona abre "/servicios/marketing"
		Entonces la gestión de anuncios no aparece entre los entregables

	@FR-012
	Escenario: Servicio sin casos publicados
		Dado que no hay casos publicados de marketing
		Cuando la persona abre "/servicios/marketing"
		Entonces no ve un bloque de casos

	@FR-012
	Escenario: Servicio con un caso publicado
		Dado un caso publicado de software
		Cuando la persona abre "/servicios/software"
		Entonces ve un enlace a ese caso

	@FR-013
	Escenario: Servicio preseleccionado
		Dado que la persona está en "/servicios/software"
		Cuando activa "Cuéntanos tu proyecto"
		Entonces el formulario tiene seleccionado "Software"
```

## Reglas de negocio aplicadas

- BR-004: todo servicio pertenece a una de las tres líneas.
- BR-006: trato de «tú» y expresiones que se evitan.
- BR-012: no se ofrece gestión de anuncios pagados.

## Notas de UX/UI

Ver [mockups](../../../../assets/web/mockups/README.md). Bento grid de tres celdas. Software es la protagonista: ocupa cerca de la mitad, tiene la forma del elemento distintivo y puede llevar *mesh* y vidrio. Las otras dos son planas.

## Datos e interfaces

N/A — no captura datos.

## Fuera del alcance de esta historia

- Contenido de los casos → US-004

## Preguntas abiertas

- Ninguna.
