# WEB-ADR-006: Definir el lenguaje visual y de interacción del portal

| Campo | Valor |
| --- | --- |
| Estado | Sustituido por [WEB-ADR-013](WEB-ADR-013-use-an-interactive-visual-language.md) |
| Fecha | 2026-12-31 |
| Propietario | `briancastro-bc` |
| Interesados | — |
| Prevalece sobre | — |
| Sustituye a | — |
| Sustituido por | [WEB-ADR-013](WEB-ADR-013-use-an-interactive-visual-language.md) |
| Relacionado | [DESIGN.md](../../brand/DESIGN.md), [WEB-ADR-005](WEB-ADR-005-compose-ui-with-shadcn-base-ui-and-react-bits.md), [WEB-ADR-007](WEB-ADR-007-limit-threejs-to-a-progressive-hero.md), [SPEC de landing](../../brain/web/landing/SPEC.md) |

## Contexto

El usuario pidió trabajar la interfaz con las skills de Emil Kowalski y con *apple design*, *mobile native*, *glassmorphism*, *bento grid*, *gradient mesh*, *grain* y *liquid glass*. [DESIGN.md](../../brand/DESIGN.md) contiene decisiones vinculantes que limitan esos recursos:

- el movimiento es **convergencia**: piezas que llegan en línea recta y encajan, sin rebotar, girar ni desenfocarse;
- el logo nunca lleva sombras ni efectos, salvo su degradado;
- fuera del hero, el resto de la página es sobrio;
- el mango aparece en un solo elemento por pantalla.

Algunas recomendaciones de las skills (rebote en gestos, desenfoque animado, escala al presionar) no coinciden con la marca.

### Impulsores de la decisión

- Una experiencia distinta sin perder la identidad.
- Legibilidad y accesibilidad sobre superficies translúcidas.
- Costo de `backdrop-filter` en teléfonos de gama media.

## Opciones consideradas

### Opción 1: marca estricta: color plano y convergencia

- Ventajas: sobria y rápida.
- Desventajas: descarta gran parte de lo que pidió el usuario.
- Resultado: descartada por el usuario.

### Opción 2: efectos protagonistas en todas las secciones

- Ventajas: mayor impacto visual.
- Desventajas: obliga a cambiar decisiones de marca y dificulta el rendimiento.
- Resultado: descartada por el usuario.

### Opción 3: efectos dosificados, cada uno con una función

- Ventajas: conserva la marca y da profundidad donde aporta.
- Desventajas: exige disciplina en la revisión.
- Resultado: elegida.

## Decisión

Aplicaremos los efectos de forma dosificada. **Si una skill contradice a `DESIGN.md`, prevalece `DESIGN.md`.**

| Recurso | Dónde se usa | Límite |
| --- | --- | --- |
| *Apple design* | Jerarquía, respuesta inmediata al presionar, gestos que se pueden interrumpir | Resortes sin rebote (amortiguación 1,0) |
| *Mobile native* | Presentaciones móvil y tableta | Panel inferior, áreas seguras, `svh`/`dvh`, campos de 16 px; nunca se bloquea el zoom |
| *Glassmorphism* y *liquid glass* | Capas flotantes: navegación, barra de acción móvil y paneles | Nunca vidrio sobre vidrio ni en tarjetas de contenido; la refracción es una mejora opcional |
| *Bento grid* | Servicios y productos | Celdas de color plano; una sola pieza protagonista por cuadrícula |
| *Gradient mesh* | Fondo del hero y del contacto | Solo tonos morados; sin animación continua |
| *Grain* | Sobre el *gradient mesh* | Imagen estática y sutil; nunca sobre texto ni logo |
| 3D | Hero | Ver [WEB-ADR-007](WEB-ADR-007-limit-threejs-to-a-progressive-hero.md) |
| Logo | Completo en la intro y el pie; elemento distintivo como marca en la navegación | Siempre desde los archivos oficiales |
| Intro | Primera visita al inicio | Ver [WEB-ADR-010](WEB-ADR-010-open-with-a-skippable-brand-intro.md) |
| Sonido | Respuesta a acciones | Ver [WEB-ADR-011](WEB-ADR-011-offer-sound-and-motion-with-visible-controls.md) |

