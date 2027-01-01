# US-016 — Descubrir la marca al entrar

| Campo | Valor |
| --- | --- |
| Estado | `ready` |
| SPEC | [SPEC.md](../SPEC.md) |
| Requisitos cubiertos | FR-049, FR-050, FR-051, NFR-001 |
| Depende de | US-001 |

## Historia

**Como** cliente potencial
**quiero** ver una apertura breve en la que la marca se arma
**para** recordar a Yimall sin tener que esperar.

## Contexto

La intro muestra el logo completo una vez; después, su elemento distintivo representa a la marca en la navegación. Ver [WEB-ADR-017](../../../../adr/web/WEB-ADR-017-play-the-brand-intro-on-tablet-and-desktop-only.md).

## Criterios de aceptación

```gherkin
# language: es
Característica: Intro de marca

	@FR-049
	Escenario: Primera visita
		Dado que la persona nunca ha abierto el portal en ese navegador
		Y una ventana de 640 px de ancho o más
		Cuando abre "/"
		Entonces las piezas llegan en línea recta y forman el logo completo
		Y el elemento distintivo sale del logo y se coloca en la parte superior
		Y el resto del logo se desvanece mientras aparece el hero
		Y todo termina en 2,5 segundos o menos

	@FR-049 @NFR-001
	Escenario: Sin intro en el teléfono
		Dado una ventana de menos de 640 px de ancho
		Cuando la persona abre "/" por primera vez
		Entonces ve directamente el hero
		Y el pie no ofrece repetir la intro

	@FR-049
	Esquema del escenario: La intro no puede mostrarse
		Dado que "<condición>"
		Cuando la persona abre "/"
		Entonces ve directamente el hero, sin pantalla de espera

		Ejemplos:
			| condición                         |
			| el navegador no admite WebGL      |
			| Three.js no se descargó a tiempo  |

	@FR-050
	Esquema del escenario: Saltar la intro
		Dado que la intro está en curso
		Cuando la persona "<acción>"
		Entonces ve de inmediato el hero completo

		Ejemplos:
			| acción                 |
			| activa "Saltar intro"  |
			| toca la página         |
			| se desplaza            |
			| pulsa una tecla        |

	@FR-051
	Escenario: Visitas siguientes
		Dado que la persona ya vio la intro
		Cuando abre "/"
		Entonces ve directamente el hero

	@FR-051
	Escenario: Repetir la intro
		Cuando la persona activa "Repetir la intro" en el pie
		Entonces la intro comienza de nuevo

	@NFR-001
	Escenario: Sin castigar la carga
		Cuando se mide "/" en móvil con la intro activa
		Entonces el LCP es de 2,5 s o menos
```

## Reglas de negocio aplicadas

N/A — ninguna regla específica.

## Notas de UX/UI

Ver [mockups](../../../../assets/web/mockups/README.md). El control de sonido y «Saltar intro» están visibles desde el primer momento.

## Datos e interfaces

N/A — no captura datos.

## Fuera del alcance de esta historia

- Comportamiento con las animaciones desactivadas → US-015
- Sonidos de la intro → US-017

## Preguntas abiertas

- Ninguna.
