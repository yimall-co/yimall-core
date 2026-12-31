# US-012 — Ver el contenido de inmediato

| Campo | Valor |
| --- | --- |
| Estado | `ready` |
| SPEC | [SPEC.md](../SPEC.md) |
| Requisitos cubiertos | NFR-001, NFR-002, NFR-003, NFR-004, NFR-005, NFR-006 |
| Depende de | US-001 |

## Historia

**Como** cliente potencial
**quiero** ver y usar el portal sin esperas
**para** no abandonarlo antes de conocer la oferta.

## Contexto

Los umbrales son los que Google considera buenos. Los tres primeros se confirman con visitas reales; en desarrollo se usa Lighthouse. Ver [WEB-ADR-004](../../../../adr/web/WEB-ADR-004-prerender-pages-and-defer-heavy-resources.md).

## Criterios de aceptación

```gherkin
# language: es
Característica: Carga rápida

	@NFR-001 @NFR-002 @NFR-003
	Esquema del escenario: Core Web Vitals de visitas reales
		Dado las visitas móviles de los últimos 28 días
		Cuando se consulta "<métrica>" en el percentil 75
		Entonces el valor es de <umbral> o menos

		Ejemplos:
			| métrica | umbral |
			| LCP     | 2,5 s  |
			| INP     | 200 ms |
			| CLS     | 0,1    |

	@NFR-004
	Escenario: Auditoría en cada cambio
		Cuando se ejecuta Lighthouse en móvil sobre cada página publicada
		Entonces el rendimiento es de 90 o más

	@NFR-005
	Escenario: Carga diferida
		Dado que la persona ya vio la intro
		Cuando se carga "/" y ocurre el LCP
		Entonces el navegador aún no ha solicitado la escena 3D, los videos ni las imágenes fuera de la pantalla

	@NFR-006
	Escenario: Segunda visita
		Dado que la persona ya abrió "/"
		Cuando la abre de nuevo sin cambios publicados
		Entonces el navegador no vuelve a transferir las imágenes
```

## Reglas de negocio aplicadas

N/A — ninguna regla específica.

## Notas de UX/UI

Cada imagen y video reserva su espacio antes de cargar.

## Datos e interfaces

N/A — no captura datos.

## Fuera del alcance de esta historia

- Comportamiento sin 3D → US-001

## Preguntas abiertas

- Ninguna.
