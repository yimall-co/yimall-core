# US-004 — Ver trabajo real de Yimall

| Campo | Valor |
| --- | --- |
| Estado | `ready` |
| SPEC | [SPEC.md](../SPEC.md) |
| Requisitos cubiertos | FR-014, FR-015, FR-016, FR-017, BR-001, BR-005, BR-007 |
| Depende de | ninguna |

## Historia

**Como** cliente potencial
**quiero** ver trabajos reales con el problema, la solución y el resultado
**para** confiar en que Yimall puede con mi proyecto.

## Contexto

Hoy no hay casos listos para publicar (OQ-004). La historia deja preparada la página y garantiza que nada aparezca hasta tener contenido real y autorizado.

## Criterios de aceptación

```gherkin
# language: es
Característica: Casos de trabajo

	@FR-014
	Escenario: Página de un caso publicado
		Dado un caso publicado con la dirección "/trabajo/caso-de-prueba"
		Cuando la persona la abre
		Entonces ve el problema, lo que hizo Yimall, el resultado y los servicios involucrados

	@FR-015
	Escenario: Sin casos publicados
		Dado que no hay casos publicados
		Cuando la persona abre "/"
		Entonces no ve la sección "Trabajo" ni enlaces a ella

	@FR-016 @BR-007
	Escenario: Caso en borrador
		Dado un caso en borrador con la dirección "/trabajo/caso-en-borrador"
		Cuando la persona la abre
		Entonces recibe la página 404 con código 404

	@FR-017
	Escenario: Trabajo propio
		Dado un caso publicado sobre un producto de Yimall
		Cuando la persona lo abre
		Entonces ve el rótulo "Producto propio"
```

## Reglas de negocio aplicadas

- BR-001: sin clientes, cifras ni testimonios inventados.
- BR-005: sin material del marketplace.
- BR-007: contenido real y autorizado.

## Notas de UX/UI

Ver [mockups](../../../../assets/web/mockups/README.md). Hasta cinco casos, uno por fila y fuera del bento. Imagen o video a todo el ancho, sin caja ni sombra. Cada caso usa un color tomado del trabajo.

## Datos e interfaces

| Campo | Validación | Notas |
| --- | --- | --- |
| Problema, trabajo, resultado y servicios | Obligatorios en ambos idiomas | El contenido vive en el repositorio |

## Fuera del alcance de esta historia

- Reunir el material de los casos → OQ-004
- Mapa del sitio → US-010

## Preguntas abiertas

- Ninguna.
