# US-001 — Entender qué hace Yimall en la primera pantalla

| Campo | Valor |
| --- | --- |
| Estado | `draft` (aprobada el 2026-12-31; bloqueada por OQ-003, OQ-008) |
| SPEC | [SPEC.md](../SPEC.md) |
| Requisitos cubiertos | FR-001, FR-002, FR-003, FR-004, FR-005, FR-006, FR-045, FR-064, BR-001, BR-002 |
| Depende de | ninguna |

## Historia

**Como** cliente potencial
**quiero** entender en la primera pantalla qué hace Yimall y ver una muestra de su trabajo
**para** decidir si me conviene seguir leyendo o contarle mi proyecto.

## Contexto

El nombre «Yimall» puede confundirse con un centro comercial. El hero lo aclara con la línea de apertura y con el símbolo como ventana hacia trabajo real. El texto y la imagen fija llegan primero; el video y la escena 3D son una mejora posterior.

## Criterios de aceptación

```gherkin
# language: es
Característica: Hero de la página de inicio

	@FR-001 @FR-015 @FR-018
	Escenario: Orden de las secciones sin casos ni productos publicados
		Dado que no hay casos ni productos publicados
		Cuando la persona abre "/"
		Entonces ve, en este orden, el hero, los servicios y el contacto

	@FR-002 @BR-002
	Escenario: Mensaje y acción principal
		Cuando la persona abre "/"
		Entonces ve el título "Construimos tu producto. Contamos su historia. Te ayudamos a venderlo."
		Y un texto que nombra a Yimall, software, contenido y marketing
		Y el botón "Cuéntanos tu proyecto"

	@FR-002 @BR-002
	Escenario: Mensaje y acción principal en inglés
		Cuando la persona abre "/en"
		Entonces ve el título "We build your product. We tell its story. We help you sell it."
		Y el botón "Tell us about your project"

	@FR-003 @BR-001
	Escenario: El símbolo enmarca trabajo real
		Cuando el hero termina de cargar
		Entonces la base muestra una pieza de software
		Y el bloque central muestra una pieza de video
		Y el arco muestra una pieza de marketing

	@FR-004
	Escenario: La convergencia no se repite al desplazarse
		Dado que la intro ya terminó
		Cuando la persona baja hasta el contacto y vuelve al hero
		Entonces las piezas siguen en su posición final

	@FR-005
	Escenario: El contenido no espera a la escena 3D
		Dado que la escena 3D todavía no ha cargado
		Cuando la persona abre "/"
		Entonces ve el título, el botón y una imagen fija del símbolo

	@FR-064
	Escenario: Fondo quieto con la escena 3D
		Dado que la escena 3D está activa
		Cuando la persona ve el hero
		Entonces el fondo del hero no se mueve

	@FR-006
	Escenario: Pausar el video
		Dado un hero con video en reproducción y sin sonido
		Cuando la persona activa "Pausar"
		Entonces el video se detiene

	@FR-045
	Esquema del escenario: Conservar la imagen fija
		Dado un navegador con "<condición>"
		Cuando la persona abre "/"
		Entonces ve la imagen fija del símbolo
		Y el navegador no descarga la escena 3D

		Ejemplos:
			| condición                     |
			| WebGL no disponible           |
			| ahorro de datos activado      |
			| movimiento reducido activado  |
```

## Reglas de negocio aplicadas

- BR-001: no se publica trabajo inventado.
- BR-002: la acción principal conserva siempre el mismo nombre.

## Notas de UX/UI

Ver [mockups](../../../../assets/web/mockups/README.md). Un solo elemento mango visible: mientras se ve la acción principal del hero, el botón de la navegación es blanco cálido.

## Datos e interfaces

N/A — no captura datos.

## Fuera del alcance de esta historia

- Intro de marca → US-016
- Contenido de los servicios → US-002
- Presentación por dispositivo → US-011

## Preguntas abiertas

- OQ-003: piezas reales del hero.
- OQ-008: autorización de la versión 3D del símbolo.
