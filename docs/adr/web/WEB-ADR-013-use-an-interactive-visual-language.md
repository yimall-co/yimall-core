# WEB-ADR-013: Adoptar un lenguaje visual interactivo con materiales y bento

| Campo | Valor |
| --- | --- |
| Estado | Aceptado |
| Fecha | 2026-12-31 |
| Propietario | `briancastro-bc` |
| Interesados | `briancastro-bc` (dueño de la marca) |
| Prevalece sobre | — |
| Sustituye a | [WEB-ADR-006](WEB-ADR-006-define-visual-and-interaction-language.md) |
| Sustituido por | — |
| Relacionado | [DESIGN.md](../../brand/DESIGN.md), [WEB-ADR-004](WEB-ADR-004-prerender-pages-and-defer-heavy-resources.md), [WEB-ADR-005](WEB-ADR-005-compose-ui-with-shadcn-base-ui-and-react-bits.md), [WEB-ADR-007](WEB-ADR-007-limit-threejs-to-a-progressive-hero.md), [WEB-ADR-010](WEB-ADR-010-open-with-a-skippable-brand-intro.md), [WEB-ADR-011](WEB-ADR-011-offer-sound-and-motion-with-visible-controls.md), [SPEC de landing](../../brain/web/landing/SPEC.md) |

## Contexto

[WEB-ADR-006](WEB-ADR-006-define-visual-and-interaction-language.md) dosificó los efectos porque `DESIGN.md` pedía una página sobria fuera del hero. Después de aceptarla, el usuario pidió un portal más interactivo y dinámico, con *bento grid*, *liquid glass*, *glassmorphism* y *grain*.

El 2026-12-31 el dueño de la marca revisó `DESIGN.md` y aprobó reglas nuevas de intensidad, movimiento, materiales, *bento* y color. La WEB-ADR-006 contradice varias de ellas: prohíbe el vidrio en tarjetas, limita el *gradient mesh* al hero y al contacto, no permite que se mueva y solo deja animar posición y opacidad.

### Impulsores de la decisión

- Un portal interactivo y dinámico, pedido por el usuario.
- Una sola referencia visual: la ADR y `DESIGN.md` deben decir lo mismo.
- Legibilidad y accesibilidad sobre superficies translúcidas.
- Costo de `backdrop-filter` y del movimiento continuo en teléfonos de gama media.

## Opciones consideradas

### Opción 1: mantener la WEB-ADR-006

- Ventajas: menor costo de rendimiento y mockups ya hechos.
- Desventajas: contradice `DESIGN.md` y no da la interacción pedida.
- Resultado: descartada.

### Opción 2: efectos sin límites en todas las secciones

- Ventajas: mayor impacto visual.
- Desventajas: los efectos compiten entre sí, quitan fuerza a la acción principal y dificultan la lectura y el rendimiento.
- Resultado: descartada.

### Opción 3: un momento protagonista por sección, con límites para cada material

- Ventajas: da interacción a toda la página y conserva la marca y una jerarquía clara.
- Desventajas: exige medir contraste y rendimiento, y más disciplina en la revisión.
- Resultado: elegida.

## Decisión

El portal será interactivo en toda la página, con **un solo momento protagonista por sección** y el hero como el más intenso. Los textos largos, el formulario y las páginas legales se mantienen sobrios.

`DESIGN.md` define los valores y las reglas visuales. **Si una skill, un componente o esta ADR lo contradicen, prevalece `DESIGN.md`.**

| Recurso | Dónde se usa | Límite |
| --- | --- | --- |
| *Bento grid* | Servicios y productos, desde tres celdas | Una celda protagonista y una acción por celda; los trabajos quedan fuera |
| *Glassmorphism* | Navegación, paneles y celdas destacadas con *mesh*, imagen o video detrás | Hasta tres superficies visibles en pantallas anchas y dos en teléfonos; nunca vidrio sobre vidrio |
| *Liquid glass* | Borde de la navegación y de la celda protagonista | Mejora opcional |
| *Gradient mesh* | Hero, contacto y momento protagonista de una sección | Solo morados; una superficie protagonista visible por pantalla |
| *Grain* | Sobre *mesh* y superficies moradas grandes | Estático, hasta 10 % de opacidad; nunca sobre texto, logo, fotos ni video |
| Movimiento | Cursor, dedo, scroll y celdas que se abren | Convergencia: sin rebote, giro, inclinación 3D ni desenfoque animado |
| Movimiento continuo | Solo el *mesh* | Lento, se puede pausar y se detiene fuera de la pantalla; en el hero permanece quieto mientras la escena 3D está activa |
| *Apple design* | Jerarquía, respuesta inmediata y gestos que se pueden interrumpir | Resortes sin rebote |
| *Mobile native* | Presentaciones móvil y tableta | Panel inferior, áreas seguras, `svh`/`dvh` y campos de 16 px; nunca se bloquea el zoom |
| 3D, intro y sonido | Según [WEB-ADR-007](WEB-ADR-007-limit-threejs-to-a-progressive-hero.md), [WEB-ADR-010](WEB-ADR-010-open-with-a-skippable-brand-intro.md) y [WEB-ADR-011](WEB-ADR-011-offer-sound-and-motion-with-visible-controls.md) | Sin cambios |

