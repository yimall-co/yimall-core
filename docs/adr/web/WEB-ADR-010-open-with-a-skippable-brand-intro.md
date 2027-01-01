# WEB-ADR-010: Abrir el inicio con una intro de marca breve que se puede saltar

| Campo | Valor |
| --- | --- |
| Estado | Sustituido por [WEB-ADR-017](WEB-ADR-017-play-the-brand-intro-on-tablet-and-desktop-only.md) |
| Fecha | 2026-12-31 |
| Propietario | `briancastro-bc` |
| Interesados | — |
| Prevalece sobre | — |
| Sustituye a | — |
| Sustituido por | [WEB-ADR-017](WEB-ADR-017-play-the-brand-intro-on-tablet-and-desktop-only.md) |
| Relacionado | [WEB-ADR-003](WEB-ADR-003-design-urls-and-content-for-search.md), [WEB-ADR-004](WEB-ADR-004-prerender-pages-and-defer-heavy-resources.md), [WEB-ADR-006](WEB-ADR-006-define-visual-and-interaction-language.md), [WEB-ADR-007](WEB-ADR-007-limit-threejs-to-a-progressive-hero.md), [DESIGN.md](../../brand/DESIGN.md), [SPEC de landing](../../brain/web/landing/SPEC.md) (US-016) |

## Contexto

El usuario quiere una apertura llamativa en la que la marca se una y dé paso a la interfaz. Tras ver una primera versión hecha con el símbolo del hero, pidió mostrar el **logo completo**, que su **elemento distintivo** salga de él y se quede arriba como marca de la página, y hacerlo con Three.js: el logo completo no combinaba bien con la navegación. La marca ya tiene ese movimiento: la convergencia de las tres piezas. El riesgo es hacer esperar a quien llega desde un buscador.

Lo que muestra la investigación (2026-12-31):

- [Adam Perlis](https://adamperlis.com/) ofrece «Skip intro» y el control de sonido desde el primer segundo. Su intro supera los siete segundos y volvió a mostrarse al recargar (medido).
- [Don't Board Me](https://dontboardme.com/) abre con «Loading 0-100 %», que tapa el contenido más de tres segundos en la prueba.
- [Google](https://developers.google.com/search/docs/appearance/avoid-intrusive-interstitials) desaconseja tapar toda la página. No aclara si una animación de apertura cuenta como tal.

### Impulsores de la decisión

- Un primer momento memorable y propio de la marca.
- Cumplir LCP de 2,5 s o menos (NFR-001).
- No molestar a quien vuelve ni a quien prefiere menos movimiento.

## Opciones consideradas

### Opción 1: sin intro

- Ventajas: la más rápida.
- Desventajas: no ofrece el momento de marca que se busca.
- Resultado: descartada por el usuario.

### Opción 2: pantalla de carga con porcentaje, separada del inicio

- Ventajas: muy vista y fácil de reconocer.
- Desventajas: tapa el contenido y comunica espera, no marca.
- Resultado: descartada porque perjudica LCP y no aporta significado.

### Opción 3: intro que hay que activar con un botón, como la de Adam Perlis

- Ventajas: permite que suene desde el inicio.
- Desventajas: añade un paso obligatorio antes de ver la oferta.
- Resultado: descartada porque este portal busca ventas, no exploración.

### Opción 4: el propio hero se arma ante la persona

- Ventajas: sin pantalla aparte: el símbolo de la intro es el del hero.
- Desventajas: exige coordinar varias animaciones.
- Resultado: descartada por el usuario tras verla en los mockups.

### Opción 5: el logo completo se arma y su elemento queda como marca de la página

- Ventajas: presenta el nombre completo una vez y deja una navegación más limpia; la profundidad da un motivo real para usar Three.js.
- Desventajas: exige descargar Three.js antes de la primera animación (156 KB comprimidos en el mockup).
- Resultado: elegida.

## Decisión

La primera visita al inicio abrirá con una **intro de unos 2 segundos hecha con Three.js**:

1. Las tres piezas del símbolo y las letras llegan en línea recta, con profundidad, y forman el logo horizontal oficial (0,9 s).
2. El logo completo se sostiene un instante.
3. El resto se desvanece y el elemento distintivo viaja hasta la parte superior, donde queda como marca de la página (0,6 s). Entretanto aparece el hero.

Si Three.js no está listo a tiempo o no hay WebGL, no hay intro: se muestra la página. Nunca aparece una pantalla de espera.

La intro termina con cualquier intención de usar la página: tocar, desplazarse, pulsar una tecla o «Saltar intro».

## Consecuencias

### Positivas

- La persona ve el logo completo y luego reconoce su elemento en toda la página.
- No hay una pantalla de carga que retirar.
- Quien vuelve entra directo.

### Negativas / compromisos

- El título tarda alrededor de 1,4 segundos en aparecer en la primera visita, más la descarga de Three.js.
- La primera visita descarga Three.js antes que el resto de los recursos diferidos.

### Riesgos

- El título aparece tarde y sube el LCP → **Mitigación**: prueba técnica antes de publicar la intro; si el LCP supera 2,5 s, el título se muestra desde el inicio.
- El elemento por sí solo identifica poco a la marca (H-05 de AUDIT-002), y quien entra por una página interna no ve la intro → **Mitigación**: el logo completo está en el pie de todas las páginas; queda por decidir si también se escribe «Yimall» junto al elemento.
- Un buscador captura la página a mitad de la intro → **Mitigación**: el HTML contiene el hero completo y visible; la intro solo se activa con JavaScript.

## Cumplimiento

- El logo usa los trazados del archivo oficial, en un color plano: sin luces, sombras ni texturas.
- Al terminar, el elemento coincide en tamaño y posición con el de la navegación.
- La escena se destruye al terminar.
- La intro dura 2,5 segundos o menos y no bloquea el desplazamiento.
- «Saltar intro» y el control de sonido son visibles desde el inicio.
- Se muestra solo en el inicio, en la primera visita, y nunca al entrar por un enlace a una sección.
- No se muestra con movimiento reducido ni con las animaciones desactivadas.
- El pie del inicio permite repetirla.
- Las piezas se mueven en línea recta, sin rebote, giro ni desenfoque.
- Se verifica mediante revisión humana de cambios y PRs.

## Notas

| Campo | Valor |
| --- | --- |
| Versión | 0.3 |
| Autor | `briancastro-bc` |

### Preguntas abiertas

- Ninguna.

### Puntos de acción

| Acción | Responsable | Estado |
| --- | --- | --- |
| Revisar y aceptar o rechazar esta ADR | `briancastro-bc` | cerrado |
| Fijar cuánto se espera a Three.js antes de omitir la intro, a partir del LCP medido | desarrollo | abierto |
| Decidir si se escribe «Yimall» junto al elemento en las páginas internas (OQ-017 de la SPEC) | dueño de la marca | abierto |
| Medir el LCP con la intro activa en un teléfono de gama media | desarrollo | abierto |

### Historial de cambios

| Versión | Fecha | Cambio |
| --- | --- | --- |
| 0.1 | 2026-12-31 | Propuesta inicial |
| 0.2 | 2026-12-31 | Logo completo y elemento distintivo con Three.js, por decisión de `briancastro-bc` |
| 0.3 | 2026-12-31 | Aceptación por `briancastro-bc`; las preguntas abiertas pasan a puntos de acción |
