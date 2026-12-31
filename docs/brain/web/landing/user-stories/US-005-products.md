# US-005 — Conocer los productos de Yimall

| Campo | Valor |
| --- | --- |
| Estado | `ready` |
| SPEC | [SPEC.md](../SPEC.md) |
| Requisitos cubiertos | FR-018, FR-019, BR-005 |
| Depende de | ninguna |

## Historia

**Como** visitante de un producto
**quiero** ver qué otros productos tiene Yimall
**para** reconocer quién está detrás del que uso.

## Contexto

Ningún producto se puede publicar hoy: Trucker tiene un riesgo de nombre y el marketplace no tiene nombre propio. La sección queda lista y oculta.

## Criterios de aceptación

```gherkin
# language: es
Característica: Productos

	@FR-018
	Escenario: Sin productos aprobados
		Dado que ningún producto tiene nombre aprobado
		Cuando la persona abre "/"
		Entonces no ve la sección "Productos" ni enlaces a ella

	@FR-019
	Escenario: Producto publicado
		Dado un producto de prueba publicado con ícono, nombre y descripción
		Cuando la persona llega a la sección "Productos"
		Entonces ve el ícono, el nombre, la descripción de una línea y "de Yimall"
```

## Reglas de negocio aplicadas

- BR-005: sin textos ni imágenes del marketplace.

## Notas de UX/UI

Ver [mockups](../../../../assets/web/mockups/README.md). Fichas grandes con uno o dos productos; bento grid desde tres. El color propio de cada producto queda solo en su ícono.

## Datos e interfaces

N/A — no captura datos.

## Fuera del alcance de esta historia

- Páginas propias de producto → PROP-003

## Preguntas abiertas

- Ninguna.