El control **Animaciones** de la WEB-ADR-011 pausa el *mesh* y apaga el seguimiento del cursor.

### Jerarquía de acciones

Se conserva la de la WEB-ADR-006, con los nombres de `DESIGN.md`. El subrayado se reserva para enlaces dentro de un párrafo, donde el [W3C lo recomienda](https://www.w3.org/WAI/WCAG22/Techniques/general/G183.html).

| Nivel | Aspecto | Uso |
| --- | --- | --- |
| Acento | Píldora mango | Acción principal; una visible a la vez |
| Sólido | Píldora morada, o blanco cálido sobre morado | Avanzar en un flujo |
| Suave | Píldora suave con el icono en una hoja | Alternativas y accesos de contacto |
| Discreto | Texto con icono, sin fondo | Volver, enlaces legales |
| Estado | Selector de dos posiciones o interruptor | Idioma, sonido y animaciones |

## Consecuencias

### Positivas

- La interacción llega a toda la página, no solo al hero.
- La ADR y `DESIGN.md` quedan alineados.
- Cada efecto tiene un lugar y un límite que se pueden revisar.

### Negativas / compromisos

- Más trabajo de diseño, desarrollo y pruebas que con la WEB-ADR-006.
- Cada superficie translúcida necesita una versión opaca, y cada interacción con cursor, una táctil y otra de teclado.
- Hay que actualizar la SPEC, las historias y los mockups.

### Riesgos

- El vidrio y la luz del cursor reducen el contraste → **Mitigación**: se mide sobre el fondo más desfavorable, con la luz y el *grain* encima.
- El vidrio y el *mesh* en movimiento bajan la fluidez en teléfonos → **Mitigación**: límites por pantalla y pausa fuera de vista; se mantiene el mínimo de Lighthouse de la WEB-ADR-004.
- La refracción no funciona igual en todos los navegadores → **Mitigación**: es opcional y el diseño se ve completo sin ella.

## Cumplimiento

- Cada sección tiene un solo momento protagonista.
- Ninguna celda usa vidrio sobre color plano, y nunca hay vidrio sobre vidrio: la navegación pasa a opaca al cruzar una celda de vidrio.
- No hay más de tres superficies de vidrio visibles en pantallas anchas ni más de dos en teléfonos, con desenfoque de hasta 20 px y sin animarlo.
- El texto alcanza un contraste de 4,5:1 o más sobre cualquier fondo posible.
- Las superficies son opacas con `prefers-reduced-transparency`, con `prefers-contrast: more` o si el navegador no admite el efecto.
- Solo se animan posición, opacidad, escala entre 0,97 y 1,03 y recorte.
- Las entradas al hacer scroll ocurren una vez, solo en el momento protagonista, y el texto nunca las espera.
- Con las animaciones desactivadas se muestra el estado final, sin seguimiento del cursor ni movimiento del *mesh*.
- El *mesh* del hero no se mueve mientras la escena 3D está activa.
- Lo que se entrega en cada servicio se lee sin abrir la celda ni pasar el cursor.
- Las celdas de servicios llevan a la página de su servicio.
- Toda celda interactiva funciona con teclado y muestra el foco; si se abre, se cierra con un botón visible o con Escape.
- Hay un solo elemento mango visible a la vez.
- Los botones y campos miden 48 px de alto; cualquier otra acción fuera de un párrafo, 44 px o más.
- Solo los enlaces dentro de un párrafo llevan subrayado.
- El selector de idioma usa enlaces reales a la página equivalente, nombra cada idioma en su propio idioma y marca el actual con `aria-current`; no usa banderas.
- El logo sale siempre de los archivos oficiales y sin efectos: completo en la intro y el pie, y el elemento distintivo a 36 px en la navegación.
- Todo cambio visual se revisa con las skills `emil-design-eng`, `apple-design`, `mobile-native` y `review-animations`.
- Se verifica mediante revisión humana de cambios y PRs.

## Notas

| Campo | Valor |
| --- | --- |
| Versión | 1.0 |
| Autor | `briancastro-bc` |

### Preguntas abiertas

- Ninguna.

### Puntos de acción

| Acción | Responsable | Estado |
| --- | --- | --- |
| Resolver la pregunta abierta y aceptar o rechazar esta ADR | `briancastro-bc` | cerrado |
| Al aceptarla: marcar la WEB-ADR-006 como sustituida y actualizar la SPEC, las historias y los mockups | `briancastro-bc` | abierto |

### Historial de cambios

| Versión | Fecha | Cambio |
| --- | --- | --- |
| 0.1 | 2026-12-31 | Propuesta inicial |
| 1.0 | 2026-12-31 | El *mesh* del hero queda quieto con la escena 3D activa; aceptación por `briancastro-bc` |
