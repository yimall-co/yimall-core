# US-015 — Usar el portal según mis necesidades

| Campo | Valor |
| --- | --- |
| Estado | `ready` |
| SPEC | [SPEC.md](../SPEC.md) |
| Requisitos cubiertos | FR-043, FR-044, FR-063, NFR-007, NFR-008, NFR-009, FR-066 |
| Depende de | US-003 |

## Historia

**Como** cliente potencial
**quiero** que el portal respete mis preferencias y funcione con teclado
**para** usarlo sin mareos ni textos ilegibles.

## Contexto

El portal usa vidrio, degradados y movimiento. Esta historia garantiza que ninguno sea una barrera.

## Criterios de aceptación

```gherkin
# language: es
Característica: Accesibilidad y preferencias

	@FR-066
	Escenario: Tema según el sistema
		Dado que la persona nunca eligió un tema
		Y un sistema en modo oscuro
		Cuando abre "/"
		Entonces todo el sitio se ve en tema oscuro

	@FR-066
	Escenario: Tema elegido
		Dado que la persona eligió "Claro"
		Cuando vuelve a abrir el portal
		Entonces todo el sitio se ve en tema claro

	@FR-043
	Escenario: Movimiento reducido
		Dado que las animaciones están desactivadas
		Cuando abre "/"
		Entonces ve las piezas del símbolo en su posición final
		Y ningún video se reproduce solo
		Y ninguna luz sigue el cursor

	@FR-063
	Esquema del escenario: Fondo en movimiento detenido
		Dado un fondo en movimiento
		Cuando <condición>
		Entonces el fondo se detiene

		Ejemplos:
			| condición                              |
			| la persona desactiva las animaciones   |
			| el fondo queda fuera de la pantalla    |

	@FR-044
	Esquema del escenario: Superficies opacas
		Dado un navegador con "<condición>"
		Cuando la persona abre "/"
		Entonces la navegación y las celdas de vidrio tienen un fondo opaco

		Ejemplos:
			| condición                      |
			| transparencia reducida         |
			| más contraste                  |
			| efecto de vidrio no disponible |

	@NFR-007
	Escenario: Contraste sobre vidrio
		Cuando la navegación queda sobre el fondo más desfavorable
		Entonces el contraste de su texto es de 4,5:1 o más

	@NFR-008
	Escenario: Recorrido con teclado
		Cuando la persona recorre "/" con la tecla Tab
		Entonces llega a todos los elementos interactivos en orden
		Y cada uno muestra el foco

	@NFR-009
	Escenario: Conformidad
		Cuando se evalúa cada página publicada con las pautas WCAG 2.2
		Entonces cumple todos los criterios de nivel A y AA
```

## Reglas de negocio aplicadas

N/A — ninguna regla específica.

## Notas de UX/UI

Ver [mockups](../../../../assets/web/mockups/README.md). Contorno de foco de 2 px con separación de 2 px; doble, claro y oscuro, sobre vidrio, imagen o video.

## Datos e interfaces

N/A — no captura datos.

## Fuera del alcance de esta historia

- Escena 3D con movimiento reducido → US-001
- Controles de sonido y animaciones → US-017

## Preguntas abiertas

- Ninguna.