### Jerarquía de acciones

El subrayado se reserva para enlaces dentro de un párrafo, donde el [W3C lo recomienda](https://www.w3.org/WAI/WCAG22/Techniques/general/G183.html). En [menús y listas de enlaces se puede omitir](https://adrianroselli.com/2016/06/on-link-underlines.html). Fuera de los párrafos, el nivel se expresa con forma y relleno:

| Nivel | Aspecto | Uso |
| --- | --- | --- |
| Principal | Píldora mango | Una por pantalla |
| Fuerte | Píldora sólida | Avanzar en un flujo |
| Secundaria | Píldora suave con el icono en una hoja, el elemento distintivo de la marca | Alternativas y accesos de contacto |
| Discreta | Texto con icono, sin fondo | Volver, enlaces legales |
| Estado | Selector de dos posiciones o interruptor | Idioma, sonido y animaciones |

## Consecuencias

### Positivas

- Cada efecto tiene un lugar y un límite que se pueden revisar.
- Las skills y la marca tienen un orden de prioridad claro.

### Negativas / compromisos

- Menos espectacular que usar efectos en toda la página.
- Hay que mantener una versión opaca de cada superficie translúcida.

### Riesgos

- El vidrio reduce el contraste del texto → **Mitigación**: el contraste se mide sobre el fondo más desfavorable y hay versión opaca.
- El desenfoque baja la fluidez en teléfonos → **Mitigación**: como máximo dos superficies translúcidas visibles a la vez, con desenfoque de hasta 20 px y sin animarlo.

## Cumplimiento

- El vidrio aparece solo en capas flotantes, y no más de dos a la vez.
- El texto alcanza un contraste de 4,5:1 o más sobre cualquier fondo posible.
- Con `prefers-reduced-transparency`, las superficies son opacas; con las animaciones desactivadas, se muestra el estado final ([WEB-ADR-011](WEB-ADR-011-offer-sound-and-motion-with-visible-controls.md)).
- En la interfaz solo se animan posición y opacidad.
- Un solo elemento mango por pantalla.
- Solo los enlaces dentro de un párrafo llevan subrayado.
- El selector de idioma usa enlaces reales a la página equivalente, nombra cada idioma en su propio idioma y marca el actual con `aria-current`; no usa banderas.
- Toda acción fuera de un párrafo mide 44 px o más de alto.
- Ningún efecto se aplica al logo oficial.
- Todo cambio visual se revisa con las skills `emil-design-eng`, `apple-design`, `mobile-native` y `review-animations`.
- Se verifica mediante revisión humana de cambios y PRs.

## Notas

| Campo | Valor |
| --- | --- |
| Versión | 0.5 |
| Autor | `briancastro-bc` |

### Preguntas abiertas

- Ninguna.

### Puntos de acción

| Acción | Responsable | Estado |
| --- | --- | --- |
| Revisar y aceptar o rechazar esta ADR | `briancastro-bc` | cerrado |
| Aprobar o ajustar las reglas *Proposed* de DESIGN.md en las que se apoya esta ADR | dueño de la marca | abierto |
| Decidir si DESIGN.md debe recoger estas reglas del sitio web | dueño de la marca | abierto |

### Historial de cambios

| Versión | Fecha | Cambio |
| --- | --- | --- |
| 0.1 | 2026-12-31 | Propuesta inicial |
| 0.2 | 2026-12-31 | Referencias a la intro, al sonido y a sus controles |
| 0.3 | 2026-12-31 | Jerarquía de acciones y selector de idioma |
| 0.4 | 2026-12-31 | El elemento distintivo es la marca de la navegación |
| 0.5 | 2026-12-31 | Aceptación por `briancastro-bc`; las preguntas abiertas pasan a puntos de acción |
